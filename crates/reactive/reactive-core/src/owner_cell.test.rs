use super::*;
use crate::{
    dispose_owner, effect, live_cell_count, memo, on_cleanup, owner_is_alive, owner_scope,
    reads_state, reset_runtime, root_scope, signal, with_owner,
};
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Makes something under an owner of its own and hands both back, the owner still alive.
fn owned<T>(make: impl FnOnce() -> T) -> (crate::OwnerId, T) {
    let scope = owner_scope();
    let made = make();
    (scope.id(), made)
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

struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

#[test]
fn every_copy_of_a_handle_reads_what_any_of_them_wrote() {
    reset_runtime();
    let names = OwnerCell::new(vec!["one"]);
    let add = move |name| names.update(|names| names.push(name));
    add("two");
    assert_eq!(names.get(), ["one", "two"]);
    assert_eq!(names.with(Vec::len), 2);
}

#[test]
fn a_handle_equals_its_copies_and_no_other_cell_holding_the_same_value() {
    reset_runtime();
    let (cell, other) = (OwnerCell::new(1), OwnerCell::new(1));
    let copy = cell;
    assert!(copy == cell);
    assert!(other != cell);
}

#[test]
fn reading_a_cell_subscribes_nobody() {
    reset_runtime();
    let runs = Rc::new(Cell::new(0));
    let cell = OwnerCell::new(1);
    let counted = Rc::clone(&runs);
    effect(move || {
        cell.get();
        counted.set(counted.get() + 1);
    });
    cell.update(|value| *value = 2);
    assert_eq!(runs.get(), 1);
    assert!(!reads_state(|| cell.get()).1);
}

#[test]
fn a_cell_is_freed_with_its_owner_and_not_before() {
    reset_runtime();
    let dropped = Rc::new(Cell::new(false));
    let flag = Rc::clone(&dropped);
    let before = live_cell_count();
    let (outer, (inner, held)) = owned(|| owned(|| OwnerCell::new(OnDrop(move || flag.set(true)))));
    let copy = held;
    assert_eq!(live_cell_count(), before + 1);
    copy.with(|_| ());
    assert!(!dropped.get() && owner_is_alive(inner));

    dispose_owner(outer);
    assert!(dropped.get());
    assert_eq!(live_cell_count(), before);
}

#[test]
fn a_component_built_and_disposed_a_hundred_times_leaves_no_cell_behind() {
    reset_runtime();
    let before = live_cell_count();
    for round in 0..100 {
        let (owner, _) = owned(|| (OwnerCell::new(round), OwnerCell::new("label")));
        dispose_owner(owner);
    }
    assert_eq!(live_cell_count(), before);
}

#[test]
fn reading_or_updating_a_freed_cell_names_its_type_and_the_place_it_happened() {
    reset_runtime();
    let (owner, cell) = owned(|| OwnerCell::new(7i32));
    dispose_owner(owner);

    let line = line!() + 1;
    let read = panic_message(|| cell.get());
    assert!(read.contains("cell of type i32 read after its owner was disposed"));
    assert!(
        read.contains(&format!("read at: {}:{line}", file!())),
        "{read}"
    );

    let line = line!() + 1;
    let updated = panic_message(|| cell.update(|value| *value = 8));
    assert!(updated.contains("cell of type i32 updated after its owner was disposed"));
    assert!(
        updated.contains(&format!("updated at: {}:{line}", file!())),
        "{updated}"
    );
}

#[cfg(debug_assertions)]
#[test]
fn reading_a_freed_cell_names_where_it_was_made_in_a_development_build() {
    reset_runtime();
    let line = line!() + 1;
    let (owner, cell) = owned(|| OwnerCell::new(7i32));
    dispose_owner(owner);
    let message = panic_message(|| cell.with(|value| *value));
    assert!(
        message.contains(&format!("made at: {}:{line}", file!())),
        "{message}"
    );
}

#[test]
fn a_handle_to_a_freed_cell_never_reads_the_one_that_took_its_place() {
    reset_runtime();
    let (owner, stale) = owned(|| OwnerCell::new(1i32));
    dispose_owner(owner);
    let fresh = OwnerCell::new(2i32);
    assert!(stale != fresh);
    assert!(panic_message(|| stale.get()).contains("after its owner was disposed"));
    assert_eq!(fresh.get(), 2);
}

#[test]
fn a_cleanup_reads_the_cells_of_its_own_owner_and_of_the_ones_around_it() {
    reset_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&seen);
    let (outer, _) = owned(|| {
        let around = OwnerCell::new("around");
        owned(|| {
            let own = OwnerCell::new("own");
            on_cleanup(move || recorded.borrow_mut().extend([own.get(), around.get()]));
        })
    });
    dispose_owner(outer);
    assert_eq!(*seen.borrow(), ["own", "around"]);
}

