use super::tests::{make_scroll_area, make_scroll_area_wide};
use super::*;
use crate::OwnedBuild;
use crate::canvas::Canvas;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::test_support::tick_at;
use layout_core::AvailableSpace;
use platform_core::{PointerButton, PointerSource};

pub(super) fn press(x: f32, y: f32) -> Event {
    Event::PointerPressed {
        x: x as f64,
        y: y as f64,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

pub(super) fn moved(x: f32, y: f32) -> Event {
    Event::PointerMoved {
        x: x as f64,
        y: y as f64,
        source: PointerSource::Mouse,
    }
}

fn released(x: f32, y: f32) -> Event {
    Event::PointerReleased {
        x: x as f64,
        y: y as f64,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

// Viewport 400x300 over content 400x1000: a 90px thumb with 210px of travel over 700px of scroll.
fn tall() -> (ScrollArea, OwnedBuild) {
    make_scroll_area()
}

/// The content moves by its own range, not by the distance the thumb was dragged.
#[test]
fn dragging_the_thumb_moves_the_content_in_proportion() {
    let (mut sa, _built) = tall();
    sa.on_event(&moved(396.0, 45.0));
    assert_eq!(sa.on_event(&press(396.0, 45.0)), EventResult::Handled);
    sa.on_event(&moved(396.0, 150.0));
    assert_eq!(
        sa.core.scroll_y.get(),
        350.0,
        "half the travel, half the range"
    );
    sa.on_event(&moved(396.0, 400.0));
    assert_eq!(sa.core.scroll_y.get(), 700.0, "and it stops at the end");
}

#[test]
fn the_thumb_is_grabbed_where_it_was_taken_hold_of() {
    let (mut sa, _built) = tall();
    // Held near its lower edge: the thumb must not jump so its top lands under the pointer.
    sa.on_event(&moved(396.0, 80.0));
    sa.on_event(&press(396.0, 80.0));
    sa.on_event(&moved(396.0, 80.0));
    assert_eq!(sa.core.scroll_y.get(), 0.0, "no jump on the first move");
}

#[test]
fn a_press_on_the_track_pages_toward_it() {
    let (mut sa, _built) = tall();
    sa.on_event(&moved(396.0, 200.0));
    sa.on_event(&press(396.0, 200.0));
    assert_eq!(sa.core.scroll_y.get(), 300.0, "one viewport down");
    sa.on_event(&released(396.0, 200.0));
    sa.on_event(&moved(396.0, 5.0));
    sa.on_event(&press(396.0, 5.0));
    assert_eq!(sa.core.scroll_y.get(), 0.0, "and back up again");
}

#[test]
fn letting_go_ends_the_drag() {
    let (mut sa, _built) = tall();
    sa.on_event(&moved(396.0, 45.0));
    sa.on_event(&press(396.0, 45.0));
    sa.on_event(&moved(396.0, 150.0));
    sa.on_event(&released(396.0, 150.0));
    let settled = sa.core.scroll_y.get();
    sa.on_event(&moved(396.0, 250.0));
    assert_eq!(sa.core.scroll_y.get(), settled, "the pointer is free again");
}

/// The bar is a strip at the edge; a press anywhere else is the content's.
#[test]
fn a_press_beside_the_bar_is_not_a_grab() {
    let (mut sa, _built) = tall();
    sa.on_event(&press(100.0, 45.0));
    sa.on_event(&moved(100.0, 250.0));
    assert_eq!(sa.core.scroll_y.get(), 0.0);
}

#[test]
fn there_is_nothing_to_grab_when_the_content_fits() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(400.0).height(120.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let node = content.layout_node();
    let mut sa = ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content));
    compute_layout(
        node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert_ne!(
        sa.on_event(&press(396.0, 45.0)),
        EventResult::Handled,
        "no bar is drawn, so nothing there answers a press"
    );
}

#[test]
fn content_a_fraction_wider_than_its_snapped_viewport_does_not_scroll() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(400.6).height(120.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let node = content.layout_node();
    let mut sa = ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content));
    compute_layout(
        node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    sa.on_event(&Event::Scrolled {
        delta: ScrollDelta::Pixels { x: -40.0, y: 0.0 },
        x: 200.0,
        y: 150.0,
        delivery: Delivery::Direct,
    });
    assert_eq!(
        sa.core.scroll_x.get(),
        0.0,
        "the wheel has nowhere to take it"
    );
    sa.on_event(&moved(200.0, 296.0));
    assert_ne!(
        sa.on_event(&press(200.0, 296.0)),
        EventResult::Handled,
        "no bar is drawn, so nothing there answers a press"
    );
}

/// Viewport 400x300 over content 1000x300: a 160px thumb with 240px of travel over 600px of scroll.
#[test]
fn the_horizontal_bar_drags_the_same_way() {
    let (mut sa, _built) = make_scroll_area_wide();
    sa.on_event(&moved(80.0, 296.0));
    assert_eq!(sa.on_event(&press(80.0, 296.0)), EventResult::Handled);
    sa.on_event(&moved(200.0, 296.0));
    assert_eq!(sa.core.scroll_x.get(), 300.0);
}

/// A window losing focus never sends the release of what was held, so a pointer that comes back with nothing held moves nothing.
#[test]
fn a_bar_is_let_go_of_as_the_window_loses_focus() {
    let (mut sa, _built) = make_scroll_area_wide();
    sa.on_event(&moved(80.0, 296.0));
    sa.on_event(&press(80.0, 296.0));
    sa.on_event(&Event::FocusChanged { is_focused: false });
    sa.on_event(&moved(200.0, 296.0));
    assert_eq!(sa.core.scroll_x.get(), 0.0);
}

/// How far a view `view` long goes over content `content` long, from its start.
fn along(view: f32, content: f32) -> Travel {
    Travel::of(view, 0.0, content, false)
}

/// On a surface drawn in whole cells a thumb is whole cells long and starts on one, wherever the scroll has taken it: a fractional thumb is drawn one cell longer at some offsets than at others.
#[test]
fn on_a_cell_grid_the_thumb_is_whole_cells_wherever_it_is() {
    let grid = geometry_core::LayoutGrid::new(8.0, 16.0).expect("a positive, finite step");
    for scroll in [0.0, 5.0, 8.0, 13.0, 16.0] {
        let thumb = Thumb::of(
            Axis::Vertical,
            grid,
            0.0,
            896.0,
            912.0,
            along(896.0, 912.0),
            scroll,
        )
        .unwrap();
        assert_eq!(thumb.length % 16.0, 0.0, "{} long", thumb.length);
        assert_eq!(thumb.start % 16.0, 0.0, "at {}", thumb.start);
    }
    let thumb = Thumb::of(
        Axis::Horizontal,
        grid,
        0.0,
        300.0,
        1000.0,
        along(300.0, 1000.0),
        0.0,
    )
    .unwrap();
    assert_eq!(thumb.length % 8.0, 0.0, "{} wide", thumb.length);
    let unit = Thumb::of(
        Axis::Vertical,
        geometry_core::LayoutGrid::UNIT,
        0.0,
        300.0,
        1000.0,
        along(300.0, 1000.0),
        0.0,
    )
    .unwrap();
    assert_eq!(
        unit.length, 90.0,
        "a surface that does not quantize keeps the exact length"
    );
}

#[derive(Clone)]
struct Silent;
impl theme_core::ThemeTokens for Silent {}

#[derive(Clone)]
struct Chunky;
impl theme_core::ThemeTokens for Chunky {
    fn scrollbar_width(&self) -> f32 {
        12.0
    }
}

fn thumb_rect(view: RenderNode) -> (f32, BorderRadius) {
    let RenderNode::Group { children, .. } = view else {
        panic!("expected Group");
    };
    match &children[1] {
        RenderNode::Primitive(renderer_core::DrawCommand::Rect { rect, style }) => {
            (rect.width, style.radius)
        }
        _ => panic!("expected the thumb"),
    }
}

#[test]
fn default_style_follows_the_theme_after_construction() {
    theme_core::set_theme(Silent);
    let (sa, _built) = tall();
    sa.core.bars_up();
    assert_eq!(thumb_rect(sa.view()), (6.0, BorderRadius::all(3.0)));

    theme_core::set_theme(Chunky);
    assert_eq!(thumb_rect(sa.view()), (10.0, BorderRadius::all(5.0)));

    theme_core::set_theme(Silent);
}

fn settle_fade() {
    let now = reactive_core::thread_clock_now();
    tick_at(now);
    tick_at(now + BARS_FADE * 2);
}

fn idle() {
    reactive_core::advance_clock(BARS_IDLE);
    reactive_core::fire_timers();
    settle_fade();
}

fn bars_drawn(sa: &ScrollArea) -> bool {
    let RenderNode::Group { children, .. } = sa.view() else {
        panic!("expected Group");
    };
    !matches!(&children[1], RenderNode::Empty)
}

#[test]
fn the_bars_come_up_as_the_area_opens_and_keep_out_of_the_way_until_the_content_moves() {
    reactive_core::reset_timers();
    let (mut sa, _built) = tall();
    settle_fade();
    assert!(bars_drawn(&sa), "opening shows how far the content goes");
    idle();
    assert!(
        !bars_drawn(&sa),
        "at rest, nothing is drawn over the content"
    );

    sa.on_event(&Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -40.0 },
        x: 200.0,
        y: 150.0,
        delivery: Delivery::Direct,
    });
    settle_fade();
    assert!(bars_drawn(&sa), "moving the content brings them up");

    idle();
    assert!(!bars_drawn(&sa), "and they fade once it has rested");
}

