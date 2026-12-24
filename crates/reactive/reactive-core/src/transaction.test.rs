use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use super::*;
use crate::{dispose_owner, effect, owner_scope, signal};

#[test]
fn revert_restores_the_snapshot_bit_for_bit() {
    let value = signal(0.1f32 + 0.2f32);
    let original = value.peek().to_bits();
    let tx = Transaction::new(value);

    tx.begin().unwrap();
    tx.preview(|v| *v *= 3.7).unwrap();
    tx.preview(|v| *v += 1e-7).unwrap();
    assert_ne!(value.peek().to_bits(), original);

    tx.revert().unwrap();
    assert_eq!(value.peek().to_bits(), original);
    assert!(!tx.is_open());
}

#[test]
fn commit_answers_before_and_after_exactly_once() {
    let value = signal(10);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = heard.clone();
    let tx = Transaction::new(value).on_commit(move |b, a| sink.borrow_mut().push((*b, *a)));

    tx.begin().unwrap();
    tx.preview(|v| *v = 20).unwrap();
    tx.preview(|v| *v = 30).unwrap();

    assert_eq!(tx.commit(), Ok((10, 30)));
    assert_eq!(tx.commit(), Err(TransactionError::NotOpen));
    assert_eq!(tx.revert(), Err(TransactionError::NotOpen));
    assert_eq!(*heard.borrow(), vec![(10, 30)]);
    assert_eq!(value.peek(), 30, "a commit keeps what was previewed");
}

#[test]
fn a_preview_is_live_but_a_revert_of_nothing_writes_nothing() {
    let value = signal(1);
    let runs = Rc::new(Cell::new(0));
    let seen = runs.clone();
    effect(move || {
        value.get();
        seen.set(seen.get() + 1);
    });
    let tx = Transaction::new(value);

    tx.begin().unwrap();
    tx.revert().unwrap();
    assert_eq!(runs.get(), 1, "nothing previewed, nothing written");

    tx.begin().unwrap();
    tx.preview(|v| *v = 2).unwrap();
    assert_eq!(runs.get(), 2, "readers follow the preview");
}

#[test]
fn a_second_transaction_on_the_same_signal_is_refused() {
    let value = signal(0);
    let outer = Transaction::new(value);
    let inner = Transaction::new(value);

    outer.begin().unwrap();
    assert_eq!(outer.begin(), Err(TransactionError::AlreadyOpen));
    assert_eq!(inner.begin(), Err(TransactionError::AlreadyOpen));
    assert_eq!(inner.preview(|v| *v = 5), Err(TransactionError::NotOpen));
    assert_eq!(value.peek(), 0);

    outer.commit().unwrap();
    assert_eq!(inner.begin(), Ok(()), "released by the commit");
    inner.revert().unwrap();

    let other = Transaction::new(signal(0));
    other.begin().unwrap();
    assert_eq!(outer.begin(), Ok(()), "other signals are independent");
}

#[test]
fn an_outside_write_moves_the_base_instead_of_being_clobbered() {
    let value = signal(1);
    let tx = Transaction::new(value);

    tx.begin().unwrap();
    tx.preview(|v| *v = 2).unwrap();
    value.set(100);
    tx.revert().unwrap();
    assert_eq!(
        value.peek(),
        100,
        "a revert keeps what the other writer left"
    );

    tx.begin().unwrap();
    tx.preview(|v| *v = 2).unwrap();
    value.set(100);
    tx.preview(|v| *v += 1).unwrap();
    assert_eq!(tx.before(), Some(100));
    assert_eq!(
        tx.commit(),
        Ok((100, 101)),
        "and a commit reports only the gesture's change"
    );
}

#[test]
fn a_write_the_preview_itself_causes_is_the_previews() {
    let value = signal(0);
    effect(move || {
        if value.get() > 10 {
            value.set(10);
        }
    });
    let tx = Transaction::new(value);

    tx.begin().unwrap();
    tx.preview(|v| *v = 50).unwrap();
    assert_eq!(value.peek(), 10, "clamped by the effect");
    tx.revert().unwrap();
    assert_eq!(value.peek(), 0, "the clamp did not become the snapshot");
}

