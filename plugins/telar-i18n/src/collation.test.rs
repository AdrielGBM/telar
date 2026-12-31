use telar::locale_tag;

use super::*;

fn ordered<const N: usize>(locale: LocaleTag, mut words: [&'static str; N]) -> [&'static str; N] {
    words.sort_by_key(|word| CldrCollation.key(&locale, word));
    words
}

#[test]
fn a_letter_of_its_own_stands_where_its_language_puts_it() {
    assert_eq!(
        ordered(locale_tag!("sv"), ["zebra", "ål", "apa", "ö"]),
        ["apa", "zebra", "ål", "ö"]
    );
    assert_eq!(
        ordered(locale_tag!("de"), ["zebra", "ål", "apa", "ö"]),
        ["ål", "apa", "ö", "zebra"]
    );
}

/// Where both know a language, a table sorted before and after the full order is installed reads the same.
#[test]
fn the_built_in_order_agrees_in_the_languages_it_is_for() {
    let words = [
        "ñandú", "nz", "Álvaro", "Alvaro", "alvarez", "file 10", "file 9", "file", "Zoe", "éric",
        "Eric", "a-b", "a b",
    ];
    assert_eq!(
        ordered(locale_tag!("es"), words),
        by_the_built_in_order(locale_tag!("es"), words)
    );
    let words = [
        "أحمد",
        "إبراهيم",
        "باب",
        "ثوب",
        "تمر",
        "ملف ١٠",
        "ملف ٩",
        "هدى",
        "يوم",
    ];
    assert_eq!(
        ordered(locale_tag!("ar"), words),
        by_the_built_in_order(locale_tag!("ar"), words)
    );
}

fn by_the_built_in_order<const N: usize>(
    locale: LocaleTag,
    mut words: [&'static str; N],
) -> [&'static str; N] {
    words.sort_by_key(|word| BuiltinCollation.key(&locale, word));
    words
}
