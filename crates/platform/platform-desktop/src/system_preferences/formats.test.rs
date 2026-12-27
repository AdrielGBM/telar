use super::*;

fn regional(words: &str) -> RegionalPreferences {
    words.parse().expect("regional preferences")
}

fn apart(set: &str, usual: &str, formats: &str, language: &str) -> String {
    let tag = |tag: &str| tag.parse::<LocaleTag>().expect("a locale tag");
    set_apart(
        regional(set),
        regional(usual),
        Some(&tag(formats)),
        Some(&tag(language)),
    )
    .to_string()
}

#[test]
fn formats_nobody_changed_leave_everything_to_the_locale() {
    let usual = "ca-gregory-fw-sun-hc-c12-nu-latn";
    assert_eq!(apart(usual, usual, "en-US", "en-US"), "");
}

#[test]
fn a_format_changed_by_hand_is_the_only_one_said() {
    assert_eq!(
        apart("fw-mon-hc-c12", "fw-sun-hc-c12", "en-US", "en-US"),
        "fw-mon"
    );
    assert_eq!(
        apart(
            "ca-buddhist-fw-sun-nu-latn",
            "ca-gregory-fw-sun-nu-latn",
            "en-US",
            "en-US"
        ),
        "ca-buddhist"
    );
}

#[test]
fn the_formats_of_another_region_say_its_week_and_its_clock() {
    let british = "ca-gregory-fw-mon-hc-c24-nu-latn";
    assert_eq!(apart(british, british, "en-GB", "en-US"), "fw-mon-hc-c24");
    assert_eq!(apart(british, british, "en-GB", "en"), "fw-mon-hc-c24");
}

#[test]
fn a_time_pattern_says_the_hours_it_counts_outside_its_quotes() {
    let cases = [
        ("h:mm tt", Some(HourCycle::Clock12)),
        ("tt K:mm", Some(HourCycle::Clock12)),
        ("HH:mm", Some(HourCycle::Clock24)),
        ("'h' HH", Some(HourCycle::Clock24)),
        ("mm", None),
    ];
    for (pattern, cycle) in cases {
        assert_eq!(hour_cycle(pattern), cycle, "{pattern}");
    }
}

#[test]
fn a_locale_identifier_becomes_the_tag_that_says_the_same() {
    assert_eq!(tag_of_identifier("es_CL"), "es-CL");
    assert_eq!(
        tag_of_identifier("ar_SA@calendar=gregorian;currency=SAR;numbers=latn"),
        "ar-SA-u-ca-gregory-nu-latn"
    );
    assert_eq!(tag_of_identifier("en_GB@rg=clzzzz"), "en-GB");
}
