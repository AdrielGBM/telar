use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use telar::{KeyboardConvention, effect};

use super::*;

fn ids(names: &[&str]) -> Vec<Arc<str>> {
    names.iter().map(|name| Arc::from(*name)).collect()
}

fn chosen(rows: RwSignal<Vec<Arc<str>>>) -> Vec<String> {
    let mut chosen: Vec<String> = rows.get().iter().map(|id| id.to_string()).collect();
    chosen.sort();
    chosen
}

/// A selection of many rows bound to the signals it hands back: the rows chosen and the active one.
fn several() -> (
    RowSelection<Arc<str>>,
    RwSignal<Vec<Arc<str>>>,
    RwSignal<Option<Arc<str>>>,
) {
    crate::test_support::fresh_layout_runtime();
    let (rows, active) = (signal(Vec::new()), signal(None));
    let selection = RowSelection::new(Selection::Many {
        rows: rows.into(),
        active: Some(active.into()),
    });
    (selection, rows, active)
}

fn held(shift: bool, ctrl: bool, meta: bool) -> ModifiersState {
    ModifiersState {
        is_shift: shift,
        is_ctrl: ctrl,
        is_meta: meta,
        ..Default::default()
    }
}

#[test]
fn a_press_asks_for_what_made_it_and_its_modifiers_say_and_one_row_only_in_a_selection_of_one() {
    let (many, ..) = several();
    crate::test_support::keyboard(KeyboardConvention::Pc);
    let multiple = |modifiers| many.gesture(PressedBy::Mouse, modifiers);
    assert_eq!(multiple(held(false, false, false)), Gesture::Only);
    assert_eq!(multiple(held(false, true, false)), Gesture::Toggle);
    assert_eq!(
        multiple(held(true, false, false)),
        Gesture::Range { keep: false }
    );
    assert_eq!(
        multiple(held(true, true, false)),
        Gesture::Range { keep: true }
    );
    assert_eq!(
        multiple(held(false, false, true)),
        Gesture::Only,
        "Command is not the primary modifier on a PC"
    );
    crate::test_support::keyboard(KeyboardConvention::Mac);
    assert_eq!(multiple(held(false, false, true)), Gesture::Toggle);
    crate::test_support::keyboard(KeyboardConvention::Pc);
    for (by, asked) in [
        (PressedBy::Touch, Gesture::Toggle),
        (PressedBy::Reader, Gesture::Toggle),
        (PressedBy::Key, Gesture::Only),
        (PressedBy::App, Gesture::Only),
    ] {
        assert_eq!(many.gesture(by, held(false, false, false)), asked, "{by:?}");
    }
    assert_eq!(
        many.gesture(PressedBy::Touch, held(true, false, false)),
        Gesture::Range { keep: false },
        "a finger with Shift held on a keyboard beside it"
    );
    let one = RowSelection::<Arc<str>>::new(Selection::own());
    assert!(!one.is_multiple(), "a selection left unbound takes one row");
    assert_eq!(
        one.gesture(PressedBy::Mouse, held(true, true, false)),
        Gesture::Only
    );
    assert_eq!(
        one.gesture(PressedBy::Touch, held(false, false, false)),
        Gesture::Only
    );
}

#[test]
fn a_selection_of_one_keeps_one_row_whatever_the_gesture() {
    crate::test_support::fresh_layout_runtime();
    let one = signal(None);
    let selection = RowSelection::new(Selection::from(one));
    let order = ids(&["a", "b", "c"]);
    selection.apply(Gesture::Only, &order[0], || order.clone(), None);
    selection.apply(Gesture::Toggle, &order[2], || order.clone(), None);
    assert_eq!(one.get().as_deref(), Some("c"));
    selection.all(&order);
    assert_eq!(one.get().as_deref(), Some("c"), "Ctrl+A chooses nothing");
    assert!(selection.is_selected(&Arc::from("c")));
    assert!(!selection.is_selected(&Arc::from("a")));
}

