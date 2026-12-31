//! The order of words as it is installed for the process. Its own binary because what is installed is process-wide.

use telar_i18n_core::{
    BuiltinCollation, Collation, CollationKey, LocaleTag, collation_key, locale_tag, set_collation,
    set_locale,
};

/// An order no language has: the reverse of the built-in one's first byte of text.
struct Backwards;

impl Collation for Backwards {
    fn key(&self, _locale: &LocaleTag, text: &str) -> CollationKey {
        text.bytes()
            .map(|byte| 255 - byte)
            .collect::<Vec<u8>>()
            .into()
    }
}

#[test]
fn words_follow_the_locale_in_force_until_another_order_is_installed() {
    set_locale(locale_tag!("es"));
    assert!(collation_key("nz") < collation_key("ña"));
    set_locale(locale_tag!("en"));
    assert!(collation_key("nz") > collation_key("ña"));
    assert_eq!(
        collation_key("nz"),
        BuiltinCollation.key(&locale_tag!("en"), "nz")
    );
    set_collation(&Backwards);
    assert!(collation_key("b") < collation_key("a"));
}