#[test]
fn the_bars_stay_up_while_the_pointer_is_on_their_lane() {
    reactive_core::reset_timers();
    let (mut sa, _built) = tall();
    sa.on_event(&moved(396.0, 150.0));
    settle_fade();
    assert!(
        bars_drawn(&sa),
        "the lane brings them up, so a bar can be found"
    );
    idle();
    assert!(
        bars_drawn(&sa),
        "and keeps them up however long the pointer rests there"
    );

    sa.on_event(&moved(200.0, 150.0));
    idle();
    assert!(!bars_drawn(&sa), "leaving the lane lets them fade");
}

#[test]
fn a_held_bar_stays_up() {
    reactive_core::reset_timers();
    let (mut sa, _built) = tall();
    sa.on_event(&moved(396.0, 45.0));
    sa.on_event(&press(396.0, 45.0));
    sa.on_event(&moved(200.0, 150.0));
    idle();
    assert!(
        bars_drawn(&sa),
        "dragged off its lane, the bar still in hand stays"
    );
    sa.on_event(&released(200.0, 150.0));
    idle();
    assert!(!bars_drawn(&sa));
}

/// A finger has no hover to bring a hidden bar up first, so a tap at the content's edge is the content's, not a page down it never saw coming.
#[test]
fn a_press_on_a_hidden_bar_s_lane_is_the_content_s() {
    reactive_core::reset_timers();
    let (mut sa, _built) = tall();
    idle();
    assert_ne!(sa.on_event(&press(396.0, 200.0)), EventResult::Handled);
    assert_eq!(sa.core.scroll_y.get(), 0.0, "nothing paged");
}

