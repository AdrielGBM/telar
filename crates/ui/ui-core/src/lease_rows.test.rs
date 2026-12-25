use std::cell::Cell;
use std::rc::Rc;

use reactive_core::{effect, live_signal_count, on_cleanup, owner_scope, reset_runtime};

use super::*;

type Todo = (u32, &'static str);

/// A row over a signal of the todo, which counts how many were made.
struct Made {
    text: Memo<&'static str>,
}

fn rows_of(todos: RwSignal<Vec<Todo>>, made: &Rc<Cell<usize>>) -> Memo<Vec<Leased<Made>>> {
    let made = Rc::clone(made);
    lease_rows(
        move || todos.get(),
        |todo| todo.0,
        move |todo| {
            made.set(made.get() + 1);
            Made {
                text: memo(move || todo.get().1),
            }
        },
    )
}

fn texts(rows: Memo<Vec<Leased<Made>>>) -> Vec<&'static str> {
    rows.peek().iter().map(|row| row.text.get()).collect()
}

#[test]
fn a_row_keeping_its_key_follows_its_new_value() {
    reset_runtime();
    let todos = signal(vec![(1, "before"), (2, "other")]);
    let made = Rc::default();
    let rows = rows_of(todos, &made);
    let first = rows.peek()[0].clone();
    todos.set(vec![(2, "other"), (1, "after")]);
    assert_eq!(texts(rows), ["other", "after"]);
    assert_eq!(first.text.get(), "after");
    assert!(rows.peek()[1] == first);
    assert_eq!(made.get(), 2);
}

#[test]
fn a_listing_of_the_same_rows_wakes_nobody_who_reads_which_they_are() {
    reset_runtime();
    let todos = signal(vec![(1, "a"), (2, "b")]);
    let rows = rows_of(todos, &Rc::default());
    let (listings, reads) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let counted = Rc::clone(&listings);
    effect(move || {
        rows.with(|_| counted.set(counted.get() + 1));
    });
    for row in rows.peek() {
        let reads = Rc::clone(&reads);
        effect(move || {
            row.text.get();
            reads.set(reads.get() + 1);
        });
    }
    todos.set(vec![(1, "a"), (2, "changed")]);
    assert_eq!(listings.get(), 1);
    assert_eq!(reads.get(), 3, "only the changed row's reader runs again");
}

#[test]
fn a_row_held_after_it_left_keeps_its_last_value_and_is_the_same_once_its_key_is_back() {
    reset_runtime();
    let todos = signal(vec![(1, "a"), (2, "last")]);
    let made = Rc::default();
    let rows = rows_of(todos, &made);
    let leaving = rows.peek()[1].clone();
    todos.set(vec![(1, "a")]);
    todos.set(vec![(1, "b")]);
    assert_eq!(leaving.text.get(), "last");
    todos.set(vec![(1, "b"), (2, "back")]);
    assert_eq!(leaving.text.get(), "back");
    assert!(rows.peek()[1] == leaving);
    assert_eq!(made.get(), 2);
}

#[test]
fn a_row_nobody_holds_is_freed_with_what_it_made() {
    reset_runtime();
    let todos = signal(vec![(1, "a")]);
    let rows = rows_of(todos, &Rc::default());
    let before = live_signal_count();
    for _ in 0..3 {
        todos.set(vec![(1, "a"), (2, "b"), (3, "c")]);
        assert!(live_signal_count() > before);
        todos.set(vec![(1, "a")]);
        assert_eq!(live_signal_count(), before);
    }
    assert_eq!(texts(rows), ["a"]);
}

#[test]
fn a_key_back_once_its_row_is_gone_makes_another() {
    reset_runtime();
    let todos = signal(vec![(1, "a")]);
    let made = Rc::default();
    let rows = rows_of(todos, &made);
    todos.set(Vec::new());
    todos.set(vec![(1, "again")]);
    assert_eq!(texts(rows), ["again"]);
    assert_eq!(made.get(), 2);
}

#[test]
fn two_items_sharing_a_key_are_two_rows() {
    reset_runtime();
    let todos = signal(vec![(1, "a"), (1, "b")]);
    let rows = rows_of(todos, &Rc::default());
    assert_eq!(texts(rows), ["a", "b"]);
    todos.set(vec![(1, "a"), (1, "c")]);
    assert_eq!(texts(rows), ["a", "c"]);
}

#[test]
fn what_making_a_row_reads_does_not_list_them_again() {
    reset_runtime();
    let todos = signal(vec![1, 2]);
    let title = signal("a");
    let listings = Rc::new(Cell::new(0));
    let counted = Rc::clone(&listings);
    let rows = lease_rows(
        move || {
            counted.set(counted.get() + 1);
            todos.get()
        },
        |todo| *todo,
        move |_| title.get(),
    );
    title.set("b");
    assert_eq!(listings.get(), 1);
    assert_eq!(
        rows.peek().iter().map(|row| **row).collect::<Vec<_>>(),
        ["a", "a"]
    );
}

#[test]
fn the_rows_go_with_the_owner_the_map_was_made_under() {
    reset_runtime();
    let todos = signal(vec![1, 2]);
    let gone = Rc::new(Cell::new(0));
    let scope = owner_scope();
    let marks = Rc::clone(&gone);
    let rows = lease_rows(
        move || todos.get(),
        |todo| *todo,
        move |_| {
            let marks = Rc::clone(&marks);
            on_cleanup(move || marks.set(marks.get() + 1));
        },
    );
    let held = rows.peek();
    let owner = scope.id();
    drop(scope);
    reactive_core::dispose_owner(owner);
    assert_eq!(gone.get(), 2);
    drop(held);
    assert_eq!(gone.get(), 2);
}

#[test]
fn a_row_named_by_its_place_follows_the_item_now_there() {
    reset_runtime();
    let todos = signal(vec!["a", "b"]);
    let rows = lease_places(move || todos.get(), |todo| todo);
    let first = rows.peek()[0].clone();
    todos.set(vec!["new", "a", "b"]);
    assert_eq!(first.get(), "new");
    assert_eq!(
        rows.peek().iter().map(|row| row.get()).collect::<Vec<_>>(),
        ["new", "a", "b"]
    );
}

#[test]
fn a_branch_is_made_once_while_it_is_the_one_taken_and_follows_what_it_holds() {
    let shown = signal(Some("draft"));
    let made = Rc::new(Cell::new(0));
    let counted = Rc::clone(&made);
    let branch = lease_branch(
        move || (shown.get().is_some(), shown.get().unwrap_or("nothing")),
        move |held| {
            counted.set(counted.get() + 1);
            move || held.get()
        },
    );
    let first = branch.peek();
    shown.set(Some("sent"));
    assert_eq!(first(), "sent");
    assert_eq!(made.get(), 1, "the branch stays");

    shown.set(None);
    assert_eq!(branch.peek()(), "nothing");
    assert_eq!(first(), "sent", "a branch left keeps the last it held");
    assert_eq!(made.get(), 2);
}
