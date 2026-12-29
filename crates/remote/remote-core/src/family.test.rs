//! When a resource is asked for again, and when it no longer is.

use std::num::NonZeroU64;
use std::time::Duration;

use lifecycle_core::{AppAttention, Connection, set_app_attention, set_connection};
use reactive_core::{
    cancel_timers_for, dispose_owner, dispose_surface, effect, in_surface_world, live_signal_count,
    on_cleanup, owner_scope, set_surface_enter_hook, signal, with_current_surface,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::test_server::{
    ApiError, Catalog, FRESH, KEPT, Notes, Once, POLLED, Prices, Todos, aborted, asked, mount,
    pass, reply, run, turn,
};
use crate::{Fetch, Remote, remote, remote_cache};

const SECOND: Duration = Duration::from_secs(1);

fn landed(page: u32) -> Remote<Todos> {
    let todos = remote(move || Todos(page));
    turn();
    reply(&format!("todos/{page}"), Ok(vec!["Milk"]));
    asked();
    todos
}

fn leave_and_come_back() {
    set_app_attention(AppAttention::Visible);
    set_app_attention(AppAttention::Focused);
    turn();
}

#[test]
fn coming_back_to_the_application_asks_again_for_what_aged() {
    let _run = run();
    let _todos = landed(1);
    leave_and_come_back();
    assert!(asked().is_empty(), "it is fresh");
    pass(FRESH);
    assert!(asked().is_empty(), "time alone asks for nothing");
    leave_and_come_back();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn a_network_that_returns_asks_again_for_what_aged() {
    let _run = run();
    let _todos = landed(1);
    set_connection(Connection::Offline);
    set_connection(Connection::Online);
    turn();
    assert!(asked().is_empty(), "it is fresh");
    set_connection(Connection::Offline);
    pass(FRESH);
    set_connection(Connection::Online);
    turn();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn what_nobody_reads_is_asked_for_by_none_of_them() {
    let _run = run();
    let page = mount(|| landed(1));
    page.unmount();
    pass(FRESH);
    leave_and_come_back();
    set_connection(Connection::Offline);
    set_connection(Connection::Online);
    remote_cache().invalidate(&Todos(1));
    turn();
    assert!(asked().is_empty());
}

#[test]
fn what_does_not_age_is_asked_for_only_once_it_is_invalidated() {
    let _run = run();
    let _catalog = remote(|| Catalog(1));
    turn();
    reply("catalog/1", Ok(vec!["Lamp"]));
    asked();
    pass(Duration::from_secs(24 * 60 * 60));
    leave_and_come_back();
    assert!(asked().is_empty());
    remote_cache().invalidate(&Catalog(1));
    turn();
    assert_eq!(asked(), ["catalog/1"]);
}

#[test]
fn a_polled_one_is_asked_for_by_the_clock_while_it_can_be_seen() {
    let _run = run();
    let _prices = remote(|| Prices(1));
    turn();
    asked();
    pass(POLLED);
    assert!(asked().is_empty(), "the first request is still open");
    reply("prices/1", Ok(vec!["9"]));

    pass(POLLED - SECOND);
    assert!(asked().is_empty());
    pass(SECOND);
    assert_eq!(asked(), ["prices/1"], "fresh or not");
    reply("prices/1", Ok(vec!["10"]));

    set_app_attention(AppAttention::Hidden);
    pass(POLLED * 3);
    assert!(asked().is_empty(), "nobody can see it");
    set_app_attention(AppAttention::Visible);
    turn();
    turn();
    assert_eq!(asked(), ["prices/1"], "it was due meanwhile");
}

#[test]
fn a_polled_one_nobody_reads_rests() {
    let _run = run();
    let page = mount(|| remote(|| Prices(1)));
    turn();
    reply("prices/1", Ok(vec!["9"]));
    page.unmount();
    asked();
    pass(POLLED);
    assert!(asked().is_empty());
}

#[test]
fn a_busy_server_is_asked_again_after_twice_as_long_each_time_and_then_no_more() {
    let _run = run();
    let todos = remote(|| Todos(1));
    turn();
    asked();
    for (failures, wait) in [(1, 1), (2, 2), (3, 4)] {
        reply("todos/1", Err(ApiError::Busy));
        assert!(todos.get().is_loading(), "it may still arrive");
        assert_eq!(todos.activity(), Activity::Retrying { failures });
        pass(Duration::from_secs(wait) - SECOND / 2);
        assert!(asked().is_empty(), "before {wait} s");
        pass(SECOND / 2);
        turn();
        assert_eq!(asked(), ["todos/1"], "after {wait} s");
        assert_eq!(todos.activity(), Activity::Retrying { failures });
    }
    reply("todos/1", Err(ApiError::Busy));
    assert_eq!(todos.get().as_failed(), Some(&ApiError::Busy));
    assert_eq!(todos.activity(), Activity::Idle);
    pass(FRESH);
    assert!(asked().is_empty());

    leave_and_come_back();
    assert_eq!(asked(), ["todos/1"], "a return asks for what ran out");
    assert_eq!(todos.activity(), Activity::Fetching, "counting from none");
}

#[test]
fn a_server_that_says_when_is_asked_then() {
    let _run = run();
    let _todos = remote(|| Todos(1));
    turn();
    asked();
    reply("todos/1", Err(ApiError::BusyFor(SECOND * 90)));
    pass(SECOND * 89);
    assert!(asked().is_empty());
    pass(SECOND);
    turn();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn a_policy_says_how_many_times_it_is_tried_again() {
    let _run = run();
    let once = remote(|| Once(1));
    turn();
    reply("once/1", Err(ApiError::Busy));
    assert!(once.get().is_failed());
}

#[test]
fn a_refresh_does_not_wait_for_the_next_try() {
    let _run = run();
    let todos = remote(|| Todos(1));
    turn();
    asked();
    reply("todos/1", Err(ApiError::BusyFor(SECOND * 90)));
    todos.refresh();
    turn();
    assert_eq!(asked(), ["todos/1"]);
    pass(SECOND * 90);
    turn();
    assert!(asked().is_empty(), "the wait went with it");
}

#[test]
fn nothing_is_asked_with_no_network_and_all_of_it_once_there_is() {
    let _run = run();
    set_connection(Connection::Offline);
    let todos = remote(|| Todos(1));
    let notes = remote(|| Notes(1));
    turn();
    assert_eq!(asked(), ["notes/1"], "what answers offline is asked for");
    assert!(todos.get().is_loading());
    assert_eq!(todos.activity(), Activity::Waiting);
    assert_eq!(notes.activity(), Activity::Fetching);

    set_connection(Connection::Online);
    turn();
    assert_eq!(asked(), ["todos/1"]);
    assert_eq!(todos.activity(), Activity::Fetching);
}

#[test]
fn a_wait_before_the_next_try_stands_still_with_no_network() {
    let _run = run();
    let todos = remote(|| Todos(1));
    turn();
    asked();
    reply("todos/1", Err(ApiError::BusyFor(SECOND * 10)));
    pass(SECOND * 4);
    set_connection(Connection::Offline);
    assert_eq!(todos.activity(), Activity::Waiting);
    pass(SECOND * 100);
    set_connection(Connection::Online);
    turn();
    assert_eq!(todos.activity(), Activity::Retrying { failures: 1 });
    pass(SECOND * 5);
    assert!(asked().is_empty());
    pass(SECOND);
    turn();
    assert_eq!(asked(), ["todos/1"], "what was left of it has passed");
}

#[test]
fn a_view_built_again_in_one_turn_keeps_the_request() {
    let _run = run();
    let built = signal(0);
    let before = std::cell::Cell::new(None);
    effect(move || {
        built.get();
        let after = mount(|| remote(|| Todos(1)));
        if let Some(gone) = before.replace(Some(after)) {
            gone.unmount();
        }
    });
    turn();
    built.set(1);
    turn();
    assert_eq!(asked(), ["todos/1"]);
    assert!(aborted().is_empty());
}

#[test]
fn a_request_nobody_waits_for_is_aborted_and_what_was_held_stays() {
    let _run = run();
    let page = mount(|| landed(1));
    page.0.refresh();
    turn();
    page.unmount();
    assert_eq!(aborted(), ["todos/1"]);
    let again = remote(|| Todos(1));
    assert_eq!(again.data().as_deref(), Some(&vec!["Milk"]));
    assert_eq!(again.activity(), Activity::Idle, "it is still fresh");
}

#[test]
fn an_entry_nobody_reads_is_forgotten_with_everything_it_made() {
    let _run = run();
    let warm = mount(|| landed(9));
    warm.unmount();
    let before = live_signal_count();

    let page = mount(|| landed(1));
    page.unmount();
    pass(KEPT - SECOND);
    assert!(remote_cache().peek(&Todos(1)).is_some());
    pass(SECOND);
    assert!(remote_cache().peek(&Todos(1)).is_none());
    assert!(remote_cache().peek(&Todos(9)).is_none());

    let failed = mount(|| remote(|| Todos(2)));
    turn();
    reply("todos/2", Err(ApiError::Missing));
    failed.unmount();
    assert!(live_signal_count() < before, "the warm one went as well");

    let base = live_signal_count();
    let page = mount(|| landed(1));
    page.unmount();
    pass(KEPT);
    assert_eq!(live_signal_count(), base);
}

#[test]
fn one_read_again_before_it_is_forgotten_stays() {
    let _run = run();
    let page = mount(|| landed(1));
    page.unmount();
    pass(KEPT - SECOND);
    let _again = mount(|| remote(|| Todos(1)));
    pass(SECOND * 2);
    assert!(remote_cache().peek(&Todos(1)).is_some());
}

#[test]
fn a_machine_that_slept_finds_what_it_held_aged() {
    let _run = run();
    let _todos = landed(1);
    reactive_core::advance_clock_to(
        reactive_core::thread_clock_now(),
        reactive_core::wall_now() + FRESH,
    );
    leave_and_come_back();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn two_windows_share_one_request_which_neither_closing_ends() {
    let _run = run();
    set_surface_enter_hook(|surface, run| with_current_surface(surface, run));
    let one = SurfaceHandle::from_raw(NonZeroU64::new(1 << 40).unwrap());
    let other = SurfaceHandle::from_raw(NonZeroU64::new(1 << 41).unwrap());
    let open = |surface| enter_surface(Some(surface), || in_surface_world(|| remote(|| Todos(1))));
    let close = |surface| {
        enter_surface(Some(surface), || {
            dispose_surface(surface);
            cancel_timers_for(surface);
        });
    };

    open(one);
    let shown = open(other);
    turn();
    assert_eq!(asked(), ["todos/1"]);
    reply("todos/1", Err(ApiError::Busy));
    close(one);
    pass(SECOND);
    turn();
    assert_eq!(asked(), ["todos/1"], "the next try outlives the window");
    assert!(aborted().is_empty());
    reply("todos/1", Ok(vec!["Milk"]));
    assert_eq!(shown.data().as_deref(), Some(&vec!["Milk"]));

    shown.refresh();
    turn();
    close(other);
    assert_eq!(aborted(), ["todos/1"], "and the last one takes it along");
    pass(KEPT);
    assert!(remote_cache().peek(&Todos(1)).is_none());
}

#[test]
fn what_a_request_holds_may_use_the_cache_as_it_is_dropped() {
    struct Leaves;
    impl Drop for Leaves {
        fn drop(&mut self) {
            remote_cache().set(Todos(2), vec!["Left"]);
            remote_cache().invalidate(&Todos(1));
        }
    }
    let _run = run();
    remote_cache().answer_with(|todos: Todos| async move {
        let _leaves = Leaves;
        crate::test_server::ask(format!("held/{}", todos.0)).await
    });
    let page = mount(|| remote(|| Todos(1)));
    turn();
    page.unmount();
    assert_eq!(aborted(), ["held/1"]);
    let left = remote_cache().peek(&Todos(2));
    assert_eq!(left.as_deref(), Some(&vec!["Left"]));
    remote_cache().answer_with(Todos::fetch);
}

#[test]
fn a_component_that_goes_during_a_flush_gives_up_once_it_is_over() {
    let _run = run();
    let shown = signal(true);
    let page = mount(|| remote(|| Todos(1)));
    let page = std::cell::Cell::new(Some(page));
    effect(move || {
        if !shown.get()
            && let Some(page) = page.take()
        {
            page.unmount();
            assert!(aborted().is_empty(), "something may read it yet");
        }
    });
    turn();
    shown.set(false);
    assert_eq!(aborted(), ["todos/1"]);
}

#[test]
fn a_cleanup_may_tell_the_cache_what_changed() {
    let _run = run();
    let todos = landed(1);
    let scope = owner_scope();
    let owner = scope.id();
    on_cleanup(|| remote_cache().invalidate(&Todos(1)));
    drop(scope);
    dispose_owner(owner);
    turn();
    assert_eq!(asked(), ["todos/1"]);
    assert_eq!(todos.activity(), Activity::Fetching);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_request_that_panics_is_raised_and_asked_for_again_when_next_it_is_due() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let _run = run();
    remote_cache().answer_with(|_: Todos| async move { panic!("the parser broke") });
    let todos = remote(|| Todos(1));
    assert!(catch_unwind(AssertUnwindSafe(turn)).is_err());
    assert_eq!(todos.activity(), Activity::Idle, "nothing waits for it");

    remote_cache().answer_with(Todos::fetch);
    leave_and_come_back();
    assert_eq!(asked(), ["todos/1"]);
    reply("todos/1", Ok(vec!["Milk"]));
    assert!(todos.get().is_ready());
}