#[test]
fn a_toggle_adds_and_takes_away_and_a_range_runs_from_the_anchor() {
    let (selection, rows, _) = several();
    let order = ids(&["a", "b", "c", "d", "e"]);
    selection.apply(Gesture::Only, &order[1], || order.clone(), None);
    selection.apply(Gesture::Toggle, &order[3], || order.clone(), None);
    assert_eq!(chosen(rows), ["b", "d"]);
    selection.apply(
        Gesture::Range { keep: false },
        &order[0],
        || order.clone(),
        None,
    );
    assert_eq!(
        chosen(rows),
        ["a", "b", "c", "d"],
        "from the row toggled last, back to the row pressed"
    );
    selection.apply(
        Gesture::Range { keep: false },
        &order[4],
        || order.clone(),
        None,
    );
    assert_eq!(chosen(rows), ["d", "e"], "the anchor stays where it was");
    selection.apply(Gesture::Toggle, &order[0], || order.clone(), None);
    selection.apply(
        Gesture::Range { keep: true },
        &order[1],
        || order.clone(),
        None,
    );
    assert_eq!(chosen(rows), ["a", "b", "d", "e"], "kept beside the others");
    selection.apply(Gesture::Toggle, &order[1], || order.clone(), None);
    assert_eq!(chosen(rows), ["a", "d", "e"]);
}

#[test]
fn a_range_with_no_anchor_runs_from_the_cursor() {
    let (selection, rows, _) = several();
    let order = ids(&["a", "b", "c", "d"]);
    selection.apply(
        Gesture::Range { keep: false },
        &order[3],
        || order.clone(),
        Some(&order[1]),
    );
    assert_eq!(chosen(rows), ["b", "c", "d"]);
    selection.apply(
        Gesture::Range { keep: false },
        &order[2],
        || order.clone(),
        None,
    );
    assert_eq!(chosen(rows), ["b", "c"], "and that row is the anchor after");
}

#[test]
fn all_chooses_every_row_and_then_none() {
    let (selection, rows, _) = several();
    let order = ids(&["a", "b", "c"]);
    selection.apply(Gesture::Only, &order[1], || order.clone(), None);
    selection.all(&order);
    assert_eq!(chosen(rows), ["a", "b", "c"]);
    selection.all(&order);
    assert!(chosen(rows).is_empty());
}

#[test]
fn the_active_row_follows_the_anchor_and_a_range_runs_from_where_the_application_puts_it() {
    let (selection, rows, active) = several();
    let order = ids(&["a", "b", "c", "d"]);
    selection.apply(Gesture::Only, &order[1], || order.clone(), None);
    assert_eq!(active.get().as_deref(), Some("b"));
    selection.apply(Gesture::Toggle, &order[3], || order.clone(), None);
    assert_eq!(active.get().as_deref(), Some("d"));
    selection.apply(
        Gesture::Range { keep: false },
        &order[2],
        || order.clone(),
        None,
    );
    assert_eq!(active.get().as_deref(), Some("d"), "a range leaves it");
    active.set(Some(Arc::from("a")));
    selection.apply(
        Gesture::Range { keep: false },
        &order[1],
        || order.clone(),
        None,
    );
    assert_eq!(chosen(rows), ["a", "b"]);
}

#[test]
fn the_bound_rows_hear_each_change_and_nothing_that_changes_nothing() {
    let (selection, rows, _) = several();
    let heard = Rc::new(Cell::new(0));
    let hearing = heard.clone();
    effect(move || {
        rows.with(|_| ());
        hearing.set(hearing.get() + 1);
    });
    let order = ids(&["a", "b"]);
    selection.apply(Gesture::Only, &order[0], || order.clone(), None);
    selection.apply(Gesture::Only, &order[0], || order.clone(), None);
    selection.all(&order);
    assert_eq!(
        heard.get(),
        3,
        "once on its first run, then once per change"
    );
    assert_eq!(
        selection.first_of(order.iter().rev()).as_deref(),
        Some("b"),
        "the first chosen in the order asked"
    );
}
