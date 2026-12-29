use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use reactive_core::{effect, signal};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::test_server::{
    ApiError, FRESH, Once, Rows, Todos, aborted, asked, mount, pass, reply, run, turn,
};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

/// How many times an effect reading `read` ran since it was made, that one left out.
fn wakes(read: impl Fn() + 'static) -> impl Fn() -> usize {
    let runs = Rc::new(RefCell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        read();
        *counted.borrow_mut() += 1;
    });
    move || *runs.borrow() - 1
}

fn rows(todos: Remote<Todos>) -> Option<Rows> {
    todos.data().map(|rows| rows.to_vec())
}

#[test]
fn a_resource_loads_and_then_shows_what_arrived() {
    let _run = run();
    let todos = remote(|| Todos(1));
    assert!(todos.get().is_loading());
    assert_eq!(todos.activity(), Activity::Fetching);

    turn();
    assert_eq!(asked(), ["todos/1"]);
    reply("todos/1", Ok(vec!["Milk"]));
    assert_eq!(rows(todos), Some(vec!["Milk"]));
    assert_eq!(todos.activity(), Activity::Idle);
}

#[test]
fn one_that_cannot_be_had_shows_why() {
    let _run = run();
    let todos = remote(|| Todos(1));
    turn();
    reply("todos/1", Err(ApiError::Missing));
    assert_eq!(todos.get().as_failed(), Some(&ApiError::Missing));
    assert_eq!(todos.refresh_error(), None, "it is no refresh that failed");
    assert_eq!(todos.activity(), Activity::Idle);
}

#[test]
fn a_new_key_is_asked_for_and_the_one_before_it_given_up_on() {
    let _run = run();
    let page = signal(1);
    let todos = remote(move || Todos(page.get()));
    turn();
    page.set(2);
    assert_eq!(aborted(), ["todos/1"]);
    turn();
    assert_eq!(asked(), ["todos/1", "todos/2"]);
    reply("todos/2", Ok(vec!["Bread"]));
    assert_eq!(rows(todos), Some(vec!["Bread"]));

    page.set(1);
    assert!(todos.get().is_loading(), "nothing of the first was kept");
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    page.set(2);
    assert_eq!(rows(todos), Some(vec!["Bread"]), "what is fresh is shown");
    turn();
    assert_eq!(asked(), ["todos/1"], "and not asked for again");
}

#[test]
fn a_key_worked_out_again_as_the_same_asks_for_nothing() {
    let _run = run();
    let letters = signal("a");
    let _todos = remote(move || Todos(letters.get().len() as u32));
    turn();
    letters.set("b");
    turn();
    assert_eq!(asked(), ["todos/1"]);
    assert!(aborted().is_empty());
}

#[test]
fn one_that_depends_on_another_asks_for_nothing_until_that_arrives() {
    let _run = run();
    let user = remote(|| Todos(1));
    let projects = remote_when(move || user.data().map(|user| Once(user.len() as u32)));
    turn();
    assert_eq!(asked(), ["todos/1"]);
    assert_eq!(projects.get(), RemoteState::Idle);
    assert_eq!(projects.activity(), Activity::Idle);

    reply("todos/1", Ok(vec!["a", "b", "c"]));
    assert!(projects.get().is_loading());
    turn();
    assert_eq!(asked(), ["once/3"]);
}

#[test]
fn a_refresh_that_brings_the_same_wakes_nobody() {
    let _run = run();
    let todos = remote(|| Todos(1));
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    let before = todos.data();
    let woken = wakes(move || {
        todos.get();
    });

    todos.refresh();
    assert_eq!(todos.activity(), Activity::Fetching);
    turn();
    assert_eq!(asked(), ["todos/1", "todos/1"], "fresh or not");
    reply("todos/1", Ok(vec!["Milk"]));
    assert_eq!(woken(), 0);
    assert!(Rc::ptr_eq(&before.unwrap(), &todos.data().unwrap()));

    todos.refresh();
    turn();
    reply("todos/1", Ok(vec!["Milk", "Bread"]));
    assert_eq!(woken(), 1);
    assert_eq!(rows(todos), Some(vec!["Milk", "Bread"]));
}

