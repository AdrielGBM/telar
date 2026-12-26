use super::*;
use crate::{dispose_owner, live_cell_count, memo, owner_scope, reset_runtime, signal};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn a_constant_reads_as_itself() {
    reset_runtime();
    let tint: Reactive<u32> = 7u32.into_reactive();
    assert_eq!(tint.get(), 7);
}

#[test]
fn a_signal_is_re_read_rather_than_frozen() {
    reset_runtime();
    let count = signal(1i32);
    let reading: Reactive<i32> = count.into_reactive();
    assert_eq!(reading.get(), 1);
    count.set(9);
    assert_eq!(reading.get(), 9, "the prop froze at construction");
}

/// The case a component declaring `RwSignal<T>` cannot serve, which is why this type exists.
#[test]
fn a_derivation_over_two_signals_is_a_reading_too() {
    reset_runtime();
    let (width, height) = (signal(3i32), signal(4i32));
    let area = memo(move || width.get() * height.get());
    let reading: Reactive<i32> = area.into_reactive();
    assert_eq!(reading.get(), 12);
    width.set(5);
    assert_eq!(reading.get(), 20);
}

#[test]
fn a_closure_needs_the_named_constructor() {
    reset_runtime();
    let count = signal(2i32);
    let doubled = Reactive::of(move || count.get() * 2);
    assert_eq!(doubled.get(), 4);
    count.set(10);
    assert_eq!(doubled.get(), 20);
}

#[test]
fn a_literal_reads_as_an_owned_string() {
    reset_runtime();
    let label: Reactive<String> = "Save".into_reactive();
    assert_eq!(label.get(), "Save");
}

#[test]
fn one_message_or_none_reads_as_a_list_of_messages() {
    reset_runtime();
    let written: Reactive<Vec<String>> = "Choose a layer".into_reactive();
    assert_eq!(written.get(), ["Choose a layer"]);
    let formatted: Reactive<Vec<String>> = format!("{} layers are locked", 2).into_reactive();
    assert_eq!(formatted.get(), ["2 layers are locked"]);
    let none: Reactive<Vec<String>> = None::<String>.into_reactive();
    assert!(none.get().is_empty());
    let several: Reactive<Vec<String>> = vec![String::from("A"), String::from("B")].into_reactive();
    assert_eq!(several.get(), ["A", "B"]);
}

#[test]
fn words_written_together_read_as_a_list_of_them() {
    reset_runtime();
    let words: Reactive<Vec<String>> = ["theme", "appearance"].into_reactive();
    assert_eq!(words.get(), ["theme", "appearance"]);
}

#[test]
fn written_words_are_there_for_text_that_may_be_absent() {
    reset_runtime();
    let written: Reactive<Option<String>> = "Snaps to the grid".into_reactive();
    assert_eq!(written.get().as_deref(), Some("Snaps to the grid"));
    let formatted: Reactive<Option<String>> = format!("{} layers", 3).into_reactive();
    assert_eq!(formatted.get().as_deref(), Some("3 layers"));
}

#[test]
fn a_value_that_read_nothing_is_followed_as_a_constant() {
    reset_runtime();
    let reading = Reactive::<i32>::follow(|| 2 + 3);
    assert_eq!(reading.constant_value(), Some(5));
}

#[test]
fn a_value_that_read_state_is_followed() {
    reset_runtime();
    let count = signal(1i32);
    let reading = Reactive::<i32>::follow(move || count.get() * 10);
    assert_eq!(reading.get(), 10);
    count.set(2);
    assert_eq!(reading.get(), 20);
}

/// A reading made to be kept reads nothing while it is made, and still follows its signal.
#[test]
fn a_reading_built_to_be_kept_arrives_as_it_was_made() {
    reset_runtime();
    let count = signal(1i32);
    let reading = Reactive::<i32>::follow(move || Reactive::of(move || count.get()));
    count.set(7);
    assert_eq!(reading.get(), 7);
    let handed = Reactive::<i32>::follow(move || count);
    count.set(8);
    assert_eq!(handed.get(), 8, "a signal handed over is followed");
}

/// A reading written where a reading is taken, as `tone:(Reactive::follow(…))` is, is the one it was made: working out what it reads is not reading it.
#[test]
fn a_reading_followed_by_another_is_made_once_and_read_as_itself() {
    reset_runtime();
    let load = signal(0i32);
    let reading = Reactive::<i32>::follow(move || Reactive::<i32>::follow(move || load.get() * 10));
    assert_eq!(reading.get(), 0);
    let before = live_cell_count();
    for read in 1..100 {
        load.set(read);
        assert_eq!(reading.get(), read * 10);
    }
    assert_eq!(live_cell_count(), before);
}

