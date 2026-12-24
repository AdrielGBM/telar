use geometry_core::Size;
use layout_core::{LayoutError, LayoutStyle};
use platform_core::{PointerButton, PointerSource, ScrollDelta};
use renderer_core::RectStyle;

use super::*;
use crate::{
    CloseRequest, Container, LayoutItem, LayoutScrollArea, NestedCanvas, Overlay, PressAway,
    StyledContainer, SurfaceEnv, box_item, visible_rect,
};

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle::new().width(width).height(height)
}

fn shape(style: LayoutStyle) -> StyledContainer {
    StyledContainer::new(style, |_| RectStyle::default(), Vec::new()).unwrap()
}

/// A canvas of 100×100 holding what `page` makes, and the box of it a test points at.
fn canvas(
    page: impl FnOnce() -> Result<(NodeId, Vec<Box<dyn LayoutItem>>), LayoutError>,
) -> (NestedCanvas, NodeId) {
    let mut target = None;
    let size = Size::new(100.0, 100.0);
    let canvas = NestedCanvas::new_in(size, &SurfaceEnv::default(), || {
        let (node, items) = page()?;
        target = Some(node);
        Ok(box_item(Container::new(
            sized(100.0, 100.0).flex_column(),
            items,
        )?))
    })
    .unwrap();
    canvas.resize(size);
    canvas.relayout_if_dirty();
    (canvas, target.unwrap())
}

fn place(canvas: &NestedCanvas, node: NodeId) -> Place {
    canvas.with_entered(|| Place::of(Some(node), visible_rect(node).unwrap()))
}

fn at(event: TracedEvent, x: f64, y: f64) -> Event {
    let source = PointerSource::Mouse;
    match event {
        TracedEvent::Move => Event::PointerMoved { x, y, source },
        TracedEvent::Press => Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source,
            count: None,
        },
        TracedEvent::Wheel => Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -10.0 },
            x,
            y,
            delivery: platform_core::Delivery::Direct,
        },
    }
}

/// Which box takes `event` at the middle of `target`, if another does.
fn taken(canvas: &NestedCanvas, target: NodeId, event: TracedEvent) -> Option<NodeId> {
    let place = place(canvas, target);
    let shown = place.in_view.expect("it shows");
    let (x, y) = (shown.x + shown.width / 2.0, shown.y + shown.height / 2.0);
    let event_there = at(event, x.into(), y.into());
    let (_, trace) = trace_pointer(event, || canvas.dispatch_own(&event_there));
    trace.taker(&place).map(|taker| taker.around[0].1)
}

const EVENTS: [TracedEvent; 3] = [TracedEvent::Move, TracedEvent::Press, TracedEvent::Wheel];

#[test]
fn an_event_lands_on_the_box_it_is_over_and_on_whatever_is_in_it() {
    let (canvas, outer) = canvas(|| {
        let inner = shape(sized(40.0, 40.0)).on_press(|_| {});
        let outer = Container::new(sized(40.0, 40.0), vec![box_item(inner)])?;
        Ok((outer.layout_node(), vec![box_item(outer)]))
    });
    for event in EVENTS {
        assert_eq!(taken(&canvas, outer, event), None, "{event:?}");
    }
}

#[test]
fn a_box_drawn_over_another_takes_what_is_done_there_unless_it_lets_the_pointer_through() {
    let covered_by = |cover: fn(StyledContainer) -> StyledContainer| {
        let mut over = None;
        let (canvas, under) = canvas(|| {
            let under = shape(sized(40.0, 40.0)).on_press(|_| {});
            let cover = cover(shape(LayoutStyle::new().absolute_fill()));
            over = Some(cover.layout_node());
            Ok((under.layout_node(), vec![box_item(under), box_item(cover)]))
        });
        EVENTS.map(|event| taken(&canvas, under, event).map(|taker| Some(taker) == over))
    };
    assert_eq!(covered_by(|cover| cover), [Some(true); 3]);
    assert_eq!(covered_by(|cover| cover.input_transparent()), [None; 3]);
}

#[test]
fn an_overlay_takes_what_lands_on_its_boxes_and_one_clicked_through_takes_nothing() {
    let under_overlay = |overlay: fn(LayoutStyle) -> Result<Overlay, LayoutError>| {
        let (canvas, under) = canvas(|| {
            let under = shape(sized(40.0, 40.0)).on_press(|_| {});
            Ok((
                under.layout_node(),
                vec![box_item(under), box_item(overlay(sized(100.0, 100.0))?)],
            ))
        });
        EVENTS.map(|event| taken(&canvas, under, event).is_some())
    };
    assert_eq!(under_overlay(|_| panel()), [true; 3]);
    assert_eq!(
        under_overlay(|style| Overlay::click_through(style, || Ok(Vec::new()))),
        [false; 3]
    );
}

/// A panel of 60×60 over the start of the surface.
fn panel() -> Result<Overlay, LayoutError> {
    Overlay::disclosed(
        sized(100.0, 100.0),
        |_: CloseRequest| {},
        PressAway::DismissesOnPress,
        || Ok(vec![box_item(shape(sized(60.0, 60.0)))]),
    )
}

#[test]
fn a_panel_declared_inside_a_box_and_drawn_over_it_takes_what_lands_there() {
    let (canvas, opener) = canvas(|| {
        let opener = StyledContainer::new(
            sized(40.0, 40.0),
            |_| RectStyle::default(),
            vec![box_item(panel()?)],
        )?
        .on_press(|_| {});
        Ok((opener.layout_node(), vec![box_item(opener)]))
    });
    for event in EVENTS {
        assert!(taken(&canvas, opener, event).is_some(), "{event:?}");
    }
}

#[test]
fn what_shows_of_a_box_is_what_no_scroll_around_it_cuts_away() {
    let (canvas, target) = canvas(|| {
        let first = shape(sized(40.0, 40.0));
        let second = shape(sized(40.0, 40.0));
        let node = second.layout_node();
        let rows = Container::new(
            LayoutStyle::new().flex_column(),
            vec![box_item(first), box_item(second)],
        )?;
        let list = LayoutScrollArea::new(sized(40.0, 50.0), box_item(rows))?;
        Ok((node, vec![box_item(list)]))
    });
    assert_eq!(
        place(&canvas, target).in_view,
        Some(Rect::new(0.0, 40.0, 40.0, 10.0))
    );
    canvas.dispatch_own(&at(TracedEvent::Wheel, 10.0, 10.0));
    canvas.relayout_if_dirty();
    assert_eq!(
        place(&canvas, target).in_view,
        Some(Rect::new(0.0, 30.0, 40.0, 20.0))
    );
}
