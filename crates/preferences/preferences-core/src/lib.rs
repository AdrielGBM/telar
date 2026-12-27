//! The user's system preferences as reactive state: written by the runner from `Event::SystemPreferencesChanged`, read by anything that should follow them. Beside them, the reduced-motion, high-contrast and regional choices an app makes for itself, which win over the system's while they are set, and the high-contrast choice a surface makes for itself, which wins over both on that surface.
//!
//! One signal per field, so a view that reads only the locales does not re-render when the color scheme flips.
//!
//! Its own crate so the consumers below the facade can follow it without the facade: `theme-core` drives `follow_system_scheme` from the color scheme, `motion-core` reads reduced motion on every frame, and `telar-embed` writes a guest's copy across the embedding boundary. It sits on `platform-core` for the snapshot type and on `reactive-core` for the signals; `platform-core` stays clear of the reactive runtime, so the store cannot live there.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

pub use platform_core::{
    CalendarAlgorithm, ColorScheme, Digits, FirstDay, HijriCalendarAlgorithm, HourCycle, LocalDate,
    LocaleTag, RegionalPreferences, SystemPreferences, TextScale, UnknownRegionalPreferences,
};
use reactive_core::{RwSignal, detached, signal};

reactive_core::dropless_thread_local! {
    static COLOR_SCHEME: RwSignal<Option<ColorScheme>> = detached(|| signal(None));
    static REDUCED_MOTION: RwSignal<Option<bool>> = detached(|| signal(None));
    static HIGH_CONTRAST: RwSignal<Option<bool>> = detached(|| signal(None));
    static LOCALES: RwSignal<Vec<LocaleTag>> = detached(|| signal(Vec::new()));
    static REGIONAL: RwSignal<RegionalPreferences> = detached(|| signal(RegionalPreferences::default()));
    static TEXT_SCALE: RwSignal<TextScale> = detached(|| signal(TextScale::UNSCALED));
    static TODAY: RwSignal<Option<LocalDate>> = detached(|| signal(None));
    static REDUCED_MOTION_OVERRIDE: RwSignal<Option<bool>> = detached(|| signal(None));
    static REGIONAL_OVERRIDE: RwSignal<RegionalPreferences> = detached(|| signal(RegionalPreferences::default()));
}

reactive_core::surface_scoped! {
    /// The active surface's own high-contrast choice, in place of the application's and the system's while it has one.
    scoped contrast: bool as Option<bool> = None;
    context HighContrastContext;
}

/// Replaces the preferences everything reads, notifying only the fields that changed. The runner calls this; a test or a tool without one can call it to stand in for the platform.
pub fn set_system_preferences(preferences: SystemPreferences) {
    let SystemPreferences {
        color_scheme,
        reduced_motion,
        high_contrast,
        locales,
        regional,
        text_scale,
        today,
    } = preferences;
    reactive_core::batch(|| {
        replace(&COLOR_SCHEME, color_scheme);
        replace(&REDUCED_MOTION, reduced_motion);
        replace(&HIGH_CONTRAST, high_contrast);
        replace(&LOCALES, locales);
        replace(&REGIONAL, regional);
        replace(&TEXT_SCALE, text_scale);
        replace(&TODAY, today);
    });
}

fn replace<T: Clone + PartialEq + 'static>(
    slot: &'static std::thread::LocalKey<RwSignal<T>>,
    value: T,
) {
    slot.with(|signal| {
        if signal.peek_with(|current| *current != value) {
            signal.set(value);
        }
    });
}

/// Reactive read of every field as the system reported it; subscribes the caller to all seven.
pub fn use_system_preferences() -> SystemPreferences {
    SystemPreferences {
        color_scheme: use_color_scheme(),
        reduced_motion: use_system_reduced_motion(),
        high_contrast: use_system_high_contrast(),
        locales: use_preferred_locales(),
        regional: use_system_regional_preferences(),
        text_scale: use_text_scale(),
        today: use_today(),
    }
}

/// Non-reactive read of what the system reported, for event handlers and bridges.
pub fn peek_system_preferences() -> SystemPreferences {
    SystemPreferences {
        color_scheme: COLOR_SCHEME.with(|s| s.peek()),
        reduced_motion: REDUCED_MOTION.with(|s| s.peek()),
        high_contrast: HIGH_CONTRAST.with(|s| s.peek()),
        locales: LOCALES.with(|s| s.peek()),
        regional: REGIONAL.with(|s| s.peek()),
        text_scale: text_scale(),
        today: today(),
    }
}

/// `None` until the platform reports one, and wherever it cannot.
pub fn use_color_scheme() -> Option<ColorScheme> {
    COLOR_SCHEME.with(|s| s.get())
}

/// Whether the app runs with less motion: the [`peek_reduced_motion_override`] while one is set, the system's preference otherwise. `None` only while both are unknown.
pub fn use_reduced_motion() -> Option<bool> {
    use_reduced_motion_override().or_else(use_system_reduced_motion)
}

/// Non-reactive [`use_reduced_motion`], for the frame clock: it asks on every tick and must neither subscribe whatever happens to be running nor clone the locale list to answer.
pub fn reduced_motion() -> Option<bool> {
    peek_reduced_motion_override().or_else(|| REDUCED_MOTION.with(|s| s.peek()))
}

