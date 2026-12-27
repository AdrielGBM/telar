use super::*;

fn persian() -> RegionalPreferences {
    RegionalPreferences {
        first_day: Some(FirstDay::Sat),
        hour_cycle: Some(HourCycle::H23),
        calendar: Some(CalendarAlgorithm::Persian),
        digits: Some(Digits::ExtendedArabic),
    }
}

#[test]
fn preferences_read_back_from_what_they_are_written_as() {
    assert_eq!(persian().to_string(), "ca-persian-fw-sat-hc-h23-nu-arabext");
    let hijri = RegionalPreferences {
        calendar: Some(CalendarAlgorithm::Hijri(Some(
            HijriCalendarAlgorithm::Umalqura,
        ))),
        ..RegionalPreferences::default()
    };
    for preferences in [persian(), hijri, RegionalPreferences::default()] {
        assert_eq!(preferences.to_string().parse(), Ok(preferences));
    }
    assert_eq!("hc-h23-FW-Sat-nu-arabext-ca-persian".parse(), Ok(persian()));
}

#[test]
fn text_that_spells_no_preference_is_refused_by_name() {
    for text in [
        "monday",
        "fw-monday",
        "fw-xyz",
        "mu-celsius",
        "nu-roman",
        "fw",
        "fw-mon-t-en",
        "-",
    ] {
        let error = text.parse::<RegionalPreferences>().unwrap_err();
        assert_eq!(error, UnknownRegionalPreferences(text.to_string()));
        assert!(error.to_string().contains(text), "{error}");
    }
}

#[test]
fn a_platform_tag_gives_the_preferences_its_extension_carries_and_no_other() {
    let carried = RegionalPreferences::of_platform_tag;
    assert_eq!(
        carried("fa_IR-u-ca-persian-fw-sat-hc-h23-mu-celsius-nu-arabext"),
        persian()
    );
    assert_eq!(
        carried("en-US-u-fw-someday-hc-h23"),
        RegionalPreferences {
            hour_cycle: Some(HourCycle::H23),
            ..RegionalPreferences::default()
        }
    );
    for plain in ["en-US", "en-x-u-fw", "not a tag", ""] {
        assert_eq!(carried(plain), RegionalPreferences::default(), "{plain}");
    }
}

#[test]
fn each_preference_left_unset_is_taken_from_the_other_ones() {
    let monday = RegionalPreferences {
        first_day: Some(FirstDay::Mon),
        ..RegionalPreferences::default()
    };
    let both = monday.or(persian());
    assert_eq!(both.first_day, Some(FirstDay::Mon));
    assert_eq!(both.calendar, Some(CalendarAlgorithm::Persian));
}

#[test]
fn what_is_as_usual_is_not_set_apart() {
    let usual = RegionalPreferences {
        first_day: Some(FirstDay::Sun),
        ..persian()
    };
    assert_eq!(
        persian().apart_from(usual),
        RegionalPreferences {
            first_day: Some(FirstDay::Sat),
            ..RegionalPreferences::default()
        }
    );
    assert_eq!(
        persian().apart_from(RegionalPreferences::default()),
        persian()
    );
}