#[test]
fn an_effect_or_a_memo_that_makes_a_reading_does_not_follow_what_it_reads() {
    reset_runtime();
    let count = signal(1i32);
    let runs = std::rc::Rc::new(std::cell::Cell::new(0));
    let ran = std::rc::Rc::clone(&runs);
    crate::effect(move || {
        ran.set(ran.get() + 1);
        let _ = Reactive::<i32>::follow(move || count.get());
    });
    let ran = std::rc::Rc::clone(&runs);
    let made = memo(move || {
        ran.set(ran.get() + 1);
        Reactive::<i32>::follow(move || count.get()).constant_value()
    });
    assert_eq!(made.get(), None);
    count.set(2);
    assert_eq!((made.get(), runs.get()), (None, 2));
}

/// What a component is handed most often costs its owner nothing to hold.
#[test]
fn a_literal_a_default_a_number_a_flag_and_a_signal_keep_nothing() {
    reset_runtime();
    let count = signal(1i32);
    let total = memo(move || count.get() + 1);
    let before = live_cell_count();
    let words: Reactive<String> = "Save".into_reactive();
    let unset = Reactive::<Vec<String>>::default();
    let (on, gap, rows) = (
        Reactive::constant(true),
        Reactive::constant(8.0f32),
        Reactive::constant(3usize),
    );
    let followed: [Reactive<i32>; 2] = [count.into_reactive(), total.into_reactive()];
    assert_eq!(live_cell_count(), before);

    assert_eq!((words.get().as_str(), unset.get().len()), ("Save", 0));
    assert_eq!((on.get(), gap.get(), rows.get()), (true, 8.0, 3));
    assert_eq!(followed.map(|reading| reading.get()), [1, 2]);
}

#[test]
fn only_what_cannot_change_answers_as_a_constant() {
    reset_runtime();
    let count = signal(1i32);
    assert_eq!(Reactive::constant(7i32).constant_value(), Some(7));
    assert_eq!(Reactive::constant([7i32]).constant_value(), Some([7]));
    assert_eq!(Reactive::default_to(|| 7i32).constant_value(), Some(7));
    let words: Reactive<String> = "Save".into_reactive();
    assert_eq!(words.constant_value().as_deref(), Some("Save"));
    assert_eq!(count.into_reactive().constant_value(), None::<i32>);
    assert_eq!(Reactive::of(move || count.get()).constant_value(), None);
}

/// A reading worked out again converts what it is handed on every read, and keeps none of it.
#[test]
fn following_a_value_keeps_the_reading_and_no_value_of_it() {
    reset_runtime();
    let count = signal(1i32);
    let words = Reactive::<Option<String>>::follow(move || format!("{} layers", count.get()));
    let before = live_cell_count();
    for read in 0..10 {
        count.set(read);
        assert_eq!(words.get(), Some(format!("{read} layers")));
    }
    assert_eq!(live_cell_count(), before);
}

fn panic_message<R>(f: impl FnOnce() -> R) -> String {
    let Err(payload) = catch_unwind(AssertUnwindSafe(f)) else {
        panic!("expected a panic");
    };
    payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn reading_after_the_owner_is_gone_names_both_places_and_what_was_kept_goes_on() {
    reset_runtime();
    let count = signal(1i32);
    let scope = owner_scope();
    let line = line!() + 1;
    let doubled = Reactive::of(move || count.get() * 2);
    let title = Reactive::constant(String::from("Export"));
    let (kept_doubled, kept_title) = (doubled.keep(), title.keep());
    let owner = scope.id();
    drop(scope);
    dispose_owner(owner);

    let read_at = line!() + 1;
    let message = panic_message(|| doubled.get());
    assert!(
        message.contains("reading of type i32 read after its owner was disposed"),
        "{message}"
    );
    assert!(
        message.contains(&format!("read at: {}:{read_at}", file!())),
        "{message}"
    );
    if cfg!(debug_assertions) {
        let made_at = format!("made at: {}:{line}", file!());
        assert!(message.contains(&made_at), "{message}");
    }
    assert!(panic_message(|| title.get()).contains("reading of type alloc::string::String"));

    count.set(4);
    assert_eq!((kept_doubled(), kept_title()), (8, String::from("Export")));
}