/// `Some(true)` when the user asked the system for less motion; `None` where the platform cannot say. Ignores the app's [`peek_reduced_motion_override`].
pub fn use_system_reduced_motion() -> Option<bool> {
    REDUCED_MOTION.with(|s| s.get())
}

/// Fixes reduced motion for this app whatever the system says: `Some(true)` for less motion, `Some(false)` for all of it, `None` to follow the system again. A fixed value holds until the app changes it, through every change the system reports meanwhile.
pub fn set_reduced_motion_override(reduced: Option<bool>) {
    REDUCED_MOTION_OVERRIDE.with(|s| {
        if s.peek() != reduced {
            s.set(reduced);
        }
    });
}

/// The override now, without subscribing.
pub fn peek_reduced_motion_override() -> Option<bool> {
    REDUCED_MOTION_OVERRIDE.with(|s| s.peek())
}

/// The override, read reactively.
pub fn use_reduced_motion_override() -> Option<bool> {
    REDUCED_MOTION_OVERRIDE.with(|s| s.get())
}

/// Whether the active surface is shown with more contrast: its own choice ([`set_surface_high_contrast`]) while it has one, else the [`peek_high_contrast_override`] while one is set, else the system's preference. `None` only while all three are unknown.
pub fn use_high_contrast() -> Option<bool> {
    contrast().get().or_else(use_system_high_contrast)
}

/// Non-reactive [`use_high_contrast`], for event handlers and the paint pass.
pub fn high_contrast() -> Option<bool> {
    contrast()
        .peek()
        .or_else(|| HIGH_CONTRAST.with(|s| s.peek()))
}

/// `Some(true)` when the user asked the system for more contrast; `None` where the platform cannot say. Ignores the app's [`peek_high_contrast_override`] and any surface's own choice.
pub fn use_system_high_contrast() -> Option<bool> {
    HIGH_CONTRAST.with(|s| s.get())
}

/// Fixes high contrast for every surface without a choice of its own, whatever the system says: `Some(true)` for more contrast, `Some(false)` for the regular palette, `None` to follow the system again. A fixed value holds through every change the system reports meanwhile.
pub fn set_high_contrast_override(high: Option<bool>) {
    contrast().set(high);
}

/// The application's override now, whatever the active surface's own choice, without subscribing.
pub fn peek_high_contrast_override() -> Option<bool> {
    contrast().peek_thread()
}

/// Gives the active surface a high-contrast choice of its own, or with `None` hands it back to the application's and the system's.
pub fn set_surface_high_contrast(high: Option<bool>) {
    contrast().set_surface(high.as_ref());
}

/// Reactive read of the active surface's own high-contrast choice, `None` where it follows the application's and the system's.
pub fn use_surface_high_contrast() -> Option<bool> {
    contrast().surface()
}

/// Most preferred first; empty where the platform reports none.
pub fn use_preferred_locales() -> Vec<LocaleTag> {
    LOCALES.with(|s| s.get())
}

/// How dates, times and numbers are written in the app: each preference the app's own ([`peek_regional_preferences_override`]) while it sets one, else what the user set in the system, else `None`, which leaves it to the active locale.
pub fn use_regional_preferences() -> RegionalPreferences {
    use_regional_preferences_override().or(use_system_regional_preferences())
}

/// What the user set in the system about how dates, times and numbers are written, apart from their language. Ignores the app's [`peek_regional_preferences_override`].
pub fn use_system_regional_preferences() -> RegionalPreferences {
    REGIONAL.with(|s| s.get())
}

/// Fixes for this app each preference `regional` sets, whatever the system and the locale say, and leaves the rest to them; the default leaves them all. A fixed one holds until the app changes it, through every change of locale and every change the system reports meanwhile.
///
/// To change one and keep the others, start from the choice in force:
///
/// ```
/// use telar_preferences_core::{
///     FirstDay, RegionalPreferences, peek_regional_preferences_override,
///     set_regional_preferences_override,
/// };
///
/// set_regional_preferences_override(RegionalPreferences {
///     first_day: Some(FirstDay::Mon),
///     ..peek_regional_preferences_override()
/// });
/// ```
pub fn set_regional_preferences_override(regional: RegionalPreferences) {
    replace(&REGIONAL_OVERRIDE, regional);
}

/// The app's own regional preferences now, without subscribing.
pub fn peek_regional_preferences_override() -> RegionalPreferences {
    REGIONAL_OVERRIDE.with(|s| s.peek())
}

/// The app's own regional preferences, read reactively.
pub fn use_regional_preferences_override() -> RegionalPreferences {
    REGIONAL_OVERRIDE.with(|s| s.get())
}

/// What the user asked every text to be multiplied by, [`TextScale::UNSCALED`] where the platform has no such setting or cannot read it.
pub fn use_text_scale() -> TextScale {
    TEXT_SCALE.with(|s| s.get())
}

/// Non-reactive [`use_text_scale`].
pub fn text_scale() -> TextScale {
    TEXT_SCALE.with(|s| s.peek())
}

/// The date it is where the user is, `None` where the platform cannot say. It changes as the user's local midnight passes, so a view that shows it follows the turn of the day.
pub fn use_today() -> Option<LocalDate> {
    TODAY.with(|s| s.get())
}

/// Non-reactive [`use_today`], for event handlers.
pub fn today() -> Option<LocalDate> {
    TODAY.with(|s| s.peek())
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
