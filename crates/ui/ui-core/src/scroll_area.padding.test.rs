use geometry_core::Rect;
use i18n_core::Direction;
use layout_core::{AlignItems, AvailableSpace, LayoutStyle, NodeId};
use platform_core::{Event, Key, ModifiersState, NamedKey, PointerButton, PointerSource};

use super::*;
use crate::container::Container;
use crate::context::{
    compute_layout, relayout_if_dirty, reset_layout_runtime, set_direction, set_layout_style,
};
use crate::input_region::visible_rect;
use crate::layout_item::{LayoutItem, box_item};

const VIEW: (f32, f32) = (300.0, 200.0);
const TOP: f32 = 10.0;
const RIGHT: f32 = 20.0;
const BOTTOM: f32 = 30.0;
const LEFT: f32 = 40.0;

fn padded() -> LayoutStyle {
    LayoutStyle::new()
        .width(VIEW.0)
        .height(VIEW.1)
        .pad_top(TOP)
        .pad_right(RIGHT)
        .pad_bottom(BOTTOM)
        .pad_left(LEFT)
}

fn boxes(count: usize, size: (f32, f32)) -> (Vec<Box<dyn LayoutItem>>, Vec<NodeId>) {
    let boxes: Vec<Box<dyn LayoutItem>> = (0..count)
        .map(|_| {
            box_item(
                Container::new(
                    LayoutStyle::new().width(size.0).height(size.1).shrink(0.0),
                    vec![],
                )
                .unwrap(),
            )
        })
        .collect();
    let nodes = boxes.iter().map(|item| item.layout_node()).collect();
    (boxes, nodes)
}

struct Scrolled {
    tree: ui_tree::ComponentList,
    viewport: ScrollViewport,
    items: Vec<NodeId>,
}

impl Scrolled {
    fn new(style: LayoutStyle, held: LayoutStyle, count: usize, size: (f32, f32)) -> Self {
        focus::clear();
        let (boxes, items) = boxes(count, size);
        let mut viewport = None;
        let area = LayoutScrollArea::new_with(style, |handed| {
            viewport = Some(handed);
            Ok(box_item(Container::new(held, boxes).unwrap()))
        })
        .unwrap();
        compute_layout(
            area.layout_node(),
            AvailableSpace::Definite(VIEW.0),
            AvailableSpace::Definite(VIEW.1),
        )
        .unwrap();
        relayout_if_dirty();
        Self {
            tree: ui_tree::ComponentList::new(area),
            viewport: viewport.unwrap(),
            items,
        }
    }

    /// Ten boxes, 100 by 100, down a padded view.
    fn column(style: LayoutStyle) -> Self {
        reset_layout_runtime();
        Self::new(style, LayoutStyle::new().flex_column(), 10, (100.0, 100.0))
    }

    fn row(style: LayoutStyle, direction: Direction) -> Self {
        reset_layout_runtime();
        set_direction(direction);
        Self::new(style, LayoutStyle::new().flex_row(), 10, (100.0, 40.0))
    }

    fn shown(&self, at: usize) -> Rect {
        visible_rect(self.items[at]).expect("laid out")
    }
}

#[test]
fn the_content_starts_inside_the_padding_and_ends_inside_it() {
    let list = Scrolled::column(padded());
    let first = list.shown(0);
    assert_eq!((first.x, first.y), (LEFT, TOP));
    list.viewport.scroll_to_end();
    let last = list.shown(9);
    assert_eq!(last.y + last.height, VIEW.1 - BOTTOM);
}

#[test]
fn a_line_ends_inside_the_padding_of_the_side_it_runs_to() {
    let row = Scrolled::row(padded(), Direction::Ltr);
    assert_eq!(row.shown(0).x, LEFT);
    row.viewport.scroll_to(LEFT + 1000.0 + RIGHT - VIEW.0, 0.0);
    relayout_if_dirty();
    let last = row.shown(9);
    assert_eq!(last.x + last.width, VIEW.0 - RIGHT);
}

#[test]
fn a_line_read_right_to_left_keeps_the_padding_of_both_sides() {
    let row = Scrolled::row(padded(), Direction::Rtl);
    let first = row.shown(0);
    assert_eq!(first.x + first.width, VIEW.0 - RIGHT);
    row.viewport
        .scroll_to(-(LEFT + 1000.0 + RIGHT - VIEW.0), 0.0);
    relayout_if_dirty();
    assert_eq!(row.shown(9).x, LEFT);
}

#[test]
fn the_end_key_reaches_the_padding_below_the_last_box() {
    let mut list = Scrolled::column(padded());
    let press = |x: f64, y: f64| Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    };
    list.tree.on_event(&press(100.0, 100.0));
    list.tree.on_event(&Event::KeyPressed {
        key: Key::Named(NamedKey::End),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });
    let last = list.shown(9);
    assert_eq!(last.y + last.height, VIEW.1 - BOTTOM);
}

