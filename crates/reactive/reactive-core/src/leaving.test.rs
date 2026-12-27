use std::cell::RefCell;

use super::*;
use crate::{detached, dispose_owner, effect, owner_scope, reset_runtime, signal};

type Said = Rc<RefCell<Vec<&'static str>>>;

fn saying(said: &Said, word: &'static str) -> impl Fn() + 'static + use<> {
    let said = Rc::clone(said);
    move || said.borrow_mut().push(word)
}

#[test]
fn what_was_asked_runs_each_time_in_the_order_it_was_asked_for() {
    reset_runtime();
    let said = Said::default();
    on_leaving(saying(&said, "first"));
    on_leaving(saying(&said, "second"));

    tell_leaving();
    tell_leaving();

    assert_eq!(*said.borrow(), ["first", "second", "first", "second"]);
}

#[test]
fn a_component_that_went_earlier_is_not_told_and_what_has_no_owner_is() {
    reset_runtime();
    let said = Said::default();
    let component = owner_scope();
    let gone = component.id();
    on_leaving(saying(&said, "component"));
    detached(|| on_leaving(saying(&said, "application")));
    drop(component);
    dispose_owner(gone);

    tell_leaving();

    assert_eq!(*said.borrow(), ["application"]);
}

#[test]
fn what_it_writes_is_seen_by_every_effect_before_the_platform_goes_on() {
    reset_runtime();
    let draft = signal("");
    let stored = Rc::new(RefCell::new(Vec::new()));
    let storing = Rc::clone(&stored);
    effect(move || storing.borrow_mut().push(draft.get()));
    on_leaving(move || draft.set("Dear"));

    tell_leaving();

    assert_eq!(*stored.borrow(), ["", "Dear"]);
}

#[test]
fn one_that_panics_does_not_keep_the_others_from_writing() {
    reset_runtime();
    let said = Said::default();
    on_leaving(|| panic!("the disk is full"));
    on_leaving(saying(&said, "written"));

    let left = std::panic::catch_unwind(tell_leaving);

    assert!(left.is_err(), "the panic is raised once all have run");
    assert_eq!(*said.borrow(), ["written"]);
}

#[test]
fn one_may_withdraw_another_that_has_yet_to_run() {
    reset_runtime();
    let said = Said::default();
    let earlier = saying(&said, "earlier");
    let later = owner_scope();
    let gone = later.id();
    let word = saying(&said, "later");
    drop(later);
    on_leaving(move || {
        earlier();
        dispose_owner(gone);
    });
    crate::with_owner(Some(gone), || on_leaving(word));

    tell_leaving();

    assert_eq!(*said.borrow(), ["earlier"]);
}

#[test]
fn one_that_ends_the_application_itself_is_not_told_again_for_it() {
    reset_runtime();
    let said = Said::default();
    let word = saying(&said, "left");
    on_leaving(move || {
        word();
        tell_leaving();
    });

    tell_leaving();

    assert_eq!(*said.borrow(), ["left"]);
}
