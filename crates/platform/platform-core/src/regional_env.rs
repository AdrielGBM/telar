//! The regional preferences a POSIX environment declares: its time category, read apart from the language its messages are in.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
use crate::FirstDay;
#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
use crate::HourCycle;
use crate::{RegionalPreferences, posix_locale_to_bcp47};

/// The first day of the week and the clock of the locale this process's environment sets times in, where it sets them in another one than its messages: `LC_TIME=en_GB.UTF-8` beside `LANG=en_US.UTF-8`. Nothing where both are one, since the language then says as much, and nothing where the system's C library has no data for the locale to read.
pub fn system_regional_preferences_from_env() -> RegionalPreferences {
    regional_preferences_from_env(|name| std::env::var(name).ok(), conventions_of)
}

fn regional_preferences_from_env(
    var: impl Fn(&str) -> Option<String>,
    conventions: impl FnOnce(&str) -> Option<RegionalPreferences>,
) -> RegionalPreferences {
    let category = |name: &str| {
        ["LC_ALL", name, "LANG"]
            .into_iter()
            .find_map(|name| var(name).filter(|value| !value.is_empty()))
    };
    let Some(times) = category("LC_TIME") else {
        return RegionalPreferences::default();
    };
    let messages = category("LC_MESSAGES").and_then(|name| posix_locale_to_bcp47(&name).ok()?);
    match posix_locale_to_bcp47(&times) {
        Ok(Some(tag)) if messages.as_ref() != Some(&tag) => conventions(&times).unwrap_or_default(),
        Ok(_) => RegionalPreferences::default(),
        Err(error) => {
            tracing::warn!(
                "the environment writes times as `{times}`, which is no locale, so the active one decides: {error}"
            );
            RegionalPreferences::default()
        }
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn conventions_of(_name: &str) -> Option<RegionalPreferences> {
    None
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn conventions_of(name: &str) -> Option<RegionalPreferences> {
    // Fixed by the C library's binary interface, and declared only in its header.
    const WEEK_FIRST_DATE: libc::nl_item = 0x20066;
    const FIRST_WEEKDAY: libc::nl_item = 0x20068;

    let name = std::ffi::CString::new(name).ok()?;
    // SAFETY: the name is a C string that outlives the call, and a null base asks for a new locale.
    let locale =
        unsafe { libc::newlocale(libc::LC_TIME_MASK, name.as_ptr(), std::ptr::null_mut()) };
    if locale.is_null() {
        return None;
    }
    // SAFETY: the locale is live until it is freed below. The time format is a C string, the first weekday points to one byte, and the date the week is counted from is a number returned in place of a pointer.
    let (time_format, week_first_date, first_weekday) = unsafe {
        (
            std::ffi::CStr::from_ptr(libc::nl_langinfo_l(libc::T_FMT, locale))
                .to_string_lossy()
                .into_owned(),
            libc::nl_langinfo_l(WEEK_FIRST_DATE, locale) as usize as u32,
            *libc::nl_langinfo_l(FIRST_WEEKDAY, locale).cast::<u8>(),
        )
    };
    // SAFETY: made above, freed once, and nothing read from it is kept.
    unsafe { libc::freelocale(locale) };
    Some(RegionalPreferences {
        first_day: first_day(week_first_date, first_weekday),
        hour_cycle: hour_cycle(&time_format),
        ..RegionalPreferences::default()
    })
}

/// The day a week starts on, as the C library says it: the `first_weekday`th day, from 1, of a week counted from `week_first_date`, a Sunday or a Monday written as a number.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn first_day(week_first_date: u32, first_weekday: u8) -> Option<FirstDay> {
    let offset = match week_first_date {
        19971130 => 0,
        19971201 => 1,
        _ => return None,
    };
    let days = [
        FirstDay::Sun,
        FirstDay::Mon,
        FirstDay::Tue,
        FirstDay::Wed,
        FirstDay::Thu,
        FirstDay::Fri,
        FirstDay::Sat,
    ];
    let day = usize::from(first_weekday.checked_sub(1)?) + offset;
    Some(days[day % days.len()])
}

/// The hours a `strftime` format counts, by the first conversion in it that writes one.
#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
fn hour_cycle(format: &str) -> Option<HourCycle> {
    let mut rest = format;
    while let Some((_, conversion)) = rest.split_once('%') {
        let conversion = conversion.trim_start_matches(['E', 'O', '-', '_', '0', '^', '#']);
        let mut characters = conversion.chars();
        match characters.next()? {
            'I' | 'l' | 'r' => return Some(HourCycle::Clock12),
            'H' | 'k' | 'R' | 'T' => return Some(HourCycle::Clock24),
            _ => rest = characters.as_str(),
        }
    }
    None
}

#[cfg(test)]
#[path = "regional_env.test.rs"]
mod tests;