#[test]
fn content_that_the_padding_leaves_too_little_room_for_scrolls() {
    reset_layout_runtime();
    let held = LayoutStyle::new().flex_column();
    let padded = Scrolled::new(padded(), held, 1, (100.0, 180.0));
    assert_eq!(
        padded.viewport.max_offset_y(),
        Some(TOP + 180.0 + BOTTOM - VIEW.1)
    );
}

#[test]
fn a_reveal_takes_a_box_to_the_edge_of_the_view_and_no_further() {
    let list = Scrolled::column(padded());
    list.viewport.reveal_at_start(list.items[5]);
    assert_eq!(
        list.shown(5).y,
        0.0,
        "the padding scrolled away with the start"
    );
    list.viewport.reveal(list.items[9], 0.0);
    let last = list.shown(9);
    assert_eq!(last.y + last.height, VIEW.1);
    list.viewport.scroll_to_top();
    assert_eq!(list.shown(0).y, TOP);
}

#[test]
fn a_view_snaps_to_its_boxes_where_the_padding_puts_them() {
    reset_layout_runtime();
    let (boxes, items) = boxes(10, (100.0, 100.0));
    let content = Container::new(LayoutStyle::new().flex_column(), boxes).unwrap();
    let area = LayoutScrollArea::new(padded(), box_item(content))
        .unwrap()
        .snap(crate::Snap::new(
            crate::Axis::Vertical,
            geometry_core::Align::Start,
        ));
    let viewport = area.viewport.clone();
    compute_layout(
        area.layout_node(),
        AvailableSpace::Definite(VIEW.0),
        AvailableSpace::Definite(VIEW.1),
    )
    .unwrap();
    relayout_if_dirty();
    motion_core::set_scale(0.0);
    viewport.snap_to(4);
    motion_core::set_scale(1.0);
    assert_eq!(visible_rect(items[4]).unwrap().y, 0.0);
}

#[test]
fn a_scroll_sized_by_its_content_leaves_room_for_the_padding_and_scrolls_nowhere() {
    reset_layout_runtime();
    let (boxes, items) = boxes(1, (100.0, 50.0));
    let content = Container::new(LayoutStyle::new().flex_column(), boxes).unwrap();
    let mut viewport = None;
    let area = LayoutScrollArea::new_with(LayoutStyle::new().pad(12.0), |handed| {
        viewport = Some(handed);
        Ok(box_item(content))
    })
    .unwrap();
    let parent = Container::new(
        LayoutStyle::new().flex_row().align(AlignItems::START),
        vec![box_item(area)],
    )
    .unwrap();
    compute_layout(
        parent.layout_node(),
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();
    let viewport = viewport.unwrap();
    assert_eq!(
        viewport.rect().get(),
        Rect::new(0.0, 0.0, 100.0 + 24.0, 50.0 + 24.0)
    );
    assert_eq!(
        visible_rect(items[0]).unwrap(),
        Rect::new(12.0, 12.0, 100.0, 50.0)
    );
    assert_eq!(viewport.max_offset_y(), Some(0.0));
}

#[test]
fn content_taller_by_the_pixel_a_view_can_lose_to_it_scrolls_nowhere_and_by_two_it_does() {
    let furthest = |over: f32| {
        let view = LayoutStyle::new().width(VIEW.0).height(VIEW.1);
        let held = LayoutStyle::new().flex_column();
        let list = Scrolled::new(view, held, 1, (100.0, VIEW.1 + over));
        list.viewport.scroll_to_end();
        assert_eq!(
            Some(list.viewport.peek_offset().1),
            list.viewport.max_offset_y(),
            "the end is where the view goes no further"
        );
        list.viewport.max_offset_y()
    };
    assert_eq!(furthest(1.0), Some(0.0));
    assert_eq!(furthest(2.0), Some(2.0));
}

#[test]
fn a_padding_that_changes_moves_the_content_and_how_far_it_scrolls() {
    let list = Scrolled::column(padded());
    let before = list.viewport.max_offset_y().unwrap();
    set_layout_style(list.viewport.area(), padded().pad_bottom(BOTTOM + 50.0));
    relayout_if_dirty();
    assert_eq!(
        list.viewport.max_offset_y(),
        Some(before + 50.0),
        "a padding below the content moves nothing in it, and is still scrolled to"
    );
    set_layout_style(list.viewport.area(), padded().pad_top(TOP + 7.0));
    relayout_if_dirty();
    assert_eq!(list.shown(0).y, TOP + 7.0);
}
