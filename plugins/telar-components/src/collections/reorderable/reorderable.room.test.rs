use std::cell::RefCell;
use std::rc::Rc;

use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::testing::{Scoped, hold, key_with, lay_out, moved, press, release, route};
use telar::{
    Accessible, AlignItems, Axis, ComponentList, Container, Direction, Key, LayoutItem,
    LayoutStyle, NamedKey, ReadSignal, Rect, RwSignal, box_item, layout_signal, signal,
};

use super::*;
use crate::collections::reorder_zones::reorder_zones::DropPreview;
use crate::test_support::{Shown, fresh_layout_runtime, shown, slot_rect, swatch, swatch_slot};

const GAP: f32 = 8.0;
/// How many items a wrapping list holds on a line.
const PER_LINE: usize = 3;

struct List {
    tree: ComponentList,
    items: RwSignal<Vec<char>>,
    moves: Rc<RefCell<Vec<(usize, usize)>>>,
    rect: ReadSignal<Rect>,
    axis: Axis,
    wrap: bool,
    direction: Direction,
    pressed: (f64, f64),
}

/// A list of one item per name in `names`, each holding its [`swatch`], `GAP` apart along `axis`, wrapping after `PER_LINE` items when it does, laid out as small as it goes at the top of an 800x600 surface.
fn letters(names: &str, axis: Axis, wrap: bool, preview: DropPreview) -> Scoped<List> {
    letters_in(Direction::Ltr, names, axis, wrap, preview)
}

/// [`letters`] read in `direction`.
fn letters_in(
    direction: Direction,
    names: &str,
    axis: Axis,
    wrap: bool,
    preview: DropPreview,
) -> Scoped<List> {
    fresh_layout_runtime();
    telar::focus::clear();
    let items = signal(names.chars().collect::<Vec<char>>());
    let moves = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&moves);
    telar::testing::scoped(|| {
        let widget = reorderable(
            ReorderableProps::props()
                .label("Letters")
                .children(markup(move |list| {
                    MarkupEach::each(
                        list,
                        move || items.get(),
                        |name: &char| *name,
                        |row, name| MarkupCall::call(row, name.peek(), swatch),
                        0.0,
                    )
                }))
                .on_move(move |from, to| {
                    recorded.borrow_mut().push((from, to));
                    items.update(|items| {
                        telar::apply_move(items, from, to);
                    });
                })
                .orientation(axis)
                .gap(GAP)
                .wrap_items(wrap)
                .drop_preview(preview)
                .build(),
        )
        .unwrap();
        let rect = layout_signal(widget.layout_node()).unwrap();
        let (slot, _) = swatch_slot();
        let held = match wrap {
            true => LayoutStyle::new().width(PER_LINE as f32 * (slot.width + GAP) - GAP),
            false => LayoutStyle::new(),
        };
        let held = Container::new(held, vec![widget]).unwrap().dir(direction);
        let root = Container::new(
            LayoutStyle::new().flex_column().align(AlignItems::START),
            vec![box_item(held)],
        )
        .unwrap();
        let node = root.layout_node();
        let tree = ComponentList::new(box_item(root));
        lay_out(node, 800.0, 600.0);
        List {
            tree,
            items,
            moves,
            rect,
            axis,
            wrap,
            direction,
            pressed: (0.0, 0.0),
        }
    })
}

impl List {
    /// The point `along` of the way through slot `index` in the order the list is read, halfway across it.
    fn slot(&self, index: usize, along: f32) -> (f64, f64) {
        let slot = self.slot_box(index);
        let (x, y) = match self.axis {
            Axis::Horizontal if self.direction == Direction::Rtl => (1.0 - along, 0.5),
            Axis::Horizontal => (along, 0.5),
            Axis::Vertical => (0.5, along),
        };
        (
            f64::from(slot.x + slot.width * x),
            f64::from(slot.y + slot.height * y),
        )
    }

    fn slot_box(&self, index: usize) -> Rect {
        let per_line = self.wrap.then_some(PER_LINE);
        slot_rect(
            self.rect.get(),
            index,
            self.axis,
            per_line,
            GAP,
            self.direction,
        )
    }

    fn shown(&self) -> Shown {
        telar::relayout_if_dirty();
        shown(
            &self.tree,
            &[self.rect.get()],
            self.axis,
            self.wrap,
            GAP,
            self.direction,
        )
    }

    fn press(&mut self, at: (f64, f64)) {
        self.pressed = at;
        route(&mut self.tree, &press(at.0, at.1));
    }

    fn move_to(&mut self, at: (f64, f64)) -> Shown {
        route(&mut self.tree, &moved(at.0, at.1));
        self.shown()
    }

    fn release(&mut self, at: (f64, f64)) -> Shown {
        route(&mut self.tree, &release(at.0, at.1));
        self.shown()
    }

