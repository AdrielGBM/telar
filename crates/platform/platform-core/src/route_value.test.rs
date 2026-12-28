use std::fmt::Debug;

use super::*;
use crate::locale_tag;

fn round_trips<T: RouteValue + PartialEq + Debug>(value: T, text: &str) {
    assert_eq!(value.to_text(), text);
    assert_eq!(T::from_text(text), Some(value));
}

#[test]
fn a_value_is_written_plainly_and_read_back() {
    round_trips(String::from("blue & green"), "blue & green");
    round_trips(true, "true");
    round_trips('ñ', "ñ");
    round_trips(-3i8, "-3");
    round_trips(u64::MAX, "18446744073709551615");
    round_trips(0.1f32, "0.1");
    round_trips(locale_tag!("es-CL"), "es-CL");
}

#[test]
fn a_text_that_writes_no_value_of_the_type_is_not_read() {
    assert_eq!(u8::from_text("256"), None);
    assert_eq!(u32::from_text(""), None);
    assert_eq!(bool::from_text("yes"), None);
    assert_eq!(f64::from_text("NaN"), None, "it would equal no route");
    assert_eq!(LocaleTag::from_text("not a tag"), None);
}

#[test]
fn a_location_is_written_as_its_address() {
    let orders = Location::root()
        .segment("account")
        .with_param("tab", "past orders")
        .with_fragment("latest");
    round_trips(orders, "/account?tab=past%20orders#latest");
    round_trips(Location::root(), "/");
}

#[test]
fn a_location_never_leads_outside_the_app() {
    let account = Some(Location::root().segment("account"));
    assert_eq!(
        Location::from_text("https://elsewhere.example/account"),
        account
    );
    let read = Location::from_text("//elsewhere.example/account").expect("some place in the app");
    assert!(read.to_text().starts_with('/') && !read.to_text().starts_with("//"));
}

#[test]
fn a_location_is_written_in_no_locale() {
    let localized = Location::root()
        .segment("account")
        .with_locale(locale_tag!("es"));
    assert_eq!(localized.to_text(), "/account");
}
