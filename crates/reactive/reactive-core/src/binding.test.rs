use super::*;
use crate::{dispose_owner, live_cell_count, memo, on_cleanup, owner_scope, reset_runtime, signal};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[derive(Clone, Default, PartialEq)]
struct Settings {
    grid: bool,
    contrast: Option<bool>,
}

/// A field bound out of a signal reads as the field does now and writes into the signal, so whatever reads the signal runs again.
#[test]
fn a_bound_field_reads_the_field_and_writes_the_source() {
    reset_runtime();
    let settings = signal(Settings::default());
    let grid = settings.bind(|s| s.grid, |s, on| s.grid = on);
    assert!(!grid.get());
    settings.update(|s| s.grid = true);
    assert!(grid.get(), "the read follows the field");
    grid.set(false);
    assert!(!settings.get().grid, "the write lands in the source");
}

/// Something that read a binding runs again when the source moves, from the binding or from anywhere else.
#[test]
fn what_reads_a_binding_runs_again_when_its_source_moves() {
    reset_runtime();
    let settings = signal(Settings::default());
    let grid = settings.bind(|s| s.grid, |s, on| s.grid = on);
    let seen = memo(move || grid.get());
    assert!(!seen.get());
    grid.set(true);
    assert!(seen.get(), "a write through the binding");
    settings.update(|s| s.grid = false);
    assert!(!seen.get(), "a write to the source");
}

/// A binding may map: an `Option<bool>` that is on only as `Some(true)` reads and writes as a plain flag.
#[test]
fn a_binding_may_map_the_part_it_binds() {
    reset_runtime();
    let settings = signal(Settings::default());
    let contrast = settings.bind(
        |s| s.contrast == Some(true),
        |s, on| s.contrast = on.then_some(true),
    );
    contrast.set(true);
    assert_eq!(settings.get().contrast, Some(true));
    contrast.set(false);
    assert_eq!(settings.get().contrast, None);
    assert!(!contrast.get());
}

/// A signal is a binding of the whole of itself.
#[test]
fn a_signal_binds_as_itself() {
    reset_runtime();
    let on = signal(false);
    let bound = Binding::from(on);
    bound.set(true);
    assert!(on.get());
    assert!(bound.peek());
}

#[test]
fn a_list_holds_a_value_while_its_binding_is_on() {
    reset_runtime();
    let layers = signal(vec!["frame"]);
    let (frame, logo) = (layers.holds("frame"), layers.holds("logo"));
    assert!(frame.get());
    assert!(!logo.get());
    logo.set(true);
    logo.set(true);
    assert_eq!(
        layers.get(),
        vec!["frame", "logo"],
        "added once, at the end"
    );
    frame.set(false);
    assert_eq!(layers.get(), vec!["logo"]);
    assert!(!frame.get());
}

#[test]
fn a_value_is_one_of_its_choices_until_another_is_chosen() {
    reset_runtime();
    let theme = signal("system");
    let (system, dark) = (theme.is("system"), theme.is("dark"));
    assert!(system.get());
    assert!(!dark.get());
    dark.set(true);
    assert_eq!(theme.get(), "dark");
    assert!(!system.get(), "choosing one turns the other off");
    dark.set(false);
    assert_eq!(
        theme.get(),
        "dark",
        "turning the chosen one off leaves it chosen"
    );
}

/// A collection lent through a binding is read where it is, so asking whether it holds one key does not copy it.
#[test]
fn a_binding_lends_its_value_and_changes_it_in_place() {
    reset_runtime();
    let layers = signal(vec!["frame"]);
    let bound = Binding::from(layers);
    let count = memo(move || bound.with(Vec::len));
    assert!(bound.with(|layers| layers.contains(&"frame")));
    bound.update(|layers| layers.push("logo"));
    assert_eq!(layers.get(), vec!["frame", "logo"]);
    assert_eq!(
        count.get(),
        2,
        "a change in place reaches what read the binding"
    );
}

/// A part bound out of a signal changes in place too, written back into the value it came from.
#[test]
fn a_bound_part_changes_in_place_and_writes_back() {
    reset_runtime();
    let settings = signal(Settings::default());
    let contrast = settings.bind(|s| s.contrast, |s, contrast| s.contrast = contrast);
    contrast.update(|contrast| *contrast = Some(false));
    assert_eq!(settings.get().contrast, Some(false));
    assert!(contrast.peek_with(|contrast| contrast.is_some()));
}

