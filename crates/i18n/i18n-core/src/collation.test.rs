use semantics_core::locale_tag;

use super::*;

/// `words` in the order of `locale`.
fn ordered<const N: usize>(locale: LocaleTag, mut words: [&'static str; N]) -> [&'static str; N] {
    words.sort_by_key(|word| BuiltinCollation.key(&locale, word));
    words
}

#[test]
fn an_accented_name_stands_beside_the_plain_one() {
    assert_eq!(
        ordered(
            locale_tag!("es"),
            [
                "Zoe", "Álvaro", "Bruno", "Alvaro", "alvarez", "Éric", "Eric"
            ]
        ),
        [
            "alvarez", "Alvaro", "Álvaro", "Bruno", "Eric", "Éric", "Zoe"
        ]
    );
}

#[test]
fn an_accent_is_read_the_same_however_it_is_written() {
    let key = |text| BuiltinCollation.key(&locale_tag!("en"), text);
    assert!(key("Cafe") < key("Cafe\u{301}") && key("Cafe\u{301}") < key("Cafes"));
    assert!(key("Cafe") < key("Café") && key("Café") < key("Cafes"));
}

#[test]
fn enye_is_a_letter_of_its_own_in_spanish_and_an_n_elsewhere() {
    let words = ["nube", "ñandú", "oso", "nz", "n\u{303}u"];
    assert_eq!(
        ordered(locale_tag!("es"), words),
        ["nube", "nz", "ñandú", "n\u{303}u", "oso"]
    );
    assert_eq!(
        ordered(locale_tag!("en"), ["nz", "ñandú", "nube"]),
        ["ñandú", "nube", "nz"]
    );
}

#[test]
fn digits_are_read_as_the_number_they_spell() {
    assert_eq!(
        ordered(
            locale_tag!("en"),
            ["file 10", "file 9", "file 09", "file 100", "file", "file a"]
        ),
        ["file", "file 9", "file 09", "file 10", "file 100", "file a"]
    );
    assert_eq!(
        ordered(locale_tag!("ar"), ["ملف ١٠", "ملف ٩"]),
        ["ملف ٩", "ملف ١٠"]
    );
}

#[test]
fn capitals_tell_apart_only_what_nothing_else_does() {
    assert_eq!(
        ordered(locale_tag!("en"), ["banana", "Apple", "apples", "apple"]),
        ["apple", "Apple", "apples", "banana"]
    );
}

#[test]
fn arabic_words_follow_the_alphabet_whatever_marks_they_carry() {
    assert_eq!(
        ordered(locale_tag!("ar"), ["ثوب", "أحمد", "باب", "إبراهيم", "تَمر"]),
        ["إبراهيم", "أحمد", "باب", "تَمر", "ثوب"]
    );
}

#[test]
fn letters_joined_in_one_sort_as_the_two_they_are() {
    assert_eq!(
        ordered(
            locale_tag!("en"),
            ["Aft", "Æsir", "Ada", "straße", "strasse", "strat"]
        ),
        ["Ada", "Æsir", "Aft", "strasse", "straße", "strat"]
    );
}
