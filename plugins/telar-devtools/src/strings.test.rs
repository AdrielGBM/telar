use super::*;
use telar::i18n::{LocaleTag, set_locale};

fn speak(locale: LocaleTag) {
    set_locale(locale);
}

#[test]
fn the_catalog_is_sorted_so_every_key_is_found() {
    CATALOG.assert_sorted();
    for key in CATALOG.entries.iter().map(|entry| entry.key) {
        assert_ne!(text(key), key, "{key} resolves to its own key");
    }
}

#[test]
fn every_message_is_in_every_language_the_devtools_speak() {
    for entry in CATALOG.entries {
        let in_it = entry.messages.iter().map(|(locale, _)| locale);
        assert!(in_it.eq(CATALOG.locales), "{}", entry.key);
    }
}

#[test]
fn a_value_is_put_into_its_message() {
    assert_eq!(text_with(FPS, "60"), "60 fps");
    assert_eq!(text(BUILD_FAILED), "Build failed");
}

#[test]
fn a_count_takes_the_form_its_language_gives_it() {
    assert_eq!(text_count(NODES, 1), "1 component");
    assert_eq!(text_count(NODES, 12), "12 components");
    speak(locale_tag!("es"));
    assert_eq!(text_count(ERRORS, 0), "0 errores");
    assert_eq!(text_count(ERRORS, 1), "1 error");
    speak(locale_tag!("ar"));
    assert_eq!(text_count(ERRORS, 2), "خطآن");
    assert_eq!(text_count(ERRORS, 5), "5 أخطاء");
}

#[test]
fn a_decimal_is_written_as_its_language_writes_it() {
    assert_eq!(tenths(16.66), "16.7");
    speak(locale_tag!("es"));
    assert_eq!(tenths(16.66), "16,7");
}
