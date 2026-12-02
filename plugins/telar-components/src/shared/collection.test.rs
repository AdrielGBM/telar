use std::collections::HashSet;

use telar::{Container, ControlSize, LayoutScrollArea, LayoutStyle, box_item};

use super::*;
use crate::shared::selection::Selection;

struct Fruit {
    name: &'static str,
    disabled: bool,
}

impl Entry for Fruit {
    type Key = &'static str;

    fn key(&self) -> &&'static str {
        &self.name
    }

    fn text(&self) -> &str {
        self.name
    }

    fn disabled(&self) -> bool {
        self.disabled
    }
}

/// The fruit named, those starting with `~` disabled.
fn fruit(names: &[&'static str]) -> Collection<Fruit> {
    let entries = names
        .iter()
        .map(|name| match name.strip_prefix('~') {
            Some(name) => Fruit {
                name,
                disabled: true,
            },
            None => Fruit {
                name,
                disabled: false,
            },
        })
        .collect();
    Collection::new(Rc::new(entries))
}

fn places() -> RowPlaces {
    let mut made = None;
    LayoutScrollArea::new_with(LayoutStyle::new(), |viewport| {
        let size = ControlSize::default();
        made = Some(RowPlaces::fixed(
            viewport,
            size,
            crate::shared::row_height(size),
        ));
        Ok(box_item(Container::new(LayoutStyle::column(), vec![])?))
    })
    .expect("an empty scroll area builds");
    made.expect("a scroll area builds its content before it returns")
}

/// A state over what `shown` holds choosing one entry, every entry not disabled choosable.
fn one_over(shown: RwSignal<Collection<Fruit>>) -> CollectionState<Fruit> {
    CollectionState::new(
        move || shown.get(),
        RowSelection::new(None),
        |_| true,
        places(),
    )
}

/// A state over what `shown` holds choosing many entries, every entry not disabled choosable, and the signal its entries chosen are kept in.
fn many_over(
    shown: RwSignal<Collection<Fruit>>,
) -> (CollectionState<Fruit>, RwSignal<HashSet<&'static str>>) {
    let rows = signal(HashSet::new());
    let selection = RowSelection::new(Some(Selection::Many { rows, active: None }));
    let state = CollectionState::new(move || shown.get(), selection, |_| true, places());
    (state, rows)
}

fn chosen(many: RwSignal<HashSet<&'static str>>) -> Vec<&'static str> {
    let mut chosen: Vec<&'static str> = many.get().into_iter().collect();
    chosen.sort();
    chosen
}

#[test]
fn a_step_passes_over_disabled_entries_and_wraps_or_stops_at_the_ends() {
    let shown = fruit(&["apple", "~banana", "cherry", "~date"]);
    assert_eq!(shown.step(Some(0), true, Ends::Wrap), Some(2));
    assert_eq!(shown.step(Some(2), false, Ends::Wrap), Some(0));
    assert_eq!(
        shown.step(Some(2), true, Ends::Wrap),
        Some(0),
        "past the last entry it may stop on, it goes round"
    );
    assert_eq!(
        shown.step(Some(2), true, Ends::Stop),
        Some(2),
        "stopping at the end stays on the last entry it may stop on"
    );
    assert_eq!(shown.step(Some(0), false, Ends::Stop), Some(0));
    assert_eq!(
        shown.step(None, false, Ends::Wrap),
        Some(0),
        "from no entry a step lands on the first"
    );
    assert_eq!(
        fruit(&["~apple", "~banana"]).step(Some(0), true, Ends::Wrap),
        None
    );
}

#[test]
fn home_and_end_land_on_the_first_and_last_entries_the_cursor_may_stop_on() {
    let shown = fruit(&["~apple", "banana", "cherry", "~date"]);
    assert_eq!(shown.first(), Some(1));
    assert_eq!(shown.last(), Some(2));
    assert_eq!(fruit(&["~apple"]).first(), None);
    assert_eq!(fruit(&[]).last(), None);
}

#[test]
fn type_ahead_walks_to_the_next_match_and_goes_round() {
    crate::test_support::fresh_layout_runtime();
    let shown = fruit(&["delta", "alpha", "dune", "~dill"]);
    let state = one_over(signal(shown.clone()));
    let seek = |c: char| {
        let at = state.at(&shown);
        state.seek(c, &shown, at);
        state.cursor()
    };
    assert_eq!(seek('d'), Some("delta"));
    assert_eq!(seek('d'), Some("dune"));
    assert_eq!(
        seek('d'),
        Some("delta"),
        "past the last match it goes round, passing over a disabled one"
    );
}

#[test]
fn the_cursor_is_seeded_again_once_its_entry_is_gone() {
    crate::test_support::fresh_layout_runtime();
    let shown = signal(fruit(&["~apple", "banana", "cherry"]));
    let state = one_over(shown);
    state.seed_cursor();
    assert_eq!(
        state.cursor(),
        Some("banana"),
        "with nothing chosen, the first entry it may stop on"
    );

    state.put_cursor(&"cherry");
    state.seed_cursor();
    assert_eq!(
        state.cursor(),
        Some("cherry"),
        "a cursor on a listed entry stays"
    );

    shown.set(fruit(&["~apple", "banana"]));
    state.seed_cursor();
    assert_eq!(state.cursor(), Some("banana"));
    assert_eq!(state.cursor_index(), Some(1));
}

#[test]
fn a_cursor_whose_entry_is_gone_is_seeded_on_the_first_chosen() {
    crate::test_support::fresh_layout_runtime();
    let shown = signal(fruit(&["apple", "banana", "cherry"]));
    let (state, _) = many_over(shown);
    let entries = shown.get();
    assert!(state.choose(&entries, 2, Gesture::Only));
    state.put_cursor(&"banana");

    shown.set(fruit(&["apple", "cherry"]));
    state.seed_cursor();
    assert_eq!(state.cursor(), Some("cherry"));
}

#[test]
fn gestures_choose_by_key_and_pass_over_disabled_entries() {
    crate::test_support::fresh_layout_runtime();
    let shown = fruit(&["apple", "~banana", "cherry", "date"]);
    let (state, many) = many_over(signal(shown.clone()));

    assert!(state.choose(&shown, 0, Gesture::Only));
    assert_eq!(chosen(many), ["apple"]);
    assert!(state.choose(&shown, 2, Gesture::Range { keep: false }));
    assert_eq!(
        chosen(many),
        ["apple", "cherry"],
        "a range runs over the entries that can be chosen"
    );
    assert!(state.choose(&shown, 3, Gesture::Toggle));
    assert_eq!(chosen(many), ["apple", "cherry", "date"]);
    assert!(
        !state.choose(&shown, 1, Gesture::Only),
        "a disabled entry is not chosen"
    );
    assert_eq!(chosen(many), ["apple", "cherry", "date"]);
    assert_eq!(state.cursor(), Some("date"));

    state.choose_all(&shown);
    assert!(chosen(many).is_empty(), "once all are chosen, none");
    state.choose_all(&shown);
    assert_eq!(chosen(many), ["apple", "cherry", "date"]);
}

#[test]
fn walking_with_shift_chooses_from_the_anchor_and_the_rule_says_what_can_be_chosen() {
    crate::test_support::fresh_layout_runtime();
    let shown = fruit(&["apple", "banana", "cherry", "date"]);
    let many = signal(HashSet::new());
    let selection = RowSelection::new(Some(Selection::Many {
        rows: many,
        active: None,
    }));
    let state = CollectionState::new(
        {
            let shown = shown.clone();
            move || shown.clone()
        },
        selection,
        |fruit: &Fruit| fruit.name != "banana",
        places(),
    );
    state.seed_cursor();
    state.walk_to(&shown, 3, Some(0), true);
    assert_eq!(chosen(many), ["apple", "cherry", "date"]);
    assert_eq!(state.cursor(), Some("date"));
}
