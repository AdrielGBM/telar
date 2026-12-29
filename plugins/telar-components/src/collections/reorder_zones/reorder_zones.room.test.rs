use telar::__markup::{MarkupCall, MarkupEach, MarkupVirtual, markup};
use telar::testing::{hold, key_with, lay_out, moved, press, release, route};
use telar::{
    AlignItems, ComponentList, Container, LayoutItem, LayoutScrollArea, LayoutStyle, NamedKey,
    Rect, RwSignal, VirtualRows, box_item, signal,
};

use super::*;
use crate::collections::reorder_zones::reorder_zone::{ReorderZoneProps, reorder_zone};
use crate::test_support::{Shown, fresh_layout_runtime, shown, slot_rect, swatch, swatch_slot};

const GAP: f32 = 8.0;
/// How many items a wrapping container holds on a line.
const PER_LINE: usize = 3;

/// How a board's containers lay out their items.
#[derive(Clone, Copy)]
enum Run {
    /// Each container along `Axis`, on one line.
    Strip(Axis),
    /// Each container a row wrapping after `PER_LINE` items.
    Wrapped,
    /// One column of a `virtual` loop in a scroll tall enough to build every item.
    Virtual,
}

impl Run {
    fn axis(self) -> Axis {
        match self {
            Self::Strip(axis) => axis,
            Self::Wrapped => Axis::Horizontal,
            Self::Virtual => Axis::Vertical,
        }
    }

    fn per_line(self) -> Option<usize> {
        matches!(self, Self::Wrapped).then_some(PER_LINE)
    }

    /// The space between two items: none in a `virtual` loop, whose rows are stacked as they come.
    fn gap(self) -> f32 {
        match self {
            Self::Virtual => 0.0,
            Self::Strip(_) | Self::Wrapped => GAP,
        }
    }
}

struct Board {
    tree: ComponentList,
    items: RwSignal<Vec<Vec<char>>>,
    zones: Vec<NodeId>,
    run: Run,
    pressed: (f64, f64),
}

/// The items of container `zone` of `items`, each holding its [`swatch`], written as a `for … key` loop, or a `virtual` one under `rows`.
fn looped(
    items: RwSignal<Vec<Vec<char>>>,
    zone: usize,
    rows: Option<VirtualRows<char>>,
) -> ReorderItems<char> {
    markup(move |list| {
        let source = move || items.get()[zone].clone();
        let row = |row: &mut ChildrenSink, name: ReadSignal<char>| {
            MarkupCall::call(row, name.peek(), swatch)
        };
        match rows.clone() {
            None => MarkupEach::each(list, source, |name: &char| *name, row, 0.0),
            Some(rows) => {
                let (slot, _) = swatch_slot();
                let window = RowWindow {
                    rows,
                    overscan: slot.height * 4.0,
                };
                MarkupVirtual::windowed(list, window, source, |name: &char| *name, row)
            }
        }
    })
}

/// One container of a group per element of `zones`, holding an item per name, as `run` lays them out: rows stacked, or columns side by side, as small as they go at the top of an 800x600 surface.
fn board(zones: &[&str], run: Run, preview: DropPreview) -> Board {
    fresh_layout_runtime();
    telar::focus::clear();
    let items = signal(
        zones
            .iter()
            .map(|names| names.chars().collect::<Vec<char>>())
            .collect::<Vec<_>>(),
    );
    let group = ReorderGroup::new(&DragSession::new(), Some)
        .drop_preview(preview)
        .on_drop(move |from: ZonePlace, place| {
            if let DropPlace::Between(to) = place {
                items.update(|items| {
                    apply_zone_move(items, from, to);
                });
            }
        });
    let (slot, _) = swatch_slot();
    let mut nodes = Vec::new();
    let containers: Vec<Box<dyn LayoutItem>> = (0..zones.len())
        .map(|zone| {
            let build = |rows: Option<VirtualRows<char>>| {
                reorder_zone(
                    ReorderZoneProps::props()
                        .group(group.clone())
                        .zone(zone)
                        .children(looped(items, zone, rows))
                        .orientation(run.axis())
                        .wrap_items(matches!(run, Run::Wrapped))
                        .gap(run.gap())
                        .build(),
                )
            };
            let (held, node) = match run {
                Run::Strip(_) => {
                    let held = build(None).unwrap();
                    let node = held.layout_node();
                    (held, node)
                }
                Run::Wrapped => {
                    let held = build(None).unwrap();
                    let node = held.layout_node();
                    let width = PER_LINE as f32 * (slot.width + GAP) - GAP;
                    let held = Container::new(LayoutStyle::new().width(width), vec![held]).unwrap();
                    (box_item(held), node)
                }
                Run::Virtual => {
                    let mut node = None;
                    let scroll = LayoutScrollArea::new_with(
                        LayoutStyle::new().width(slot.width).height(400.0),
                        |viewport| {
                            let held = build(Some(VirtualRows::measured(viewport, slot.height)))?;
                            node = Some(held.layout_node());
                            Ok(held)
                        },
                    )
                    .unwrap();
                    (box_item(scroll), node.unwrap())
                }
            };
            nodes.push(node);
            held
        })
        .collect();
    let stacked = match run.axis() {
        Axis::Horizontal => LayoutStyle::new().flex_column(),
        Axis::Vertical => LayoutStyle::new().flex_row(),
    };
    let root = Container::new(stacked.gap(24.0).align(AlignItems::START), containers).unwrap();
    let node = root.layout_node();
    let tree = ComponentList::new(box_item(root));
    lay_out(node, 800.0, 600.0);
    let board = Board {
        tree,
        items,
        zones: nodes,
        run,
        pressed: (0.0, 0.0),
    };
    board.shown();
    board
}

