use reactive_core::signal;

use super::*;

fn weight(style: Vec<u16>, value: Option<u16>) -> Vec<u16> {
    style.declaring_if(value, |mut style, weight| {
        style.push(weight);
        style
    })
}

#[test]
fn a_value_declares_itself_and_an_option_declares_what_it_holds() {
    assert_eq!(Handed(600u16).declared(), Some(600));
    assert_eq!(Handed(Some(600u16)).declared(), Some(600));
    assert_eq!(Handed(None::<u16>).declared(), None);
}

#[test]
fn nothing_declared_leaves_the_style_as_it_was() {
    assert_eq!(weight(vec![400], Handed(None::<u16>).declared()), [400]);
    assert_eq!(weight(vec![400], Handed(700u16).declared()), [400, 700]);
}

#[test]
fn an_absent_value_is_followed_from_a_value_or_a_reading_of_one() {
    let held = signal(None);
    let handed = follow_declared(move || Handed(held.get()).declared());
    assert_eq!(handed.get(), None);
    held.set(Some(4.0f32));
    assert_eq!(handed.get(), Some(4.0));

    let width = signal(2.0f32);
    let reading = follow_declared(move || Handed(width).declared());
    width.set(3.0);
    assert_eq!(reading.get(), Some(3.0));
}

#[test]
fn whether_a_value_is_declared_is_settled_as_it_is_built_and_which_it_is_goes_on_being_followed() {
    let held = signal(None);
    let handed = move || follow_declared(move || Handed(held.get()).declared());
    assert!(built_with(handed()).is_none());

    held.set(Some(4u16));
    let built = built_with(handed()).unwrap();
    held.set(Some(5));
    assert_eq!(built.get(), 5);
    held.set(None);
    assert_eq!(built.get(), 4);
}
