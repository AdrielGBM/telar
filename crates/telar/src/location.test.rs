use std::cell::RefCell;
use std::rc::Rc;

use platform_core::{Location, LocationFormat};
use ui_core::dismiss::DismissRegistration;

use super::*;

fn at(path: &str) -> Location {
    LocationFormat::root().parse(path).unwrap()
}

#[test]
fn an_app_s_own_back_button_follows_whether_there_is_anything_to_go_back_from() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sees = seen.clone();
    reactive_core::effect(move || sees.borrow_mut().push(can_navigate_back()));
    platform_core::receive_location_history(vec![at("/")]);
    let last = || seen.borrow().last().copied().unwrap();
    assert!(!last());

    platform_core::push_location(at("/a"));
    assert!(last());
    assert!(navigate_back());
    assert!(!last());

    let dialog = DismissRegistration::new(|_| {});
    assert!(last(), "an open dialog is closed by going back");
    drop(dialog);
    assert!(!last());
    assert!(!navigate_back());
}
