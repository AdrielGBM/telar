use super::*;

fn direction(tag: &str) -> Direction {
    Direction::for_locale(&LocaleTag::parse(tag).unwrap())
}

#[test]
fn right_to_left_languages_are_recognized_with_and_without_a_region() {
    for tag in ["ar", "ar-EG", "he_IL", "fa", "ur-PK", "HE"] {
        assert_eq!(direction(tag), Direction::Rtl, "{tag}");
    }
}

#[test]
fn languages_written_in_several_scripts_default_to_left_to_right() {
    for tag in ["ha", "ha-NG", "uz", "uz_UZ", "az", "pa"] {
        assert_eq!(direction(tag), Direction::Ltr, "{tag}");
    }
}

#[test]
fn a_right_to_left_script_subtag_decides() {
    for tag in [
        "uz-Arab",
        "az-Arab",
        "az_Arab_IR",
        "pa-arab",
        "ff-Adlm",
        "man-Nkoo",
    ] {
        assert_eq!(direction(tag), Direction::Rtl, "{tag}");
    }
}

#[test]
fn a_left_to_right_script_subtag_decides() {
    for tag in ["sr-Cyrl", "uz-Latn", "az-Cyrl-AZ", "ar-Latn", "zh-Hant-TW"] {
        assert_eq!(direction(tag), Direction::Ltr, "{tag}");
    }
}

#[test]
fn everything_else_is_left_to_right() {
    for tag in ["en", "es-AR", "ja", "zz"] {
        assert_eq!(direction(tag), Direction::Ltr, "{tag}");
    }
}

#[test]
fn text_reads_in_the_direction_of_its_first_strong_letter() {
    assert_eq!(Direction::of_text("https://"), Some(Direction::Ltr));
    assert_eq!(Direction::of_text(".example.com"), Some(Direction::Ltr));
    assert_eq!(Direction::of_text("١٢ بريد"), Some(Direction::Rtl));
    assert_eq!(Direction::of_text("(بريد) mail"), Some(Direction::Rtl));
}

#[test]
fn text_without_a_strong_letter_has_no_direction_of_its_own() {
    for text in ["", "42", "://", "\u{2013}\u{2013}"] {
        assert_eq!(Direction::of_text(text), None, "{text:?}");
    }
}