#[test]
fn disposing_the_owner_mid_gesture_reverts_and_releases_the_signal() {
    let value = signal(7);
    let scope = owner_scope();
    let tx = Transaction::new(value);
    let owner = scope.id();
    drop(scope);

    tx.begin().unwrap();
    tx.preview(|v| *v = 99).unwrap();
    dispose_owner(owner);

    assert_eq!(value.peek(), 7, "nobody confirmed the edit");
    assert_eq!(tx.commit(), Err(TransactionError::Disposed));
    let next = Transaction::new(value);
    assert_eq!(next.begin(), Ok(()), "the signal is free again");
}

#[test]
fn a_signal_disposed_mid_gesture_closes_the_transaction() {
    let scope = owner_scope();
    let value = signal(3);
    let owner = scope.id();
    drop(scope);
    let tx = Transaction::new(value);

    tx.begin().unwrap();
    dispose_owner(owner);
    assert_eq!(tx.preview(|v| *v = 4), Err(TransactionError::Disposed));
    assert!(!tx.is_open());
}

#[test]
fn the_commit_listener_subscribes_nothing() {
    let value = signal(0);
    let other = signal(0);
    let tx = Transaction::new(value).on_commit(move |_, _| {
        other.get();
    });
    let runs = Rc::new(Cell::new(0));
    let seen = runs.clone();
    let trigger = signal(false);
    effect(move || {
        seen.set(seen.get() + 1);
        if trigger.get() {
            tx.begin().unwrap();
            tx.commit().unwrap();
        }
    });
    trigger.set(true);
    let before = runs.get();
    other.set(1);
    assert_eq!(runs.get(), before);
}

#[test]
fn a_revert_is_heard_with_the_snapshot_however_it_was_asked_for() {
    let value = signal(1);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = heard.clone();
    let scope = owner_scope();
    let owner = scope.id();
    let tx = Transaction::new(value).on_revert(move |before| sink.borrow_mut().push(*before));
    drop(scope);

    tx.begin().unwrap();
    tx.preview(|v| *v = 5).unwrap();
    tx.revert().unwrap();
    assert_eq!(
        value.peek(),
        1,
        "the signal is back before the listener hears it"
    );

    tx.begin().unwrap();
    tx.preview(|v| *v = 7).unwrap();
    tx.commit().unwrap();

    tx.begin().unwrap();
    tx.preview(|v| *v = 9).unwrap();
    dispose_owner(owner);

    assert_eq!(*heard.borrow(), vec![1, 7], "a commit is not a revert");
    assert_eq!(value.peek(), 7);
}

#[test]
fn a_transaction_on_a_bound_part_reverts_that_part_and_claims_its_signal() {
    let pane = signal((240.0f32, false));
    let size = pane.bind(|pane| pane.0, |pane, size| pane.0 = size);
    let tx = Transaction::new(size.clone());

    tx.begin().unwrap();
    tx.preview(|size| *size = 300.0).unwrap();
    assert_eq!(
        pane.peek(),
        (300.0, false),
        "a preview writes through the binding"
    );
    assert_eq!(
        Transaction::new(pane).begin(),
        Err(TransactionError::AlreadyOpen),
        "the signal behind the binding is the one claimed"
    );

    tx.revert().unwrap();
    assert_eq!(pane.peek(), (240.0, false));
    assert_eq!(tx.target().peek(), 240.0);
}

#[test]
fn a_write_to_another_part_of_the_signal_leaves_the_snapshot_alone() {
    let pane = signal((240.0f32, false));
    let size = pane.bind(|pane| pane.0, |pane, size| pane.0 = size);
    let collapsed = pane.bind(|pane| pane.1, |pane, collapsed| pane.1 = collapsed);
    let tx = Transaction::new(size);

    tx.begin().unwrap();
    tx.preview(|size| *size = 300.0).unwrap();
    collapsed.set(true);
    assert_eq!(tx.before(), Some(240.0));

    tx.revert().unwrap();
    assert_eq!(
        pane.peek(),
        (240.0, true),
        "a revert puts back its own part and keeps the other's write"
    );
}

#[test]
fn a_write_to_the_bound_part_from_elsewhere_moves_the_snapshot() {
    let pane = signal((240.0f32, false));
    let size = pane.bind(|pane| pane.0, |pane, size| pane.0 = size);
    let tx = Transaction::new(size);

    tx.begin().unwrap();
    tx.preview(|size| *size = 300.0).unwrap();
    pane.update(|pane| *pane = (320.0, true));
    tx.revert().unwrap();
    assert_eq!(pane.peek(), (320.0, true));
}