#[test]
fn a_binding_writes_only_a_value_that_differs() {
    reset_runtime();
    let width = signal(10);
    let bound = Binding::from(width);
    let writes = memo(move || bound.get());
    assert!(!bound.set_if_changed(10));
    assert!(bound.set_if_changed(12));
    assert_eq!(writes.get(), 12);
}

/// What hears the writes through a binding hears none made to its source from elsewhere.
#[test]
fn a_binding_hears_only_what_is_written_through_it() {
    reset_runtime();
    let width = signal(10);
    let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
    let bound = Binding::from(width).on_set({
        let heard = Rc::clone(&heard);
        move |width| heard.borrow_mut().push(width)
    });
    bound.set(12);
    width.set(14);
    bound.update(|width| *width += 1);
    assert_eq!(*heard.borrow(), vec![12, 15]);
}

#[test]
fn what_hears_a_write_may_write_the_source() {
    reset_runtime();
    let width = signal(10);
    let bound = Binding::from(width).on_set(move |written| width.set(written.min(20)));
    bound.set(30);
    assert_eq!(width.get(), 20);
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

/// The part goes with the scope that bound it, and a signal bound whole with the signal: the binding of it keeps nothing.
#[test]
fn a_part_goes_with_the_owner_it_was_bound_under_and_a_whole_signal_does_not() {
    reset_runtime();
    let settings = signal(Settings::default());
    let before = live_cell_count();
    let scope = owner_scope();
    let whole = Binding::from(settings);
    assert_eq!(live_cell_count(), before);
    let line = line!() + 1;
    let grid = settings.bind(|s| s.grid, |s, on| s.grid = on);
    assert_eq!(live_cell_count(), before + 1);
    let owner = scope.id();
    drop(scope);
    dispose_owner(owner);

    assert!(!whole.get().grid);
    let read = panic_message(|| grid.get());
    assert!(
        read.contains("binding of type bool read after its owner was disposed"),
        "{read}"
    );
    let written = panic_message(|| grid.set(true));
    assert!(
        written.contains("binding of type bool written after its owner was disposed"),
        "{written}"
    );
    if cfg!(debug_assertions) {
        let made_at = format!("made at: {}:{line}", file!());
        assert!(read.contains(&made_at), "{read}");
    }
}

#[test]
fn writing_a_part_the_teardown_in_progress_has_freed_does_nothing() {
    struct Closes(Binding<bool>, crate::OwnerCell<u32>);
    impl Drop for Closes {
        fn drop(&mut self) {
            self.0.set(true);
            self.1.update(|_| panic!("it is gone"));
        }
    }
    reset_runtime();
    let settings = signal(Settings::default());
    let page = owner_scope();
    let row = owner_scope();
    let grid = settings.bind(|s| s.grid, |s, on| s.grid = on);
    let beside = crate::OwnerCell::new(0);
    drop(row);
    let closes = Closes(grid, beside);
    crate::OwnerCell::new(closes);
    on_cleanup(|| ());
    let owner = page.id();
    drop(page);
    dispose_owner(owner);
    assert!(!settings.get().grid);
}

#[test]
fn a_value_only_its_owner_writes_is_read_and_written_through_it() {
    reset_runtime();
    let steps = signal(vec![1]);
    let last = Binding::over(
        steps.read_only(),
        move || steps.with(|steps| *steps.last().expect("a step")),
        move |step| steps.update(|steps| steps.push(step)),
    );
    let read = signal_reads(last);
    last.set(4);
    last.update(|step| *step += 1);
    assert_eq!(steps.get(), [1, 4, 5], "each write is handed over once");
    assert_eq!(*read.borrow(), [1, 4, 5]);
    assert_eq!(last.peek(), 5);
}

#[test]
fn a_gesture_on_a_value_its_owner_writes_claims_the_signal_it_is_worked_out_of() {
    reset_runtime();
    let settings = signal(Settings::default());
    let grid = Binding::over(
        settings.read_only(),
        move || settings.with(|settings| settings.grid),
        move |on| settings.update(|settings| settings.grid = on),
    );
    let drag = crate::Transaction::new(grid);
    drag.begin().expect("nothing else is open");
    assert!(crate::Transaction::new(settings).begin().is_err());
    drag.preview(|on| *on = true).expect("it is open");
    drag.revert().expect("it is open");
    assert!(!settings.get().grid);
}

fn signal_reads(bound: Binding<i32>) -> std::rc::Rc<std::cell::RefCell<Vec<i32>>> {
    let read = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = read.clone();
    crate::effect(move || sink.borrow_mut().push(bound.get()));
    read
}