#[test]
fn a_refresh_that_fails_keeps_the_rows_and_says_why_until_one_does_not() {
    let _run = run();
    let todos = remote(|| Todos(1));
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    todos.refresh();
    turn();
    reply("todos/1", Err(ApiError::Missing));
    assert_eq!(rows(todos), Some(vec!["Milk"]));
    assert_eq!(todos.refresh_error(), Some(ApiError::Missing));

    todos.refresh();
    turn();
    assert_eq!(todos.refresh_error(), Some(ApiError::Missing));
    reply("todos/1", Ok(vec!["Bread"]));
    assert_eq!(todos.refresh_error(), None);
    assert_eq!(rows(todos), Some(vec!["Bread"]));
}

#[test]
fn two_components_reading_one_key_share_the_request_and_what_it_brings() {
    let _run = run();
    let one = mount(|| remote(|| Todos(1)));
    let other = mount(|| remote(|| Todos(1)));
    turn();
    assert_eq!(asked(), ["todos/1"]);

    one.unmount();
    turn();
    assert!(aborted().is_empty(), "the other still waits for it");
    reply("todos/1", Ok(vec!["Milk"]));
    assert_eq!(rows(other.0), Some(vec!["Milk"]));
}

#[test]
fn a_component_that_comes_back_shows_what_is_held_and_asks_if_it_aged() {
    let _run = run();
    let first = mount(|| remote(|| Todos(1)));
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    first.unmount();
    asked();

    pass(FRESH - Duration::from_secs(1));
    let again = mount(|| remote(|| Todos(1)));
    turn();
    assert_eq!(rows(again.0), Some(vec!["Milk"]));
    assert!(asked().is_empty(), "it is still fresh");
    again.unmount();

    pass(Duration::from_secs(1));
    let later = mount(|| remote(|| Todos(1)));
    assert_eq!(rows(later.0), Some(vec!["Milk"]), "shown while it asks");
    assert_eq!(later.0.activity(), Activity::Fetching);
    turn();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn the_page_before_is_shown_while_the_next_one_loads() {
    let _run = run();
    let page = signal(1);
    let todos = remote(move || Todos(page.get())).keep_previous();
    assert!(todos.get().is_loading(), "there is none before the first");
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    assert!(!todos.is_previous());

    page.set(2);
    assert_eq!(rows(todos), Some(vec!["Milk"]));
    assert!(todos.peek().is_ready());
    assert!(todos.is_previous());
    assert_eq!(todos.activity(), Activity::Fetching);
    page.set(3);
    assert_eq!(rows(todos), Some(vec!["Milk"]), "two pages on as well");

    turn();
    reply("todos/3", Ok(vec!["Bread"]));
    assert_eq!(rows(todos), Some(vec!["Bread"]));
    assert!(!todos.is_previous());
}

#[test]
fn a_page_that_cannot_be_had_shows_why_and_not_the_one_before() {
    let _run = run();
    let page = signal(1);
    let todos = remote(move || Todos(page.get())).keep_previous();
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    page.set(2);
    turn();
    reply("todos/2", Err(ApiError::Missing));
    assert_eq!(todos.get().as_failed(), Some(&ApiError::Missing));
    assert!(!todos.is_previous());
}

#[test]
fn nothing_is_shown_from_before_the_cache_was_cleared_or_there_was_nothing_to_ask() {
    let _run = run();
    let page = signal(Some(1));
    let todos = remote_when(move || page.get().map(Todos)).keep_previous();
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    page.set(Some(2));
    assert_eq!(rows(todos), Some(vec!["Milk"]));
    crate::remote_cache().clear();
    assert!(todos.get().is_loading(), "somebody else may be signed in");

    turn();
    reply("todos/2", Ok(vec!["Bread"]));
    page.set(None);
    assert!(matches!(todos.get(), RemoteState::Idle));
    page.set(Some(3));
    assert!(todos.get().is_loading());
}
