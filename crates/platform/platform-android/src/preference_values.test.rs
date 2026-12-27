use super::*;

fn spelled(locales: &[LocaleTag]) -> Vec<String> {
    locales.iter().map(ToString::to_string).collect()
}

#[test]
fn a_locale_list_keeps_its_order() {
    assert_eq!(
        spelled(&split_language_tags("es-CL,en-US,fr")),
        ["es-CL", "en-US", "fr"]
    );
}

#[test]
fn an_empty_or_undetermined_list_is_empty() {
    assert!(split_language_tags("").is_empty());
    assert!(split_language_tags("und").is_empty());
}

#[test]
fn the_configuration_locale_is_a_tag() {
    assert_eq!(
        configuration_locale(Some("es"), Some("cl"))
            .map(|tag| tag.to_string())
            .as_deref(),
        Some("es-CL")
    );
    assert_eq!(
        configuration_locale(Some("EN"), None)
            .map(|tag| tag.to_string())
            .as_deref(),
        Some("en")
    );
    assert_eq!(
        configuration_locale(Some("pt"), Some(""))
            .map(|tag| tag.to_string())
            .as_deref(),
        Some("pt")
    );
    assert_eq!(configuration_locale(None, Some("US")), None);
    assert_eq!(configuration_locale(Some(""), None), None);
}

#[test]
fn only_removed_animations_count_as_reduced_motion() {
    assert!(animator_scale_reduces_motion(0.0));
    assert!(!animator_scale_reduces_motion(0.5));
    assert!(!animator_scale_reduces_motion(1.0));
    assert!(!animator_scale_reduces_motion(10.0));
}

#[test]
fn the_pointer_hovers_only_with_a_mouse_and_no_touch_screen_to_point_with() {
    assert_eq!(pointer_hover(false, true), PointerHover::Available);
    assert_eq!(pointer_hover(true, true), PointerHover::Unavailable);
    assert_eq!(pointer_hover(true, false), PointerHover::Unavailable);
    assert_eq!(pointer_hover(false, false), PointerHover::Unavailable);
}

#[test]
fn regional_preferences_are_read_off_the_first_tag_under_the_clock_setting() {
    let read = |tags, clock| regional_preferences(tags, clock).to_string();
    assert_eq!(
        read("en-US-u-fw-mon-mu-celsius,es-CL-u-fw-sat", None),
        "fw-mon"
    );
    assert_eq!(read("en-US-u-fw-mon", Some("24")), "fw-mon-hc-c24");
    assert_eq!(read("en-US-u-hc-h23", Some("12")), "hc-c12");
    assert_eq!(read("en-US", None), "");
    assert_eq!(read("", Some("")), "");
}