    /// Where the box of the item pressed in slot `from` is drawn with the pointer at `at`: moved as far as the pointer, kept inside the list, and along it unless it wraps.
    fn held_at(&self, from: usize, at: (f64, f64)) -> (f32, f32) {
        let rect = self.rect.get();
        let (x, y) = (at.0 as f32, at.1 as f32);
        let (pressed_x, pressed_y) = (self.pressed.0 as f32, self.pressed.1 as f32);
        let x = x.clamp(rect.x, rect.x + rect.width);
        let y = y.clamp(rect.y, rect.y + rect.height);
        let (x, y) = match (self.wrap, self.axis) {
            (true, _) => (x, y),
            (false, Axis::Horizontal) => (x, pressed_y),
            (false, Axis::Vertical) => (pressed_x, y),
        };
        let origin = self.slot_box(from);
        (origin.x + x - pressed_x, origin.y + y - pressed_y)
    }
}

/// Carries the item in slot `from` of `list` through `path`, each point with the slots the list must show there, and lets go at the last: at every step the item is drawn once, under the pointer, and the list shows one room for it, where the drop then puts it.
fn carry(list: &mut List, from: usize, path: &[((f64, f64), &str)]) {
    let name = list.items.peek()[from];
    list.press(list.slot(from, 0.5));
    for (at, slots) in path {
        assert_eq!(
            list.move_to(*at),
            Shown {
                slots: vec![slots.to_string()],
                off: vec![(name, list.held_at(from, *at))],
                repeated: Vec::new(),
            },
            "carrying {name} to {at:?}"
        );
    }
    let (last, _) = path.last().copied().unwrap();
    let before = list.shown();
    let landed = list.release(last);
    assert_eq!(
        landed,
        Shown {
            slots: before.put_down(name),
            off: Vec::new(),
            repeated: Vec::new(),
        },
        "the drop lands in the room"
    );
    let order: String = list.items.peek().iter().collect();
    let read: String = landed.slots[0]
        .chars()
        .filter(char::is_ascii_lowercase)
        .collect();
    assert_eq!(
        read, order,
        "the drop is reported as the move the list showed"
    );
}

/// The point `by` past the middle of slot `slot` in the order the list is read.
fn far(list: &List, slot: usize, by: f64) -> (f64, f64) {
    let (x, y) = list.slot(slot, 0.5);
    match (list.axis, list.direction) {
        (Axis::Horizontal, Direction::Rtl) => (x - by, y),
        (Axis::Horizontal, Direction::Ltr) => (x + by, y),
        (Axis::Vertical, _) => (x, y + by),
    }
}

/// Carries an item from the middle to the start and on past it, then to the end and on past it, and puts it down there, in a list read in `direction`.
fn from_the_middle_to_either_edge(axis: Axis) {
    from_the_middle_to_either_edge_in(Direction::Ltr, axis);
}

fn from_the_middle_to_either_edge_in(direction: Direction, axis: Axis) {
    let mut list = letters_in(direction, "abcd", axis, false, DropPreview::Gap);
    let path = [
        (list.slot(1, 0.75), "a_cd"),
        (list.slot(0, 0.25), "_acd"),
        (far(&list, 0, -400.0), "_acd"),
        (list.slot(2, 0.75), "ac_d"),
        (list.slot(3, 0.75), "acd_"),
        (far(&list, 3, 900.0), "acd_"),
    ];
    carry(&mut list, 1, &path);
    assert_eq!(*list.moves.borrow(), [(1, 4)]);
}

#[test]
fn a_row_shows_one_copy_and_one_room_from_the_middle_to_either_edge() {
    from_the_middle_to_either_edge(Axis::Horizontal);
}

#[test]
fn a_column_shows_one_copy_and_one_room_from_the_middle_to_either_edge() {
    from_the_middle_to_either_edge(Axis::Vertical);
}

#[test]
fn with_reduced_motion_the_list_shows_the_same_one_copy_and_one_room() {
    telar::set_reduced_motion_override(Some(true));
    from_the_middle_to_either_edge(Axis::Horizontal);
    telar::set_reduced_motion_override(None);
}

#[test]
fn the_first_and_the_last_item_open_one_room_at_either_edge() {
    for axis in [Axis::Horizontal, Axis::Vertical] {
        let mut list = letters("abcd", axis, false, DropPreview::Gap);
        let path = [(far(&list, 3, 900.0), "bcd_")];
        carry(&mut list, 0, &path);
        drop(list);

        let mut list = letters("abcd", axis, false, DropPreview::Gap);
        let path = [
            (list.slot(3, 0.75), "abc_"),
            (far(&list, 0, -900.0), "_abc"),
        ];
        carry(&mut list, 3, &path);
        drop(list);

        let mut list = letters("abcd", axis, false, DropPreview::Gap);
        let path = [(far(&list, 0, -900.0), "_bcd")];
        carry(&mut list, 0, &path);
    }
}