impl Board {
    /// Where container `zone` is laid out on the surface.
    fn rect(&self, zone: usize) -> Rect {
        telar::visible_rect(self.zones[zone]).unwrap()
    }

    /// The point `along` of the way through slot `index` of container `zone` along its axis, halfway across it.
    fn slot(&self, zone: usize, index: usize, along: f32) -> (f64, f64) {
        let slot = slot_rect(
            self.rect(zone),
            index,
            self.run.axis(),
            self.run.per_line(),
            self.run.gap(),
            Direction::Ltr,
        );
        let (x, y) = match self.run.axis() {
            Axis::Horizontal => (along, 0.5),
            Axis::Vertical => (0.5, along),
        };
        (
            f64::from(slot.x + slot.width * x),
            f64::from(slot.y + slot.height * y),
        )
    }

    fn shown(&self) -> Shown {
        for _ in 0..4 {
            telar::relayout_if_dirty();
            let _ = self.tree.commands();
        }
        let rects: Vec<Rect> = (0..self.zones.len()).map(|zone| self.rect(zone)).collect();
        shown(
            &self.tree,
            &rects,
            self.run.axis(),
            matches!(self.run, Run::Wrapped),
            self.run.gap(),
            Direction::Ltr,
        )
    }

    fn route(&mut self, event: telar::Event) -> Shown {
        route(&mut self.tree, &event);
        self.shown()
    }

    /// Carries the item in slot `from` of container `zone` through `path`, each point with the slots the containers must show there, and lets go at the last: at every step the item is drawn once, under the pointer, and the containers show one room for it, where the drop then puts it.
    fn carry(&mut self, (zone, from): (usize, usize), path: &[((f64, f64), &[&str])]) {
        let name = self.items.peek()[zone][from];
        let origin = slot_rect(
            self.rect(zone),
            from,
            self.run.axis(),
            self.run.per_line(),
            self.run.gap(),
            Direction::Ltr,
        );
        self.pressed = self.slot(zone, from, 0.5);
        self.route(press(self.pressed.0, self.pressed.1));
        for (at, slots) in path {
            let held = (
                origin.x + (at.0 - self.pressed.0) as f32,
                origin.y + (at.1 - self.pressed.1) as f32,
            );
            assert_eq!(
                self.route(moved(at.0, at.1)),
                Shown {
                    slots: slots.iter().map(|slots| slots.to_string()).collect(),
                    off: vec![(name, held)],
                    repeated: Vec::new(),
                },
                "carrying {name} to {at:?}"
            );
        }
        let (last, _) = path.last().copied().unwrap();
        let before = self.shown();
        assert_eq!(
            self.route(release(last.0, last.1)),
            Shown {
                slots: before.put_down(name),
                off: Vec::new(),
                repeated: Vec::new(),
            },
            "the drop lands in the room"
        );
        let stored: Vec<String> = self
            .items
            .peek()
            .iter()
            .map(|names| names.iter().collect())
            .collect();
        let read: Vec<String> = self
            .shown()
            .slots
            .iter()
            .map(|slots| slots.chars().filter(char::is_ascii_lowercase).collect())
            .collect();
        assert_eq!(read, stored, "the drop is reported as the move it showed");
    }
}

