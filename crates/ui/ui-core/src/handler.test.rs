use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use reactive_core::{
    OwnerCell, RwSignal, dispose_owner, live_cell_count, owner_scope, provide_context, signal,
    with_context,
};

use super::*;

fn counting() -> (Rc<Cell<u32>>, impl Fn() + Clone + 'static) {
    let count = Rc::new(Cell::new(0));
    let bump = {
        let count = Rc::clone(&count);
        move || count.set(count.get() + 1)
    };
    (count, bump)
}

#[test]
fn a_copy_runs_the_same_callback() {
    let (count, bump) = counting();
    let handler = Handler::from(bump);
    let copy = handler;

    handler.run();
    copy.run();

    assert_eq!(count.get(), 2);
}

#[test]
fn a_handler_is_called_with_its_argument() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let handler: Handler<fn(bool)> = {
        let seen = Rc::clone(&seen);
        Handler::from(move |on| seen.borrow_mut().push(on))
    };

    handler.run(true);
    handler.run(false);

    assert_eq!(*seen.borrow(), [true, false]);
}

#[test]
fn a_handler_is_called_with_each_of_its_arguments() {
    let seen = Rc::new(Cell::new((0.0, 0.0)));
    let handler: Handler<fn(f32, f32)> = {
        let seen = Rc::clone(&seen);
        Handler::from(move |x, y| seen.set((x, y)))
    };

    handler.run(3.0, 4.0);

    assert_eq!(seen.get(), (3.0, 4.0));
}

#[test]
fn a_closure_a_handler_and_a_given_option_each_hand_over_their_callback() {
    let (count, bump) = counting();

    let pressed: [Option<Handler>; 3] = [
        bump.clone().into_handler(),
        Handler::from(bump.clone()).into_handler(),
        Some(Handler::from(bump)).into_handler(),
    ];
    for handler in pressed.iter().flatten() {
        handler.run();
    }

    assert_eq!(count.get(), 3);
}

#[test]
fn an_option_left_unset_hands_over_nothing() {
    assert!(None::<Handler<fn(bool)>>.into_handler().is_none());
}

#[test]
fn a_closure_with_arguments_hands_over_a_handler_of_them() {
    let seen = Rc::new(Cell::new(None));
    let forwarded = {
        let seen = Rc::clone(&seen);
        move |hovered: bool| seen.set(Some(hovered))
    };

    let handler: Option<Handler<fn(bool)>> = forwarded.into_handler();
    handler.expect("a closure is always a handler").run(true);

    assert_eq!(seen.get(), Some(true));
}

fn provided() -> Option<u32> {
    with_context(|value: &u32| *value)
}

/// A handler that keeps what it reads from the context in force each time it runs.
fn reading() -> (Rc<RefCell<Vec<Option<u32>>>>, Handler) {
    let read = Rc::new(RefCell::new(Vec::new()));
    let handler = {
        let read = Rc::clone(&read);
        Handler::from(move || read.borrow_mut().push(provided()))
    };
    (read, handler)
}

#[test]
fn a_handler_runs_under_the_owner_it_was_written_in_whoever_runs_it() {
    let (read, handler, made) = {
        let _writer = owner_scope();
        provide_context(1u32);
        let made: Rc<Cell<Option<RwSignal<u32>>>> = Rc::default();
        let kept = Rc::clone(&made);
        let making = Handler::from(move || kept.set(Some(signal(0u32))));
        let (read, handler) = reading();
        (read, handler, (made, making))
    };
    let (made, making) = made;

    let caller = owner_scope();
    provide_context(2u32);
    handler.run();
    making.run();
    let caller_id = caller.id();
    drop(caller);
    dispose_owner(caller_id);

    assert_eq!(*read.borrow(), [Some(1)]);
    assert!(
        made.get().is_some_and(|signal| signal.is_alive()),
        "what it makes does not go with its caller"
    );
}

#[test]
fn a_handler_wrapped_in_another_still_runs_under_its_own_owner() {
    let (read, inner) = {
        let _writer = owner_scope();
        provide_context(1u32);
        reading()
    };
    let _wrapper = owner_scope();
    provide_context(2u32);
    let outer = Handler::from(move || inner.run());

    outer.run();

    assert_eq!(*read.borrow(), [Some(1)]);
}

