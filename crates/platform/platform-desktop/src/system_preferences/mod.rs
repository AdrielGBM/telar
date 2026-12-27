//! The desktop's [`SystemPreferences`]: read from each OS's own source, and kept current as one snapshot the runners deliver whole.
//!
//! | OS | Color scheme | Reduced motion | High contrast | Locales | Text scale | Changes |
//! | --- | --- | --- | --- | --- | --- | --- |
//! | Linux | settings portal | portal `reduced-motion` | portal `contrast` | `LANGUAGE`/`LC_*`/`LANG` | portal `org.gnome.desktop.interface` `text-scaling-factor`, where the desktop publishes it | portal `SettingChanged` |
//! | Windows | winit | `SPI_GETCLIENTAREAANIMATION` | `SPI_GETHIGHCONTRAST` | `GetUserPreferredUILanguages` | `HKCU\Software\Microsoft\Accessibility` `TextScaleFactor` | `WM_SETTINGCHANGE` to a hidden listener window, winit theme change |
//! | macOS | winit | `accessibilityDisplayShouldReduceMotion` | `accessibilityDisplayShouldIncreaseContrast` | `NSLocale.preferredLanguages` | none, so unscaled | accessibility-options and current-locale notifications, winit theme change |
//!
//! The regional preferences are what the person set apart from their language: on Linux what GNOME's settings say (`week-start-day`, and `clock-format` where GNOME is the desktop), then the first day and the clock of `LC_TIME`'s locale where it is another one than the messages'; on Windows and macOS each setting changed from the usual of the locale formats are in, and the first day and the clock whole where that locale is of another region than the language's.
//!
//! On every OS the date is the system clock's in the system time zone, read with every snapshot and again as each local day ends.

#[cfg(any(test, all(target_os = "linux", feature = "system-theme")))]
pub mod appearance;
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
mod formats;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(all(target_os = "linux", feature = "system-theme"))]
pub mod portal;
#[cfg(any(test, target_os = "windows"))]
mod wide;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::watch;
#[cfg(target_os = "windows")]
pub use windows::watch;

use platform_core::{ColorScheme, LocalDate, LocalDay, SystemPreferences};
use platform_winit::WinitWindow;

/// Everything the OS answers right now, with `today` as the date. Blocking on Linux, where it is a D-Bus round trip.
pub fn read(window: &WinitWindow, today: Option<LocalDate>) -> SystemPreferences {
    let winit_scheme = window.winit().theme().map(|theme| match theme {
        winit::window::Theme::Dark => ColorScheme::Dark,
        winit::window::Theme::Light => ColorScheme::Light,
    });
    read_os(winit_scheme, today)
}

#[cfg(all(target_os = "linux", feature = "system-theme"))]
fn read_os(winit_scheme: Option<ColorScheme>, today: Option<LocalDate>) -> SystemPreferences {
    let portal = portal::read();
    SystemPreferences {
        color_scheme: portal.color_scheme.or(winit_scheme),
        locales: platform_core::system_locales_from_env(),
        regional: portal
            .regional
            .or(platform_core::system_regional_preferences_from_env()),
        today,
        ..portal
    }
}

/// Puts a setting the portal reported changed in `preferences`, taking from the environment what the portal no longer says.
#[cfg(all(target_os = "linux", feature = "system-theme"))]
pub fn apply(setting: appearance::AppearanceSetting, preferences: &mut SystemPreferences) {
    setting.apply(preferences);
    preferences.regional = preferences
        .regional
        .or(platform_core::system_regional_preferences_from_env());
}

#[cfg(target_os = "windows")]
fn read_os(winit_scheme: Option<ColorScheme>, today: Option<LocalDate>) -> SystemPreferences {
    let locales = windows::locales();
    SystemPreferences {
        color_scheme: winit_scheme,
        reduced_motion: windows::reduced_motion(),
        high_contrast: windows::high_contrast(),
        regional: windows::regional_preferences(locales.first()),
        locales,
        text_scale: windows::text_scale(),
        today,
    }
}

#[cfg(target_os = "macos")]
fn read_os(winit_scheme: Option<ColorScheme>, today: Option<LocalDate>) -> SystemPreferences {
    let locales = macos::locales();
    SystemPreferences {
        color_scheme: winit_scheme,
        reduced_motion: macos::reduced_motion(),
        high_contrast: macos::high_contrast(),
        regional: macos::regional_preferences(locales.first()),
        locales,
        text_scale: platform_core::TextScale::UNSCALED,
        today,
    }
}

#[cfg(not(any(
    all(target_os = "linux", feature = "system-theme"),
    target_os = "windows",
    target_os = "macos"
)))]
fn read_os(winit_scheme: Option<ColorScheme>, today: Option<LocalDate>) -> SystemPreferences {
    SystemPreferences {
        color_scheme: winit_scheme,
        reduced_motion: None,
        high_contrast: None,
        locales: platform_core::system_locales_from_env(),
        regional: platform_core::system_regional_preferences_from_env(),
        text_scale: platform_core::TextScale::UNSCALED,
        today,
    }
}

/// The snapshot last delivered, so a re-read or a single changed key only produces an event when something moved, and the day its date was read on, so the loop wakes as that day ends.
#[derive(Default)]
pub struct PreferencesTracker {
    current: Option<SystemPreferences>,
    day: Option<LocalDay>,
}

impl PreferencesTracker {
    /// Reads afresh and remembers it, for a surface about to resume: it is owed the snapshot whether or not it changed.
    pub fn refresh(&mut self, window: &WinitWindow) -> SystemPreferences {
        let today = self.read_today();
        let preferences = read(window, today);
        self.current = Some(preferences.clone());
        preferences
    }

    /// The remembered snapshot, reading it first if there is none yet.
    pub fn current(&mut self, window: &WinitWindow) -> SystemPreferences {
        match &self.current {
            Some(preferences) => preferences.clone(),
            None => self.refresh(window),
        }
    }

    /// Reads again, answering the new snapshot only if it differs from the remembered one.
    pub fn reread(&mut self, window: &WinitWindow) -> Option<SystemPreferences> {
        let today = self.read_today();
        self.update(read(window, today))
    }

    pub fn update(&mut self, next: SystemPreferences) -> Option<SystemPreferences> {
        if self.current.as_ref() == Some(&next) {
            return None;
        }
        self.current = Some(next.clone());
        Some(next)
    }

    /// Changes one part of the remembered snapshot, answering the whole of it if that changed anything. `None` before the first read: whichever surface resumes first reads everything then.
    pub fn modify(
        &mut self,
        change: impl FnOnce(&mut SystemPreferences),
    ) -> Option<SystemPreferences> {
        let mut next = self.current.clone()?;
        change(&mut next);
        self.update(next)
    }

    /// When the loop should wake for the date to turn over: as the day last read ends. `None` while the system names no date.
    pub fn next_day_at(&self) -> Option<std::time::Instant> {
        self.day.map(|day| day.wake_at())
    }

    /// Reads the date again once the day last read has ended, answering the whole snapshot when that moved it.
    pub fn roll_day(&mut self) -> Option<SystemPreferences> {
        if !self.day.is_some_and(|day| day.has_ended()) {
            return None;
        }
        let today = self.read_today();
        self.modify(|preferences| preferences.today = today)
    }

    fn read_today(&mut self) -> Option<LocalDate> {
        self.day = LocalDay::now();
        self.day.map(|day| day.date())
    }
}

#[cfg(test)]
#[path = "tracker.test.rs"]
mod tests;