/// Only an area asked to turns a vertical wheel sideways: by default a block that only scrolls sideways leaves that turn to the page around it.
#[test]
fn a_sideways_area_takes_a_vertical_wheel_sideways_only_when_asked() {
    let wheel = Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -40.0 },
        x: 200.0,
        y: 150.0,
        delivery: Delivery::Direct,
    };
    let (mut sa, _built) = make_scroll_area_wide();
    assert_ne!(sa.on_event(&wheel), EventResult::Handled);
    assert_eq!(sa.core.scroll_x.get(), 0.0);

    sa.core.wheel_scrolls_sideways = true;
    assert_eq!(sa.on_event(&wheel), EventResult::Handled);
    assert_eq!(sa.core.scroll_x.get(), 40.0);
}

/// A reserving area 400 wide and 300 tall over a column of `rows` rows 40 tall, laid out until it settles, with the column's box.
fn reserving(rows: usize) -> (LayoutScrollArea, ReadSignal<Rect>, OwnedBuild) {
    use crate::Container;
    use crate::context::{layout_signal, relayout_if_dirty};
    reset_layout_runtime();
    let ((sa, column_box), built) = OwnedBuild::run(|| {
        let rows = (0..rows)
            .map(|_| {
                Box::new(
                    Canvas::new(LayoutStyle::new().height(40.0), |_| RenderNode::Empty).unwrap(),
                ) as Box<dyn LayoutItem>
            })
            .collect();
        let column = Container::new(LayoutStyle::column(), rows).unwrap();
        let column_box = layout_signal(column.layout_node()).unwrap();
        let sa = LayoutScrollArea::new(
            LayoutStyle::new().width(400.0).height(300.0),
            Box::new(column),
        )
        .unwrap()
        .reserve_bar();
        (sa, column_box)
    });
    compute_layout(
        sa.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();
    relayout_if_dirty();
    (sa, column_box, built)
}

fn reserving_bars_drawn(sa: &LayoutScrollArea) -> bool {
    let RenderNode::Group { children, .. } = sa.core.drawn(sa.leaf.rect.get(), None).0 else {
        panic!("expected Group");
    };
    !matches!(&children[1], RenderNode::Empty)
}

#[test]
fn a_reserved_bar_takes_its_width_from_the_content_only_while_there_is_more_than_shows() {
    let (_short, column, built) = reserving(3);
    assert_eq!(column.get().width, 400.0, "what fits keeps the whole width");
    drop(built);

    let (_tall, column, _built) = reserving(30);
    assert_eq!(
        column.get().width,
        400.0 - ScrollbarStyle::default().width,
        "what runs past the end leaves the bar its lane"
    );
}

#[test]
fn a_reserved_bar_stays_up_at_rest() {
    reactive_core::reset_timers();
    let (sa, _, _built) = reserving(30);
    idle();
    assert!(reserving_bars_drawn(&sa));
}

#[test]
fn an_area_with_bars_hidden_draws_none_and_a_press_on_their_lane_is_the_content_s() {
    let bars_drawn = |sa: &ScrollArea| match sa.view() {
        RenderNode::Group { children, .. } => children
            .get(1)
            .is_some_and(|bars| !matches!(bars, RenderNode::Empty)),
        _ => false,
    };
    reactive_core::reset_timers();
    let (mut sa, _built) = tall();
    sa.core.bars_hidden = true;
    settle_fade();
    assert!(
        !bars_drawn(&sa),
        "nothing is drawn over the content as it opens"
    );

    sa.on_event(&Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -40.0 },
        x: 200.0,
        y: 150.0,
        delivery: Delivery::Direct,
    });
    settle_fade();
    assert!(!bars_drawn(&sa), "nor as the content moves");
    assert_eq!(sa.core.scroll_y.get(), 40.0, "which the wheel still moves");

    sa.on_event(&moved(396.0, 45.0));
    sa.on_event(&press(396.0, 45.0));
    sa.on_event(&moved(396.0, 150.0));
    assert_eq!(
        sa.core.scroll_y.get(),
        40.0,
        "and a press where a bar would stand grabs nothing"
    );
}
