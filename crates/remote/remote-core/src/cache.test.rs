use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use reactive_core::spawn_future;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::test_server::{
    ApiError, Catalog, FRESH, KEPT, Rows, Todos, aborted, asked, mount, pass, reply, run, turn,
};
use crate::{Remote, remote};

fn landed(page: u32, rows: Rows) -> Remote<Todos> {
    let todos = remote(move || Todos(page));
    turn();
    reply(&format!("todos/{page}"), Ok(rows));
    asked();
    todos
}

fn held(page: u32) -> Option<Rows> {
    remote_cache()
        .peek(&Todos(page))
        .map(|rows| rows.as_ref().clone())
}

type Loaded = Rc<RefCell<Vec<Result<Rows, ApiError>>>>;

/// Loads the page in a task of its own, and where what it answers goes.
fn load(page: u32) -> (reactive_core::Task, Loaded) {
    let loaded = Loaded::default();
    let sink = Rc::clone(&loaded);
    let loading = remote_cache().load(Todos(page));
    let task = spawn_future(loading, move |outcome| {
        let rows = outcome.map(|rows| rows.as_ref().clone());
        sink.borrow_mut().push(rows);
    });
    (task, loaded)
}

#[test]
fn an_invalidated_key_is_asked_for_at_once_where_it_is_read() {
    let _run = run();
    let first = landed(1, vec!["Milk"]);
    let _second = landed(2, vec!["Bread"]);
    remote_cache().invalidate(&Todos(1));
    turn();
    assert_eq!(asked(), ["todos/1"]);
    assert!(first.get().is_ready(), "what is held is shown meanwhile");
    reply("todos/1", Ok(vec!["Tea"]));
    assert_eq!(held(1), Some(vec!["Tea"]));
}

