use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use crate::{
    batch, effect, live_effect_count, live_signal_count, memo, on_cleanup, owner_is_alive,
    provide_context, reset_runtime, signal, with_context,
};

#[test]
fn what_a_lease_made_lives_until_the_last_clone_goes() {
    reset_runtime();
    let source = signal(1);
    let before = (live_signal_count(), live_effect_count());
    let row = Leased::new(|| memo(move || source.get() * 10));
    let shown = row.clone();
    drop(row);
    source.set(2);
    assert_eq!(shown.get(), 20);
    drop(shown);
    assert_eq!((live_signal_count(), live_effect_count()), before);
}

#[test]
fn a_lease_made_in_a_run_outlives_the_runs_that_follow() {
    reset_runtime();
    let source = signal(0);
    let kept: Rc<RefCell<Option<Leased<crate::RwSignal<i32>>>>> = Rc::default();
    let first = Rc::clone(&kept);
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        source.get();
        counted.set(counted.get() + 1);
        first
            .borrow_mut()
            .get_or_insert_with(|| Leased::new(|| signal(7)));
    });
    source.set(1);
    source.set(2);
    assert_eq!(runs.get(), 3);
    assert_eq!(kept.borrow().as_ref().map(|lease| lease.get()), Some(7));
}

#[test]
fn a_lease_let_go_in_a_batch_is_freed_as_the_batch_closes() {
    reset_runtime();
    let freed = Rc::new(Cell::new(false));
    let marks = Rc::clone(&freed);
    let lease = Leased::new(|| on_cleanup(move || marks.set(true)));
    batch(|| {
        drop(lease);
        assert!(!freed.get(), "an effect the batch wakes may still read it");
    });
    assert!(freed.get());
}

#[test]
fn the_value_goes_while_what_its_making_created_still_stands() {
    struct ReadsAsItGoes(crate::RwSignal<i32>, Rc<Cell<i32>>);
    impl Drop for ReadsAsItGoes {
        fn drop(&mut self) {
            self.1.set(self.0.peek());
        }
    }
    reset_runtime();
    let read = Rc::new(Cell::new(0));
    let seen = Rc::clone(&read);
    drop(Leased::new(|| ReadsAsItGoes(signal(5), seen)));
    assert_eq!(read.get(), 5);
}

#[test]
fn making_a_lease_subscribes_nothing() {
    reset_runtime();
    let read = signal(0);
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        counted.set(counted.get() + 1);
        drop(Leased::new(|| read.get()));
    });
    read.set(1);
    assert_eq!(runs.get(), 1);
}

#[test]
fn a_lease_reads_the_context_of_where_it_was_made_and_goes_with_it() {
    reset_runtime();
    let around = crate::owner_scope();
    let outer = around.id();
    provide_context(String::from("outer"));
    let lease = Leased::new(|| with_context(|name: &String| name.clone()));
    drop(around);
    assert_eq!(lease.as_deref(), Some("outer"));
    let own = lease.owner();
    dispose_owner(outer);
    assert!(!owner_is_alive(own));
    drop(lease);
}

#[test]
fn a_weak_handle_gives_the_lease_back_only_while_another_holds_it() {
    reset_runtime();
    let lease = Leased::new(|| 3);
    let weak = lease.downgrade();
    assert!(weak.upgrade().is_some_and(|held| held == lease));
    drop(lease);
    assert!(weak.upgrade().is_none());
}

#[test]
fn a_making_that_panics_leaves_nothing_behind() {
    reset_runtime();
    let before = live_signal_count();
    let made = catch_unwind(AssertUnwindSafe(|| {
        Leased::new(|| {
            signal(1);
            panic!("half made");
        })
    }));
    assert!(made.is_err());
    assert_eq!(live_signal_count(), before);
}

#[test]
fn two_leases_are_equal_only_when_one_is_a_clone_of_the_other() {
    reset_runtime();
    let lease = Leased::new(|| 1);
    assert_eq!(lease, lease.clone());
    assert_ne!(lease, Leased::new(|| 1));
}

#[test]
fn a_lease_made_following_runs_its_maker_again_when_what_it_read_changes() {
    reset_runtime();
    let name = signal("before");
    let asked = |make: fn(&dyn Fn() -> &'static str) -> Leased<&'static str>| {
        memo(move || make(&move || name.get()))
    };
    let following = asked(|read| Leased::following(read));
    let fixed = asked(|read| Leased::new(read));
    name.set("after");
    assert_eq!(*following.get(), "after");
    assert_eq!(*fixed.get(), "before");
}