#[test]
fn a_handler_answers_with_what_its_callback_returns() {
    let label: Handler<fn(usize) -> String> = Handler::from(|page| format!("Page {page}"));
    let kept = label.keep();

    assert_eq!(label.run(2), "Page 2");
    assert_eq!(kept.run(3), "Page 3");
}

#[test]
fn a_kept_handler_runs_under_its_own_owner_and_under_its_caller_s_once_that_is_gone() {
    let writer = owner_scope();
    provide_context(1u32);
    let (read, handler) = reading();
    let kept = handler.keep();
    let gone = writer.id();
    drop(writer);
    let _caller = owner_scope();
    provide_context(2u32);

    kept.run();
    dispose_owner(gone);
    kept.run();

    assert_eq!(*read.borrow(), [Some(1), Some(2)]);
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
fn a_handler_whose_owner_is_gone_panics_naming_where_it_was_made_and_where_it_was_run() {
    let writer = owner_scope();
    let made = line!() + 1;
    let handler: Handler<fn(bool)> = Handler::from(|_| ());
    let gone = writer.id();
    drop(writer);
    dispose_owner(gone);

    let run = line!() + 1;
    let message = panic_message(|| handler.run(true));

    assert!(
        message.contains("handler of type fn(bool) run after its owner was disposed"),
        "{message}"
    );
    assert!(
        message.contains(&format!("run at: {}:{run}", file!())),
        "{message}"
    );
    if cfg!(debug_assertions) {
        assert!(
            message.contains(&format!("made at: {}:{made}", file!())),
            "{message}"
        );
    }
    assert!(panic_message(|| handler.keep()).contains("kept after its owner was disposed"));
}

#[test]
fn a_box_handed_a_handler_whose_owner_is_gone_names_the_line_that_hands_it() {
    let writer = owner_scope();
    let handler = Handler::from(|| ());
    let gone = writer.id();
    drop(writer);
    dispose_owner(gone);

    let handed = line!() + 1;
    let message = panic_message(|| crate::DismissRegistration::confirmable(|_| (), handler));

    assert!(
        message.contains(&format!("kept at: {}:{handed}", file!())),
        "{message}"
    );
}

/// What a row's remove button does: the row goes while the handler that took it away is still running.
#[test]
fn a_handler_that_disposes_its_own_owner_has_its_state_until_it_returns() {
    let row = owner_scope();
    let name = OwnerCell::new(String::from("Layer 1"));
    let seen: Rc<RefCell<Vec<String>>> = Rc::default();
    let held = Rc::clone(&seen);
    let captured = String::from("captured");
    let owner = row.id();
    let remove = Handler::from(move || {
        held.borrow_mut().push(name.get());
        dispose_owner(owner);
        held.borrow_mut().push(captured.clone());
    });
    drop(row);

    remove.run();

    assert_eq!(*seen.borrow(), ["Layer 1", "captured"]);
    assert!(panic_message(|| remove.run()).contains("after its owner was disposed"));
}

#[test]
fn a_handler_goes_with_its_owner_and_a_box_given_a_closure_keeps_none() {
    let before = live_cell_count();
    let scope = owner_scope();
    let handler: Handler<fn(bool)> = Handler::from(|_| ());
    assert_eq!(live_cell_count(), before + 1);
    let _registration = crate::DismissRegistration::new(|_| ());
    let _kept = handler.keep();
    assert_eq!(live_cell_count(), before + 1);
    let gone = scope.id();
    drop(scope);
    dispose_owner(gone);
    assert_eq!(live_cell_count(), before);
}

#[test]
fn a_handler_written_outside_every_scope_does_not_belong_to_whoever_runs_it() {
    let made: Rc<Cell<Option<RwSignal<u32>>>> = Rc::default();
    let kept = Rc::clone(&made);
    let handler = Handler::from(move || kept.set(Some(signal(0u32))));

    let caller = owner_scope();
    let gone = caller.id();
    handler.run();
    drop(caller);
    dispose_owner(gone);

    assert!(made.get().is_some_and(|signal| signal.is_alive()));
}
