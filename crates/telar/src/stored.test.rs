use std::panic::catch_unwind;
use std::sync::{Arc, Mutex};

use reactive_core::{advance_clock, fire_timers, tell_leaving};
use services_core::{MemoryStore, PreferenceStore, store_preference, stored_preference};
use test_process::OwnProcess;

use super::*;
use crate::{hot_restore_json, hot_snapshot_json};

const KEY: &str = "reader.font_size";
const FONT_SIZE: Stored<f32> = Stored::new(KEY, 1);

/// What a run of the application does that finds `kept` in its store, on a thread of its own as a run has its own signals. Answers what it leaves there.
fn run(kept: Option<&str>, act: impl FnOnce() + Send) -> Option<String> {
    std::thread::scope(|scope| {
        let running = scope.spawn(|| {
            store_preference(KEY, kept);
            act();
            tell_leaving();
            stored_preference(KEY)
        });
        running.join().expect("the run ends")
    })
}

fn rest(time: Duration) {
    advance_clock(time);
    fire_timers();
}

#[test]
fn the_next_run_starts_from_what_this_one_left() {
    let left = run(None, || FONT_SIZE.signal(16.0).set(18.5));
    assert_eq!(left.as_deref(), Some(r#"{"version":1,"value":18.5}"#));
    run(left.as_deref(), || {
        assert_eq!(FONT_SIZE.signal(16.0).peek(), 18.5);
    });
}

#[test]
fn it_is_one_signal_wherever_it_is_asked_for() {
    let here = FONT_SIZE.signal(16.0);
    here.set(20.0);
    assert_eq!(FONT_SIZE.signal(12.0).peek(), 20.0);
}

#[test]
fn it_outlives_the_component_that_asked_for_it_first() {
    let owner = reactive_core::owner_scope();
    let id = owner.id();
    let size = FONT_SIZE.signal(16.0);
    drop(owner);
    reactive_core::dispose_owner(id);
    size.set(20.0);
    rest(WRITE_DELAY);
    assert_eq!(
        stored_preference(KEY).as_deref(),
        Some(r#"{"version":1,"value":20.0}"#)
    );
}

#[cfg(feature = "previews")]
#[test]
fn another_run_on_the_thread_finds_what_the_last_one_left_and_one_apart_finds_nothing() {
    let last = FONT_SIZE.signal(16.0);
    last.set(20.0);
    start_run();
    let next = FONT_SIZE.signal(16.0);
    assert_eq!(next.peek(), 20.0);
    last.set(30.0);
    assert_eq!(next.peek(), 20.0, "each has its own");

    start_afresh();
    assert_eq!(FONT_SIZE.signal(16.0).peek(), 16.0);
}

#[test]
fn a_default_is_not_written() {
    let left = run(None, || {
        FONT_SIZE.signal(16.0);
        rest(WRITE_DELAY);
    });
    assert_eq!(left, None);
}

/// A store in memory that tells how many times it was written.
#[derive(Default)]
struct Counting {
    held: MemoryStore,
    writes: Mutex<u32>,
}

impl PreferenceStore for Counting {
    fn get(&self, key: &str) -> Option<String> {
        self.held.get(key)
    }

    fn set(&self, key: &str, value: Option<&str>) {
        *self.writes.lock().unwrap() += 1;
        self.held.set(key, value);
    }
}

#[test]
fn a_burst_of_changes_is_written_once() {
    OwnProcess::new(module_path!(), "a_burst_of_changes_is_written_once").run(|| {
        let store = Arc::new(Counting::default());
        services_core::set_preference_store(store.clone());
        let writes = || *store.writes.lock().unwrap();

        let size = FONT_SIZE.signal(16.0);
        for step in 1..=20 {
            size.set(16.0 + step as f32);
            rest(WRITE_DELAY / 4);
        }
        assert_eq!(writes(), 0, "every step starts the wait again");
        rest(WRITE_DELAY);
        assert_eq!(writes(), 1);
        assert_eq!(
            store.get(KEY).as_deref(),
            Some(r#"{"version":1,"value":36.0}"#)
        );
        tell_leaving();
        assert_eq!(writes(), 1, "nothing is left to write");
    });
}

#[test]
fn what_has_not_rested_is_written_as_the_application_leaves() {
    FONT_SIZE.signal(16.0).set(18.0);
    assert_eq!(stored_preference(KEY), None);
    tell_leaving();
    assert_eq!(
        stored_preference(KEY).as_deref(),
        Some(r#"{"version":1,"value":18.0}"#)
    );
}

#[test]
fn an_earlier_version_is_migrated_and_kept_as_this_one() {
    const IN_PIXELS: Stored<f32> = Stored::new(KEY, 2).migrate(|version, text| match version {
        Some(1) => text.parse::<f32>().ok().map(|points| points * 2.0),
        _ => None,
    });
    let left = run(Some(r#"{"version":1,"value":12.0}"#), || {
        assert_eq!(IN_PIXELS.signal(16.0).peek(), 24.0);
    });
    assert_eq!(left.as_deref(), Some(r#"{"version":2,"value":24.0}"#));
}

#[test]
fn what_something_else_wrote_is_migrated_as_the_text_it_is() {
    const PLAIN: Stored<f32> = Stored::new(KEY, 1).migrate(|version, text| match version {
        None => text.parse().ok(),
        Some(_) => None,
    });
    let left = run(Some("18"), || assert_eq!(PLAIN.signal(16.0).peek(), 18.0));
    assert_eq!(left.as_deref(), Some(r#"{"version":1,"value":18.0}"#));
}

#[test]
fn what_cannot_be_read_gives_way_to_the_default_and_stays_until_a_change() {
    for unreadable in [
        "18",
        r#"{"version":3,"value":18.0}"#,
        r#"{"version":1,"value":"large"}"#,
    ] {
        let left = run(Some(unreadable), || {
            assert_eq!(FONT_SIZE.signal(16.0).peek(), 16.0, "{unreadable}");
            rest(WRITE_DELAY);
        });
        assert_eq!(left.as_deref(), Some(unreadable));
    }
}

#[test]
fn one_key_is_of_one_type_and_one_version() {
    FONT_SIZE.signal(16.0);
    const AS_TEXT: Stored<String> = Stored::new(KEY, 1);
    const LATER: Stored<f32> = Stored::new(KEY, 2);
    assert!(catch_unwind(|| AS_TEXT.signal(String::new())).is_err());
    assert!(catch_unwind(|| LATER.signal(16.0)).is_err());
}

#[test]
fn a_hot_reload_carries_it_with_what_was_not_written_yet() {
    let snapshot = std::thread::spawn(|| {
        FONT_SIZE.signal(16.0).set(18.0);
        hot_snapshot_json()
    })
    .join()
    .expect("the outgoing library's thread ends");

    hot_restore_json(&snapshot);
    assert_eq!(FONT_SIZE.signal(16.0).peek(), 18.0);
    rest(WRITE_DELAY);
    assert_eq!(
        stored_preference(KEY).as_deref(),
        Some(r#"{"version":1,"value":18.0}"#)
    );
}

#[test]
fn a_hot_reload_reaches_one_the_setup_asked_for_first() {
    let size = FONT_SIZE.signal(16.0);
    let carried = [(format!("{CARRIED_UNDER}{KEY}"), "18.0".to_owned())];
    hot_state::restore(carried);
    assert_eq!(size.peek(), 18.0);
}

#[test]
fn a_page_is_taken_over_at_the_default_and_what_is_kept_follows() {
    let kept = r#"{"version":1,"value":18.0}"#;
    let left = run(Some(kept), || {
        hold_back();
        let size = FONT_SIZE.signal(16.0);
        assert_eq!(size.peek(), 16.0);
        rest(WRITE_DELAY);
        assert_eq!(stored_preference(KEY).as_deref(), Some(kept));
        take_kept();
        assert_eq!(size.peek(), 18.0);
    });
    assert_eq!(left.as_deref(), Some(kept));
}

#[test]
fn one_asked_for_before_the_store_is_there_takes_what_it_holds() {
    let size = FONT_SIZE.signal(16.0);
    store_preference(KEY, Some(r#"{"version":1,"value":18.0}"#));
    take_kept();
    assert_eq!(size.peek(), 18.0);
}
