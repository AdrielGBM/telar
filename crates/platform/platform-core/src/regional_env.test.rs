use super::*;

const BRITISH: RegionalPreferences = RegionalPreferences {
    first_day: Some(crate::FirstDay::Mon),
    hour_cycle: Some(HourCycle::Clock24),
    calendar: None,
    digits: None,
};

fn declared(pairs: &[(&str, &str)]) -> (RegionalPreferences, Option<String>) {
    let mut read = None;
    let preferences = regional_preferences_from_env(
        |name| {
            let found = pairs.iter().find(|(variable, _)| *variable == name);
            found.map(|(_, value)| value.to_string())
        },
        |name| {
            read = Some(name.to_string());
            Some(BRITISH)
        },
    );
    (preferences, read)
}

#[test]
fn times_set_in_another_locale_than_the_messages_say_the_week_and_the_clock() {
    let (preferences, read) = declared(&[("LANG", "en_US.UTF-8"), ("LC_TIME", "en_GB.UTF-8")]);
    assert_eq!(preferences, BRITISH);
    assert_eq!(read.as_deref(), Some("en_GB.UTF-8"));

    let (preferences, _) = declared(&[("LANG", "en_GB.UTF-8"), ("LC_MESSAGES", "en_US.UTF-8")]);
    assert_eq!(preferences, BRITISH);
}

#[test]
fn times_in_the_language_of_the_messages_leave_everything_to_the_locale() {
    for pairs in [
        &[("LANG", "en_GB.UTF-8")][..],
        &[("LANG", "en_GB.UTF-8"), ("LC_TIME", "en_GB.utf8")],
        &[("LANG", "en_US.UTF-8"), ("LC_TIME", "")],
        &[("LC_ALL", "en_US.UTF-8"), ("LC_TIME", "en_GB.UTF-8")],
        &[("LANG", "en_US.UTF-8"), ("LC_TIME", "C.UTF-8")],
        &[("LANG", "en_US.UTF-8"), ("LC_TIME", "12_34")],
        &[],
    ] {
        let (preferences, read) = declared(pairs);
        assert_eq!(preferences, RegionalPreferences::default(), "{pairs:?}");
        assert_eq!(read, None, "{pairs:?}");
    }
}

#[test]
fn a_time_format_says_the_hours_it_counts() {
    let cases = [
        ("%r", Some(HourCycle::Clock12)),
        ("%I:%M:%S  %p", Some(HourCycle::Clock12)),
        ("%Z %-l:%M", Some(HourCycle::Clock12)),
        ("%T", Some(HourCycle::Clock24)),
        ("%OH:%OM:%OS", Some(HourCycle::Clock24)),
        ("%% %M", None),
        ("%", None),
    ];
    for (format, cycle) in cases {
        assert_eq!(hour_cycle(format), cycle, "{format}");
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn a_week_starts_on_the_day_the_c_library_counts_to() {
    assert_eq!(first_day(19971130, 1), Some(FirstDay::Sun));
    assert_eq!(first_day(19971130, 2), Some(FirstDay::Mon));
    assert_eq!(first_day(19971130, 7), Some(FirstDay::Sat));
    assert_eq!(first_day(19971201, 1), Some(FirstDay::Mon));
    assert_eq!(first_day(19971201, 7), Some(FirstDay::Sun));
    assert_eq!(first_day(0, 1), None);
    assert_eq!(first_day(19971130, 0), None);
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn the_locale_every_c_library_holds_is_read_and_one_it_lacks_says_nothing() {
    assert_eq!(
        conventions_of("C"),
        Some(RegionalPreferences {
            first_day: Some(FirstDay::Sun),
            hour_cycle: Some(HourCycle::Clock24),
            ..RegionalPreferences::default()
        })
    );
    assert_eq!(conventions_of("zz_ZZ.UTF-8"), None);
}