#[test]
fn a_preview_whose_own_write_takes_the_owner_away_is_reverted() {
    let value = signal(0);
    let scope = owner_scope();
    let gesture = Transaction::new(value);
    let owner = scope.id();
    drop(scope);
    effect(move || {
        if value.get() == 1 {
            dispose_owner(owner);
        }
    });

    gesture.begin().unwrap();
    assert_eq!(gesture.preview(|held| *held = 1), Ok(()));

    assert_eq!(value.get(), 0);
}

#[test]
fn a_preview_clamped_and_then_ended_by_what_it_woke_is_reverted_all_the_way() {
    let value = signal(0);
    let scope = owner_scope();
    let gesture = Transaction::new(value);
    let owner = scope.id();
    drop(scope);
    effect(move || {
        if value.get() > 10 {
            value.set(10);
        }
    });
    effect(move || {
        if value.get() == 10 {
            dispose_owner(owner);
        }
    });

    gesture.begin().unwrap();
    assert_eq!(gesture.preview(|held| *held = 50), Ok(()));

    assert_eq!(value.get(), 0);
}

#[test]
fn a_preview_whose_own_write_takes_the_signal_away_closes_the_gesture() {
    let scope = owner_scope();
    let value = signal(0);
    let owner = scope.id();
    drop(scope);
    let gesture = Transaction::new(value);
    effect(move || {
        if value.try_get() == Some(1) {
            dispose_owner(owner);
        }
    });

    gesture.begin().unwrap();
    assert_eq!(gesture.preview(|held| *held = 1), Ok(()));

    assert!(!gesture.is_open());
    assert_eq!(gesture.commit(), Err(TransactionError::NotOpen));
}

#[test]
fn a_preview_that_makes_two_effects_panic_raises_the_first_and_leaves_the_gesture_to_revert() {
    let value = signal(0);
    effect(move || assert!(value.get() < 5, "the first effect"));
    effect(move || assert!(value.get() < 5, "the second effect"));
    let gesture = Transaction::new(value);
    gesture.begin().unwrap();

    let raised = catch_unwind(AssertUnwindSafe(|| gesture.preview(|held| *held = 9)));

    let raised = raised.expect_err("nothing catches the panic of an effect");
    assert_eq!(raised.downcast_ref(), Some(&"the first effect"));
    gesture.revert().unwrap();
    assert_eq!(value.peek(), 0);
}

/// A value that says so in a signal each time a copy of it is dropped.
#[derive(Clone, PartialEq)]
struct Counted {
    value: i32,
    dropped: crate::RwSignal<u32>,
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.dropped.update(|dropped| *dropped += 1);
    }
}

#[test]
fn what_a_value_a_preview_replaces_writes_as_it_goes_reaches_its_effects() {
    let dropped = signal(0);
    let heard = Rc::new(Cell::new(0));
    let log = Rc::clone(&heard);
    effect(move || log.set(dropped.get()));
    let value = signal(Counted { value: 0, dropped });
    let gesture = Transaction::new(value);
    gesture.begin().unwrap();

    gesture.preview(|held| held.value = 1).unwrap();

    assert_eq!(heard.get(), dropped.peek());
    gesture.commit().unwrap();
}

/// A value the first copy of which to go panics once `fails` is set.
#[derive(Clone)]
struct Fragile {
    value: i32,
    fails: Rc<Cell<bool>>,
}

impl PartialEq for Fragile {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Drop for Fragile {
    fn drop(&mut self) {
        assert!(!self.fails.replace(false), "a value that fails as it goes");
    }
}

#[test]
fn a_preview_whose_old_value_panics_as_it_goes_still_tells_a_write_from_elsewhere_from_its_own() {
    let fails = Rc::new(Cell::new(false));
    let of = |value: i32| Fragile {
        value,
        fails: Rc::clone(&fails),
    };
    let value = signal(of(0));
    let armed = Rc::clone(&fails);
    effect(move || armed.set(value.with(|held| held.value == 1)));
    let gesture = Transaction::new(value);
    gesture.begin().unwrap();

    let raised = catch_unwind(AssertUnwindSafe(|| gesture.preview(|held| held.value = 1)));
    assert!(raised.is_err());
    value.set(of(5));
    gesture.revert().unwrap();

    assert_eq!(value.peek_with(|held| held.value), 5);
}