#[test]
fn one_nobody_reads_is_asked_for_when_next_it_is_though_it_is_fresh() {
    let _run = run();
    let page = mount(|| landed(1, vec!["Milk"]));
    page.unmount();
    remote_cache().invalidate(&Todos(1));
    turn();
    assert!(asked().is_empty());
    let _again = remote(|| Todos(1));
    turn();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn an_answer_asked_for_before_the_change_is_not_taken_for_what_is_there_now() {
    let _run = run();
    let _todos = remote(|| Todos(1));
    turn();
    remote_cache().invalidate(&Todos(1));
    assert_eq!(aborted(), ["todos/1"]);
    turn();
    assert_eq!(asked(), ["todos/1", "todos/1"]);
}

#[test]
fn a_type_is_invalidated_whole_or_by_what_its_keys_say() {
    let _run = run();
    let _pages: Vec<_> = (1..=3).map(|page| landed(page, vec!["Milk"])).collect();
    remote_cache().invalidate_where(|todos: &Todos| todos.0 > 2);
    turn();
    assert_eq!(asked(), ["todos/3"]);
    reply("todos/3", Ok(vec!["Milk"]));
    remote_cache().invalidate_all::<Catalog>();
    turn();
    assert!(asked().is_empty(), "another type is left alone");
    remote_cache().invalidate_all::<Todos>();
    turn();
    let mut all = asked();
    all.sort();
    assert_eq!(all, ["todos/1", "todos/2", "todos/3"]);
}

#[test]
fn what_is_set_is_shown_and_fresh_and_an_older_answer_never_replaces_it() {
    let _run = run();
    let todos = remote(|| Todos(1));
    turn();
    remote_cache().set(Todos(1), vec!["Tea"]);
    assert_eq!(aborted(), ["todos/1"]);
    assert_eq!(todos.data().as_deref(), Some(&vec!["Tea"]));
    pass(FRESH - Duration::from_secs(1));
    asked();
    let _other = remote(|| Todos(1));
    turn();
    assert!(asked().is_empty());
}

#[test]
fn what_is_set_for_nobody_is_kept_as_long_as_anything_else() {
    let _run = run();
    remote_cache().set(Todos(1), vec!["Tea"]);
    pass(KEPT - Duration::from_secs(1));
    remote_cache().set(Todos(1), vec!["Coffee"]);
    pass(KEPT - Duration::from_secs(1));
    assert_eq!(held(1), Some(vec!["Coffee"]));
    pass(Duration::from_secs(1));
    assert_eq!(held(1), None);
}

#[test]
fn a_prefetch_is_carried_through_though_nobody_reads_it() {
    let _run = run();
    remote_cache().prefetch(Todos(1));
    turn();
    assert_eq!(asked(), ["todos/1"]);
    assert!(aborted().is_empty());

    let page = mount(|| remote(|| Todos(1)));
    turn();
    assert!(asked().is_empty(), "who reads it joins the request");
    page.unmount();
    assert!(aborted().is_empty());
    reply("todos/1", Ok(vec!["Milk"]));
    assert_eq!(held(1), Some(vec!["Milk"]));

    remote_cache().prefetch(Todos(1));
    turn();
    assert!(asked().is_empty(), "what is fresh is not asked for");
    pass(KEPT);
    assert_eq!(held(1), None, "it held on to nothing");
}

#[test]
fn a_prefetch_cut_short_by_data_that_is_set_holds_on_to_nothing() {
    let _run = run();
    remote_cache().prefetch(Todos(1));
    turn();
    remote_cache().set(Todos(1), vec!["Tea"]);
    assert_eq!(aborted(), ["todos/1"]);
    pass(KEPT);
    assert_eq!(held(1), None);
}

#[test]
fn a_load_answers_what_is_fresh_or_what_the_request_brings() {
    let _run = run();
    let (_, first) = load(1);
    turn();
    assert_eq!(asked(), ["todos/1"]);
    reply("todos/1", Ok(vec!["Milk"]));
    turn();
    assert_eq!(*first.borrow(), [Ok(vec!["Milk"])]);

    let (_, again) = load(1);
    turn();
    assert_eq!(*again.borrow(), [Ok(vec!["Milk"])]);
    assert!(asked().is_empty());

    pass(FRESH);
    let (_, aged) = load(1);
    turn();
    assert!(aged.borrow().is_empty(), "it waits for what is there now");
    reply("todos/1", Ok(vec!["Tea"]));
    turn();
    assert_eq!(*aged.borrow(), [Ok(vec!["Tea"])]);
}

#[test]
fn a_load_answers_why_it_failed_once_it_is_not_tried_again() {
    let _run = run();
    let (_, loaded) = load(1);
    turn();
    reply("todos/1", Err(ApiError::Busy));
    turn();
    assert!(loaded.borrow().is_empty(), "it is to be tried again");
    pass(Duration::from_secs(1));
    turn();
    reply("todos/1", Err(ApiError::Missing));
    turn();
    assert_eq!(*loaded.borrow(), [Err(ApiError::Missing)]);
}

#[test]
fn a_load_given_up_on_aborts_its_request() {
    let _run = run();
    let (task, loaded) = load(1);
    turn();
    task.cancel();
    assert_eq!(aborted(), ["todos/1"]);
    turn();
    assert!(loaded.borrow().is_empty());
}

#[test]
fn clearing_lets_go_of_everything_and_asks_again_for_what_is_read() {
    let _run = run();
    let shown = landed(1, vec!["Milk"]);
    let gone = mount(|| landed(2, vec!["Bread"]));
    gone.unmount();
    remote_cache().clear();
    assert_eq!(held(1), None);
    assert_eq!(held(2), None);
    assert!(shown.get().is_loading());
    turn();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn an_answer_put_in_place_of_the_network_goes_through_the_same_retries() {
    let _run = run();
    let times = Rc::new(Cell::new(0));
    let tried = Rc::clone(&times);
    let todos = remote(|| Todos(7));
    remote_cache().answer_with(move |todos: Todos| {
        tried.set(tried.get() + 1);
        let tried = tried.get();
        async move {
            match tried {
                1 => Err(ApiError::Busy),
                _ if todos.0 == 7 => Ok(vec!["Made up"]),
                _ => Err(ApiError::Missing),
            }
        }
    });
    turn();
    assert!(todos.get().is_loading());
    pass(Duration::from_secs(1));
    turn();
    assert_eq!(todos.data().as_deref(), Some(&vec!["Made up"]));
    assert_eq!(times.get(), 2);
    assert!(asked().is_empty(), "the network was not asked");
    remote_cache().answer_with(Todos::fetch);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_cache_with_no_runtime_left_is_made_again() {
    let first = landed(1, vec!["Milk"]);
    assert!(first.get().is_ready());
    reactive_core::reset_runtime();
    assert!(!SHARED.get().unwrap().is_open());
    remote_cache().clear();
}
