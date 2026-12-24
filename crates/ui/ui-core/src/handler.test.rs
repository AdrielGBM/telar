use std::cell::{Cell, RefCell};
use std::rc::Rc;

use reactive_core::{RwSignal, dispose_owner, owner_scope, provide_context, signal, with_context};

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
fn a_clone_runs_the_same_callback() {
    let (count, bump) = counting();
    let handler = Handler::from(bump);
    let copy = handler.clone();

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
    handler.clone().run(false);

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
fn a_handler_whose_owner_is_gone_runs_under_its_caller_s() {
    let (read, handler) = {
        let writer = owner_scope();
        provide_context(1u32);
        let made = reading();
        let gone = writer.id();
        drop(writer);
        dispose_owner(gone);
        made
    };
    let _caller = owner_scope();
    provide_context(2u32);

    handler.run();

    assert_eq!(*read.borrow(), [Some(2)]);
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

#[test]
fn a_handler_written_straight_in_content_handled_here_outlives_it_and_one_of_its_components_does_not()
 {
    let handlers: Rc<RefCell<Vec<Handler>>> = Rc::default();
    let made: Rc<RefCell<Vec<RwSignal<u32>>>> = Rc::default();
    let page = owner_scope();
    let content = {
        let (handlers, made) = (Rc::clone(&handlers), Rc::clone(&made));
        crate::Template::new(move |()| {
            let making = || {
                let made = Rc::clone(&made);
                Handler::from(move || made.borrow_mut().push(signal(0u32)))
            };
            let straight = making();
            let _component = owner_scope();
            handlers.borrow_mut().extend([straight, making()]);
            Ok(Vec::new())
        })
        .handled_here()
    };
    drop(page);
    let card = owner_scope();
    content.build(()).expect("it builds");
    let id = card.id();
    drop(card);
    for handler in handlers.borrow().iter() {
        handler.run();
    }
    dispose_owner(id);

    let alive: Vec<bool> = made
        .borrow()
        .iter()
        .map(|signal| signal.is_alive())
        .collect();
    assert_eq!(alive, [true, false]);
}
