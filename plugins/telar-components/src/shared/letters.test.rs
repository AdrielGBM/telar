use telar::{LocaleTag, set_locale};

use super::*;

fn in_language(tag: &str) {
    set_locale(LocaleTag::parse(tag).unwrap());
}

/// How the first letters of two texts stand for each other.
fn likeness(one: &str, other: &str) -> Option<Likeness> {
    letters(one)[0].likeness(&letters(other)[0])
}

#[test]
fn case_and_diacritics_do_not_tell_letters_apart_composed_or_not() {
    in_language("en");
    for (one, other) in [("É", "e"), ("e\u{301}", "é"), ("ế", "E"), ("Ø", "o")] {
        assert_eq!(likeness(one, other), Some(Likeness::Same), "{one} {other}");
    }
    assert_eq!(likeness("e", "a"), None);
}

#[test]
fn a_letter_of_the_language_s_own_is_only_like_the_plain_one() {
    for (language, letter, plain) in [
        ("es", "ñ", "n"),
        ("es-CL", "Ñ", "n"),
        ("es", "n\u{303}", "n"),
        ("sv", "å", "a"),
        ("vi", "ậ", "a"),
        ("pl", "ł", "l"),
        ("tr", "I", "i"),
        ("ru", "й", "и"),
    ] {
        in_language(language);
        assert_eq!(likeness(letter, letter), Some(Likeness::Same));
        assert_eq!(
            likeness(letter, plain),
            Some(Likeness::Alike),
            "{letter} in {language}"
        );
    }
    in_language("pt");
    assert_eq!(likeness("ñ", "n"), Some(Likeness::Same));
}

#[test]
fn a_letter_stands_where_the_text_has_it_with_its_diacritics() {
    in_language("en");
    let at = |text: &str| -> Vec<Range<usize>> {
        letters(text).into_iter().map(|letter| letter.at).collect()
    };
    assert_eq!(at("año"), [0..1, 1..3, 3..4]);
    assert_eq!(at("an\u{303}o"), [0..1, 1..4, 4..5]);
    assert_eq!(at("aßo"), [0..1, 1..3, 1..3, 3..4]);
}

#[test]
fn the_marks_of_other_scripts_still_tell_letters_apart() {
    in_language("ja");
    assert_ne!(letters("が").len(), letters("か").len());
}
