use std::borrow::Cow;
use std::cell::RefCell;

use telar::{Container, ControlSize, Handler, LayoutScrollArea, LayoutStyle, box_item};

use super::*;
use crate::shared::selection::Selection;

struct Fruit {
    name: &'static str,
    disabled: bool,
}

impl Entry for Fruit {
    type Key = &'static str;
    type Bound = &'static str;

    fn key(&self) -> &&'static str {
        &self.name
    }

    fn text(&self) -> Cow<'_, str> {
        Cow::Borrowed(self.name)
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
    Collection::new(entries)
}

fn places() -> RowPlaces {
    let mut made = None;
    LayoutScrollArea::new_with(LayoutStyle::new(), |viewport| {
        let size = ControlSize::default();
        made = Some(RowPlaces::fixed(
            signal(Some(viewport)),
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
        RowSelection::new(Selection::own()),
        |_| true,
        places(),
        None,
    )
}

/// A state over what `shown` holds choosing many entries, every entry not disabled choosable, and the signal its entries chosen are kept in.
fn many_over(
    shown: RwSignal<Collection<Fruit>>,
) -> (CollectionState<Fruit>, RwSignal<Vec<&'static str>>) {
    let rows = signal(Vec::new());
    let selection = RowSelection::new(Selection::from(rows));
    let state = CollectionState::new(move || shown.get(), selection, |_| true, places(), None);
    (state, rows)
}

fn chosen(many: RwSignal<Vec<&'static str>>) -> Vec<&'static str> {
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
    let many = signal(Vec::new());
    let selection = RowSelection::new(Selection::from(many));
    let state = CollectionState::new(
        {
            let shown = shown.clone();
            move || shown.clone()
        },
        selection,
        |fruit: &Fruit| fruit.name != "banana",
        places(),
        None,
    );
    state.seed_cursor();
    state.walk_to(&shown, 3, Some(0), true);
    assert_eq!(chosen(many), ["apple", "cherry", "date"]);
    assert_eq!(state.cursor(), Some("date"));
}

impl GridRow for &'static str {
    fn is_one_cell(&self) -> bool {
        false
    }
}

type Grid = CollectionState<Fruit, GridCell<&'static str, usize>>;

/// A state over what `shown` holds whose cursor walks cells under a head, choosing many entries and telling `heard` of every entry activated, and the signal its entries chosen are kept in.
fn grid_over(
    shown: RwSignal<Collection<Fruit>>,
    heard: Rc<RefCell<Vec<&'static str>>>,
) -> (Grid, RwSignal<Vec<&'static str>>) {
    let rows = signal(Vec::new());
    let selection = RowSelection::new(Selection::from(rows));
    let on_activate = Handler::from(move |key| heard.borrow_mut().push(key));
    let state = CollectionState::new(
        move || shown.get(),
        selection,
        |_| true,
        places(),
        Some(on_activate),
    );
    (state, rows)
}

fn cell(row: &'static str, column: usize) -> GridCell<&'static str, usize> {
    GridCell {
        row: Line::Entry(row),
        column,
    }
}

fn head(column: usize) -> GridCell<&'static str, usize> {
    GridCell {
        row: Line::Head,
        column,
    }
}

#[test]
fn walking_the_rows_keeps_the_column_the_cursor_was_on() {
    crate::test_support::fresh_layout_runtime();
    let shown = fruit(&["apple", "~banana", "cherry", "date"]);
    let (state, _) = grid_over(signal(shown.clone()), Rc::default());
    state.put_cursor(&cell("apple", 2));

    let down = shown.step_line(Line::Entry(0), true);
    state.walk_line(&shown, down, 2, Some(0), false);
    assert_eq!(
        state.cursor(),
        Some(cell("cherry", 2)),
        "a step down passes over a disabled row and stays in the column"
    );
    state.walk_to(&shown, 3, Some(2), false);
    assert_eq!(state.cursor(), Some(cell("date", 2)));
    state.move_to(&shown, 0);
    assert_eq!(state.cursor(), Some(cell("apple", 2)));
    assert!(state.choose(&shown, 2, Gesture::Only));
    assert_eq!(
        state.cursor(),
        Some(cell("cherry", 2)),
        "choosing a row keeps the column too"
    );
}

#[test]
fn the_head_is_a_stop_before_the_first_row_that_chooses_nothing() {
    crate::test_support::fresh_layout_runtime();
    let shown = fruit(&["~apple", "banana", "cherry"]);
    assert_eq!(
        shown.step_line(Line::Entry(1), false),
        Line::Head,
        "up from the first row the cursor may stop on is the head"
    );
    assert_eq!(shown.step_line(Line::Head, true), Line::Entry(1));
    assert_eq!(
        shown.step_line(Line::Entry(2), true),
        Line::Head,
        "past the last row it goes round through the head"
    );
    assert_eq!(shown.step_line(Line::Head, false), Line::Entry(2));
    assert_eq!(
        fruit(&[]).step_line(Line::Head, true),
        Line::Head,
        "with no rows the head is the only stop"
    );

    let (state, many) = grid_over(signal(shown.clone()), Rc::default());
    state.seed_cursor();
    state.walk_line(&shown, Line::Head, 1, Some(1), true);
    assert_eq!(state.cursor(), Some(head(1)));
    assert_eq!(shown.line_of(&head(1)), Some(Line::Head));
    assert_eq!(state.cursor_index(), None, "the head is no row's");
    assert!(
        chosen(many).is_empty(),
        "walking onto the head chooses nothing"
    );

    let list = one_over(signal(shown.clone()));
    list.put_cursor(&"banana");
    list.walk_line(&shown, Line::Head, (), Some(1), false);
    assert_eq!(
        list.cursor(),
        Some("banana"),
        "a cursor with no head stays where it is"
    );
}

#[test]
fn home_and_end_across_the_rows_reach_the_head_and_the_last_row() {
    crate::test_support::fresh_layout_runtime();
    let shown = fruit(&["apple", "banana", "~cherry"]);
    let (state, many) = grid_over(signal(shown.clone()), Rc::default());
    state.seed_cursor();

    let end = shown.last().map_or(Line::Head, Line::Entry);
    state.walk_line(&shown, end, 3, Some(0), true);
    assert_eq!(
        state.cursor(),
        Some(cell("banana", 3)),
        "the last row the cursor may stop on, in the column asked for"
    );
    assert_eq!(chosen(many), ["apple", "banana"]);

    state.walk_line(&shown, Line::Head, 0, Some(1), true);
    assert_eq!(state.cursor(), Some(head(0)));
    assert_eq!(
        chosen(many),
        ["apple", "banana"],
        "the head leaves the rows chosen as they were"
    );

    let (state, _) = grid_over(signal(fruit(&["~apple"])), Rc::default());
    state.seed_cursor();
    assert_eq!(
        state.cursor(),
        Some(head(0)),
        "with no row to stop on, the cursor starts on the head"
    );
}

#[test]
fn a_cell_whose_row_is_gone_moves_to_the_row_that_took_its_place_or_the_head() {
    crate::test_support::fresh_layout_runtime();
    let shown = signal(fruit(&["apple", "banana", "cherry"]));
    let (state, _) = grid_over(shown, Rc::default());
    state.seed_cursor();
    assert_eq!(state.cursor(), Some(cell("apple", 0)));

    state.put_cursor(&cell("cherry", 2));
    state.seed_cursor();
    assert_eq!(
        state.cursor(),
        Some(cell("cherry", 2)),
        "a cell in a row still listed stays"
    );

    shown.set(fruit(&["apple", "banana"]));
    state.seed_cursor();
    assert_eq!(
        state.cursor(),
        Some(cell("banana", 2)),
        "the last row gone, the one before it, in the same column"
    );

    state.put_cursor(&head(2));
    shown.set(fruit(&["banana"]));
    state.seed_cursor();
    assert_eq!(state.cursor(), Some(head(2)), "a cell of the head stays");

    state.put_cursor(&cell("banana", 1));
    shown.set(fruit(&[]));
    state.seed_cursor();
    assert_eq!(state.cursor(), Some(head(0)), "with no rows left, the head");
}

#[test]
fn a_double_press_activates_a_row_chosen_alone_and_never_the_head() {
    crate::test_support::fresh_layout_runtime();
    let shown = signal(fruit(&["apple", "~banana", "cherry"]));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (state, _) = grid_over(shown, heard.clone());
    let choose = |rows: &Collection<Fruit>, index, gesture| state.choose(rows, index, gesture);

    let cherry = cell("cherry", 1);
    state.press(&cherry, telar::PressedBy::Mouse, choose);
    state.press(&cherry, telar::PressedBy::Mouse, choose);
    state.double_press(&cherry);
    assert_eq!(*heard.borrow(), ["cherry"]);

    let banana = cell("banana", 1);
    state.press(&banana, telar::PressedBy::Mouse, choose);
    state.press(&banana, telar::PressedBy::Mouse, choose);
    state.double_press(&banana);
    assert_eq!(*heard.borrow(), ["cherry"], "a disabled row is not chosen");

    let head = head(1);
    state.press(&head, telar::PressedBy::Mouse, choose);
    state.press(&cherry, telar::PressedBy::Mouse, choose);
    state.double_press(&cherry);
    state.double_press(&head);
    assert_eq!(
        *heard.borrow(),
        ["cherry"],
        "a pair begun on the head activates nothing"
    );
}