/// A pointer that leaves the list sideways still carries the item along it.
#[test]
fn a_pointer_off_the_side_of_a_row_keeps_one_room_in_it() {
    let mut list = letters("abcd", Axis::Horizontal, false, DropPreview::Gap);
    let (x, y) = list.slot(2, 0.75);
    carry(&mut list, 0, &[((x, y + 300.0), "bc_d")]);
}

/// A pointer that reports its first move far past the end of the list, as a quick flick does, holds the item where it was pressed: it was drawn that far behind the pointer, and past the end of the list on the wrong side of it, while the room opened at the end.
#[test]
fn an_item_flicked_past_the_end_is_held_where_it_was_pressed() {
    let mut list = letters("abcd", Axis::Horizontal, false, DropPreview::Gap);
    let past_the_end = far(&list, 3, 900.0);
    carry(&mut list, 1, &[(past_the_end, "acd_")]);
}

#[test]
fn a_wrapped_list_closes_the_room_in_the_line_the_item_left_and_opens_it_in_the_line_it_is_over() {
    across_lines(Direction::Ltr);
}

#[test]
fn a_wrapped_list_read_right_to_left_moves_the_room_across_its_lines_counted_from_the_right() {
    across_lines(Direction::Rtl);
}

#[test]
fn a_row_read_right_to_left_shows_one_copy_and_one_room_from_the_middle_to_either_edge() {
    from_the_middle_to_either_edge_in(Direction::Rtl, Axis::Horizontal);
}

/// From the first line to the second and back, to the end of the list, and from the second line to the first, in a list read in `direction`.
fn across_lines(direction: Direction) {
    let mut list = letters_in(
        direction,
        "abcdef",
        Axis::Horizontal,
        true,
        DropPreview::Gap,
    );
    let path = [
        (list.slot(1, 0.75), "a_c/def"),
        (list.slot(4, 0.25), "acd/_ef"),
        (list.slot(0, 0.25), "_ac/def"),
        (list.slot(5, 0.75), "acd/ef_"),
        (list.slot(4, 0.25), "acd/_ef"),
    ];
    carry(&mut list, 1, &path);
    assert_eq!(*list.moves.borrow(), [(1, 4)]);
    drop(list);

    let mut list = letters_in(
        direction,
        "abcdef",
        Axis::Horizontal,
        true,
        DropPreview::Gap,
    );
    let path = [
        (list.slot(1, 0.25), "a_b/cdf"),
        (far(&list, 0, -400.0), "_ab/cdf"),
        (list.slot(5, 0.75), "abc/df_"),
    ];
    carry(&mut list, 4, &path);
    assert_eq!(*list.moves.borrow(), [(4, 6)]);
}

#[test]
fn with_a_line_nothing_moves_and_the_item_stays_where_it_is() {
    let mut list = letters("abcd", Axis::Horizontal, false, DropPreview::Line);
    let held = list.slot(1, 0.5);
    list.press(held);
    for at in [list.slot(3, 0.75), far(&list, 0, -400.0)] {
        assert_eq!(
            list.move_to(at),
            Shown {
                slots: vec!["abcd".into()],
                off: Vec::new(),
                repeated: Vec::new(),
            }
        );
    }
    let put_down = list.slot(3, 0.75);
    let landed = list.release(put_down);
    assert_eq!(landed.slots, ["acdb"]);
}

#[test]
fn a_keyboard_step_moves_the_item_without_lifting_it() {
    stepped_later(Direction::Ltr, NamedKey::ArrowRight);
}

/// Right to left, Alt+← steps an item to the same place a pointer carrying it one slot to the left drops it.
#[test]
fn right_to_left_a_keyboard_step_lands_where_the_pointer_would() {
    stepped_later(Direction::Rtl, NamedKey::ArrowLeft);
    let mut list = letters_in(
        Direction::Rtl,
        "abcd",
        Axis::Horizontal,
        false,
        DropPreview::Gap,
    );
    let path = [(list.slot(2, 0.75), "ac_d")];
    carry(&mut list, 1, &path);
}

/// Steps the second item of a row read in `direction` one place later with Alt and `later`.
fn stepped_later(direction: Direction, later: NamedKey) {
    let mut list = letters_in(direction, "abcd", Axis::Horizontal, false, DropPreview::Gap);
    let at = list.slot(1, 0.5);
    list.press(at);
    list.release(at);
    route(
        &mut list.tree,
        &key_with(Key::Named(later), hold(false, true)),
    );
    hold(false, false);
    telar::testing::advance_time(std::time::Duration::from_millis(16));
    assert_eq!(
        list.shown(),
        Shown {
            slots: vec!["acbd".into()],
            off: Vec::new(),
            repeated: Vec::new(),
        }
    );
}