#[test]
fn updating_a_cell_the_teardown_in_progress_has_freed_does_nothing() {
    reset_runtime();
    let finished = Rc::new(Cell::new(false));
    let done = Rc::clone(&finished);
    let (owner, _) = owned(|| {
        let (_, of_a_child) = owned(|| OwnerCell::new(0));
        let made_after = Rc::new(Cell::new(None::<OwnerCell<i32>>));
        let later = Rc::clone(&made_after);
        OwnerCell::new(OnDrop(move || {
            of_a_child.update(|_| panic!("it is gone"));
            let later = later.get().expect("made before the teardown");
            later.update(|_| panic!("it is gone"));
            done.set(true);
        }));
        made_after.set(Some(OwnerCell::new(0)));
    });
    dispose_owner(owner);
    assert!(finished.get());
}

#[test]
fn a_cell_reaches_the_handles_it_holds_for_as_long_as_its_owner_lives() {
    reset_runtime();
    let (owner, action) = owned(|| {
        let count = signal(1);
        let doubled = memo(move || count.get() * 2);
        let step = OwnerCell::new(3);
        let run: Rc<dyn Fn() -> i32> = Rc::new(move || {
            count.update(|count| *count += step.get());
            doubled.get()
        });
        OwnerCell::new(run)
    });
    assert_eq!(action.get()(), 8);
    assert_eq!(action.get()(), 14);
    dispose_owner(owner);
    assert_eq!(live_cell_count(), 0);
}

#[test]
fn what_a_cell_holds_writes_the_signals_of_its_owner_as_it_is_dropped() {
    reset_runtime();
    let left = Rc::new(Cell::new(None));
    let seen = Rc::clone(&left);
    let (owner, _) = owned(|| {
        let open = signal(true);
        OwnerCell::new(OnDrop(move || {
            open.set(false);
            seen.set(Some(open.peek()));
        }))
    });
    dispose_owner(owner);
    assert_eq!(left.get(), Some(false));
}

#[test]
fn an_owner_let_go_by_what_a_cell_held_is_freed_in_the_same_teardown() {
    reset_runtime();
    let content = root_scope();
    let content_owner = content.id();
    let cleaned = Rc::new(Cell::new(None));
    let seen = Rc::clone(&cleaned);
    let label = Rc::new(Cell::new(None));
    let lent = Rc::clone(&label);
    on_cleanup(move || seen.set(lent.get().map(|label: crate::RwSignal<i32>| label.peek())));
    drop(content);

    let (owner, _) = owned(|| {
        label.set(Some(signal(5)));
        OwnerCell::new(OnDrop(move || dispose_owner(content_owner)))
    });
    dispose_owner(owner);
    assert!(!owner_is_alive(content_owner));
    assert_eq!(
        cleaned.get(),
        Some(5),
        "while the signals it reads are still there"
    );
}

#[test]
fn a_panic_in_what_a_cell_held_comes_out_once_everything_is_freed() {
    reset_runtime();
    let (owner, _) = owned(|| {
        OwnerCell::new(OnDrop(|| panic!("dropped badly")));
        owned(|| OwnerCell::new(1))
    });
    let outcome = catch_unwind(AssertUnwindSafe(|| dispose_owner(owner)));
    assert!(outcome.is_err());
    assert_eq!(live_cell_count(), 0);
}

#[test]
fn a_closure_kept_in_a_cell_may_dispose_the_owner_that_keeps_it() {
    reset_runtime();
    let scope = owner_scope();
    let owner = scope.id();
    let close = OwnerCell::new(Rc::new(move || dispose_owner(owner)));
    drop(scope);
    close.with(|close| close());
    assert!(!owner_is_alive(owner));
    assert_eq!(live_cell_count(), 0);
}

#[test]
fn effects_woken_while_a_cell_is_lent_run_once_it_is_back() {
    reset_runtime();
    let count = signal(0);
    let copied = OwnerCell::new(0);
    effect(move || {
        let count = count.get();
        copied.update(|copied| *copied = count);
    });
    copied.with(|_| count.set(1));
    assert_eq!(copied.get(), 1);
    copied.update(|_| count.set(2));
    assert_eq!(copied.get(), 2);
}

