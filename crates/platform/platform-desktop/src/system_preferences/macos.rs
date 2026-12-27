//! macOS' answers: the accessibility display options on `NSWorkspace`, `NSLocale`'s preferred languages and the formats of the region the user chose, plus the notifications that say one of them changed.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
use objc2_foundation::{
    NSCalendar, NSCalendarIdentifierGregorian, NSCurrentLocaleDidChangeNotification,
    NSDateFormatter, NSLocale, NSNotification, NSNotificationCenter, NSString,
};
use platform_core::{FirstDay, HourCycle, LocaleTag, RegionalPreferences};

use super::formats::{hour_cycle, set_apart, tag_of_identifier};

pub fn reduced_motion() -> Option<bool> {
    Some(NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion())
}

pub fn high_contrast() -> Option<bool> {
    Some(NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast())
}

/// In the order System Settings lists them, which the system names in BCP 47 (`es-CL`, `es-419`).
pub fn locales() -> Vec<LocaleTag> {
    platform_core::platform_locales(
        NSLocale::preferredLanguages()
            .iter()
            .map(|language| language.to_string()),
    )
}

/// What the user set in the region settings apart from `language`, the first of their preferred languages.
pub fn regional_preferences(language: Option<&LocaleTag>) -> RegionalPreferences {
    let current = NSLocale::currentLocale();
    let identifier = current.localeIdentifier().to_string();
    let plain = identifier.split('@').next().unwrap_or_default();
    let usual = NSLocale::localeWithLocaleIdentifier(&NSString::from_str(plain));
    let usual_calendar =
        NSCalendar::calendarWithIdentifier(unsafe { NSCalendarIdentifierGregorian });
    if let Some(calendar) = &usual_calendar {
        calendar.setLocale(Some(&usual));
    }
    let set = RegionalPreferences {
        first_day: first_day(&NSCalendar::currentCalendar()),
        hour_cycle: clock_of(&current),
        ..RegionalPreferences::of_platform_tag(&tag_of_identifier(&identifier))
    };
    let usual = RegionalPreferences {
        first_day: usual_calendar.as_deref().and_then(first_day),
        hour_cycle: clock_of(&usual),
        ..RegionalPreferences::default()
    };
    set_apart(set, usual, LocaleTag::parse(plain).ok().as_ref(), language)
}

fn first_day(calendar: &NSCalendar) -> Option<FirstDay> {
    match calendar.firstWeekday() {
        1 => Some(FirstDay::Sun),
        2 => Some(FirstDay::Mon),
        3 => Some(FirstDay::Tue),
        4 => Some(FirstDay::Wed),
        5 => Some(FirstDay::Thu),
        6 => Some(FirstDay::Fri),
        7 => Some(FirstDay::Sat),
        _ => None,
    }
}

/// The hours a time is written with in `locale`, which the current one answers as the user's 24-hour switch says: `j` stands for whichever hour the locale prefers.
fn clock_of(locale: &NSLocale) -> Option<HourCycle> {
    let pattern = NSDateFormatter::dateFormatFromTemplate_options_locale(
        &NSString::from_str("j"),
        0,
        Some(locale),
    )?;
    hour_cycle(&pattern.to_string())
}

type Observer = (
    Retained<NSNotificationCenter>,
    Retained<ProtocolObject<dyn NSObjectProtocol>>,
);

reactive_local::dropless_thread_local! {
    static OBSERVERS: ManuallyDrop<RefCell<Vec<Observer>>> = const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

/// Calls `on_change` whenever the accessibility display options or the current locale change, until the next call replaces it.
///
/// The display options are announced on `NSWorkspace`'s own notification center, not the default one, and the locale on the default one.
pub fn watch(on_change: impl Fn() + Send + Sync + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| on_change());
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    let default = NSNotificationCenter::defaultCenter();
    let observers = unsafe {
        [
            (
                workspace.clone(),
                workspace.addObserverForName_object_queue_usingBlock(
                    Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                    None,
                    None,
                    &block,
                ),
            ),
            (
                default.clone(),
                default.addObserverForName_object_queue_usingBlock(
                    Some(NSCurrentLocaleDidChangeNotification),
                    None,
                    None,
                    &block,
                ),
            ),
        ]
    };
    OBSERVERS.with(|slot| {
        let mut slot = slot.borrow_mut();
        for (center, token) in slot.drain(..) {
            unsafe { center.removeObserver(token.as_ref()) };
        }
        slot.extend(observers);
    });
}
