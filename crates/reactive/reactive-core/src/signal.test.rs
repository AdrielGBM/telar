use super::*;
use crate::{effect, memo, owner_scope, reset_runtime};
use std::cell::Cell;
use std::rc::Rc;

struct Opaque;

#[test]
fn a_handle_equals_its_copies_and_no_other_signal_holding_the_same_value() {
    reset_runtime();
    let (count, other) = (signal(1), signal(1));
    let copy = count;
    assert!(copy == count && copy.read_only() == count.read_only());
    assert!(other != count && other.read_only() != count.read_only());

    let (doubled, same) = (memo(move || count.get() * 2), memo(move || count.get() * 2));
    let copy = doubled;
    assert!(copy == doubled);
    assert!(same != doubled);
}

#[test]
fn handles_compare_whatever_they_hold() {
    reset_runtime();
    let (one, other) = (signal(Opaque), signal(Opaque));
    let copy = one;
    assert!(copy == one);
    assert!(one != other);
}

/// Makes one handle alone, frees it and makes another, which is handed the storage the first one freed.
fn freed_and_remade<T: Copy>(make: impl Fn() -> T) -> (T, T) {
    let scope = owner_scope();
    let freed = make();
    let owner = scope.id();
    drop(scope);
    crate::dispose_owner(owner);
    (freed, make())
}

#[test]
fn a_handle_whose_storage_is_gone_still_compares_and_never_equals_what_took_its_place() {
    reset_runtime();
    let (freed, next) = freed_and_remade(|| signal(1));
    let copy = freed;
    assert!(!freed.is_alive() && copy == freed);
    assert!(freed != next && freed.read_only() != next.read_only());

    let (freed, next) = freed_and_remade(|| memo(|| 1));
    let copy = freed;
    assert!(!freed.is_alive() && copy == freed);
    assert!(freed != next);
}

#[test]
fn comparing_handles_follows_neither() {
    reset_runtime();
    let (one, other) = (signal(1), signal(1));
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        let _ = one == other;
        counted.set(counted.get() + 1);
    });
    one.set(2);
    other.set(2);
    assert_eq!(runs.get(), 1);
}