#[test]
fn touching_a_cell_while_it_is_lent_names_both_places() {
    reset_runtime();
    let cell = OwnerCell::new(1i32);
    assert_eq!(cell.with(|outer| cell.get() + outer), 2);

    let line = line!() + 1;
    let updated = panic_message(|| cell.with(|_| cell.update(|value| *value = 2)));
    assert!(
        updated.contains("cell of type i32 updated inside its own"),
        "{updated}"
    );
    let here = format!("{}:{line}", file!());
    assert_eq!(updated.matches(&here).count(), 2, "{updated}");
    let read = panic_message(|| cell.update(|value| *value = cell.get() + 1));
    assert!(
        read.contains("cell of type i32 read inside its own"),
        "{read}"
    );
    assert_eq!(
        cell.get(),
        1,
        "neither changed it, and it can be read again"
    );
}

#[test]
fn a_cell_made_detached_outlives_the_scope_it_was_made_in() {
    reset_runtime();
    let (owner, cell) = owned(|| crate::detached(|| OwnerCell::new(1)));
    dispose_owner(owner);
    assert_eq!(cell.get(), 1);
}

#[test]
fn a_handler_that_disposes_its_component_reads_and_updates_its_cells_until_it_returns() {
    reset_runtime();
    let before = live_cell_count();
    let left = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&left);
    let (page, (row, presses, open)) = owned(|| {
        let open = signal(true);
        let (row, presses) = owned(|| {
            OwnerCell::new(OnDrop(move || {
                open.set(false);
                sink.borrow_mut().push(open.peek());
            }));
            OwnerCell::new(1)
        });
        (row, presses, open)
    });

    with_owner(Some(row), || {
        dispose_owner(page);
        assert!(!owner_is_alive(page) && !owner_is_alive(row));
        presses.update(|presses| *presses += 1);
        assert_eq!(presses.get(), 2);
        assert!(left.borrow().is_empty(), "what it kept is still there");
    });

    assert_eq!(*left.borrow(), [false], "dropped before the signals went");
    assert!(!open.is_alive());
    assert_eq!(live_cell_count(), before);
    assert!(panic_message(|| presses.get()).contains("after its owner was disposed"));
}

#[test]
fn a_memo_left_to_a_handler_that_disposed_its_component_reads_the_cells_it_read_before() {
    reset_runtime();
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    let (page, (row, count, scaled)) = owned(|| {
        let factor = OwnerCell::new(10);
        let (row, (count, scaled)) = owned(|| {
            let count = signal(1);
            let offset = OwnerCell::new(1);
            OwnerCell::new(OnDrop(move || count.set(0)));
            let scaled = memo(move || {
                counted.set(counted.get() + 1);
                count.get() * factor.get() + offset.get()
            });
            (count, scaled)
        });
        (row, count, scaled)
    });

    with_owner(Some(row), || {
        dispose_owner(page);
        count.set(5);
        assert_eq!(scaled.get(), 51);
    });

    assert_eq!(runs.get(), 2, "nothing computes it as its cells go");
    assert!(!scaled.is_alive());
    assert_eq!(live_cell_count(), 0);
}

#[test]
fn a_handler_whose_owners_go_one_after_another_keeps_the_cells_of_them_all() {
    reset_runtime();
    let before = live_cell_count();
    let (page, (page_cell, (row, row_cell))) =
        owned(|| (OwnerCell::new("page"), owned(|| OwnerCell::new("row"))));
    with_owner(Some(row), || {
        dispose_owner(row);
        let late = OwnerCell::new("late");
        dispose_owner(page);
        assert_eq!(
            [row_cell.get(), late.get(), page_cell.get()],
            ["row", "late", "page"]
        );
    });
    assert_eq!(live_cell_count(), before);
}

#[test]
fn a_component_disposed_by_a_handler_run_from_a_teardown_lends_it_its_cells_and_frees_them_after() {
    reset_runtime();
    let (component, cell) = owned(|| OwnerCell::new(1));
    let read = Rc::new(Cell::new(0));
    let sink = Rc::clone(&read);
    let (page, _) = owned(|| {
        OwnerCell::new(OnDrop(move || {
            with_owner(Some(component), || {
                dispose_owner(component);
                sink.set(cell.get());
            })
        }))
    });
    dispose_owner(page);
    assert_eq!(read.get(), 1);
    assert!(!owner_is_alive(component));
    assert_eq!(live_cell_count(), 0);
}

#[test]
fn a_handle_from_before_a_reset_names_no_cell_made_after_it() {
    reset_runtime();
    let old = OwnerCell::new(1);
    reset_runtime();
    assert_eq!(live_cell_count(), 0);
    let fresh: Vec<_> = (2..10).map(OwnerCell::new).collect();
    assert!(!fresh.contains(&old));
    assert!(panic_message(|| old.get()).contains("after its owner was disposed"));
}