/// From the middle of the first container to the second and back, to each end of both, and out of them all, where the room goes back to the gap the item came out of.
fn across_containers(axis: Axis) {
    let mut board = board(&["abc", "xy"], Run::Strip(axis), DropPreview::Gap);
    let outside = (700.0, 500.0);
    let path: [((f64, f64), &[&str]); 7] = [
        (board.slot(0, 1, 0.75), &["a_c", "xy"]),
        (board.slot(1, 1, 0.25), &["ac", "x_y"]),
        (board.slot(1, 1, 0.75), &["ac", "xy_"]),
        (board.slot(0, 0, 0.25), &["_ac", "xy"]),
        (outside, &["a_c", "xy"]),
        (board.slot(1, 0, 0.25), &["ac", "_xy"]),
        (board.slot(0, 2, 0.75), &["ac_", "xy"]),
    ];
    board.carry((0, 1), &path);
    assert_eq!(board.items.peek(), [vec!['a', 'c', 'b'], vec!['x', 'y']]);

    let path: [((f64, f64), &[&str]); 2] = [
        (board.slot(0, 2, 0.75), &["acb_", "x"]),
        (board.slot(0, 0, 0.25), &["_acb", "x"]),
    ];
    board.carry((1, 1), &path);
}

#[test]
fn rows_close_the_room_in_the_row_the_item_left_and_open_it_in_the_row_it_is_over() {
    across_containers(Axis::Horizontal);
}

#[test]
fn columns_close_the_room_in_the_column_the_item_left_and_open_it_in_the_column_it_is_over() {
    across_containers(Axis::Vertical);
}

#[test]
fn wrapped_rows_move_the_room_from_line_to_line_and_from_container_to_container() {
    let mut board = board(&["abcde", "xy"], Run::Wrapped, DropPreview::Gap);
    let path: [((f64, f64), &[&str]); 5] = [
        (board.slot(0, 4, 0.25), &["acd/_e_", "xy_"]),
        (board.slot(0, 0, 0.25), &["_ac/de_", "xy_"]),
        (board.slot(1, 1, 0.25), &["acd/e__", "x_y"]),
        (board.slot(0, 4, 0.75), &["acd/e__", "xy_"]),
        (board.slot(0, 3, 0.25), &["ac_/de_", "xy_"]),
    ];
    board.carry((0, 1), &path);
    assert_eq!(
        board.items.peek(),
        [vec!['a', 'c', 'b', 'd', 'e'], vec!['x', 'y']]
    );
}

#[test]
fn a_virtual_column_shows_one_copy_and_one_room() {
    let mut board = board(&["abcd", "xy"], Run::Virtual, DropPreview::Gap);
    let path: [((f64, f64), &[&str]); 4] = [
        (board.slot(0, 3, 0.75), &["acd_", "xy"]),
        (board.slot(1, 0, 0.25), &["acd", "_xy"]),
        (board.slot(0, 0, 0.25), &["_acd", "xy"]),
        (board.slot(0, 2, 0.75), &["ac_d", "xy"]),
    ];
    board.carry((0, 1), &path);
    assert_eq!(
        board.items.peek(),
        [vec!['a', 'c', 'b', 'd'], vec!['x', 'y']]
    );
}

#[test]
fn with_reduced_motion_the_containers_show_the_same_one_copy_and_one_room() {
    telar::set_reduced_motion_override(Some(true));
    across_containers(Axis::Horizontal);
    telar::set_reduced_motion_override(None);
}

#[test]
fn with_a_line_nothing_moves_and_the_item_stays_where_it_is() {
    let mut board = board(
        &["abc", "xy"],
        Run::Strip(Axis::Horizontal),
        DropPreview::Line,
    );
    let from = board.slot(0, 1, 0.5);
    board.route(press(from.0, from.1));
    for at in [
        board.slot(1, 1, 0.25),
        board.slot(0, 0, 0.25),
        (700.0, 500.0),
    ] {
        assert_eq!(
            board.route(moved(at.0, at.1)),
            Shown {
                slots: vec!["abc".into(), "xy".into()],
                off: Vec::new(),
                repeated: Vec::new(),
            }
        );
    }
    let at = board.slot(1, 1, 0.25);
    board.route(moved(at.0, at.1));
    assert_eq!(board.route(release(at.0, at.1)).slots, ["ac", "xby"]);
}

#[test]
fn a_keyboard_step_across_containers_moves_the_item_without_lifting_it() {
    let mut board = board(
        &["abc", "xy"],
        Run::Strip(Axis::Horizontal),
        DropPreview::Gap,
    );
    let at = board.slot(0, 2, 0.5);
    board.route(press(at.0, at.1));
    board.route(release(at.0, at.1));
    route(
        &mut board.tree,
        &key_with(telar::Key::Named(NamedKey::ArrowRight), hold(false, true)),
    );
    hold(false, false);
    telar::testing::advance_time(std::time::Duration::from_millis(16));
    assert_eq!(
        board.shown(),
        Shown {
            slots: vec!["ab".into(), "cxy".into()],
            off: Vec::new(),
            repeated: Vec::new(),
        }
    );
}
