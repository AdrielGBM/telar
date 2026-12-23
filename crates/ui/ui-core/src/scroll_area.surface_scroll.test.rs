use super::scrollbar_tests::{moved, press};
use super::tests::make_scroll_area;
use super::*;

/// Turns element capture on for one test and puts it back, so a test that panics does not leave every later one running as a document backend.
struct AsADocument(bool);

impl AsADocument {
    fn new() -> Self {
        Self(ui_tree::set_element_capture(true))
    }
}

impl Drop for AsADocument {
    fn drop(&mut self) {
        ui_tree::set_element_capture(self.0);
    }
}

/// The whole of the bug: the drag was refused outright where the surface owns the offset, because moving the signal alone would be overruled by the next offset the surface reported. It is a request now.
#[test]
fn the_thumb_can_be_dragged_and_asks_the_surface_to_move() {
    let _document = AsADocument::new();
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&moved(396.0, 45.0));
    assert_eq!(
        sa.on_event(&press(396.0, 45.0)),
        EventResult::Handled,
        "the press lands on the thumb rather than falling through to the content"
    );
    sa.on_event(&moved(396.0, 150.0));
    assert_eq!(
        sa.core.scroll_y.get(),
        350.0,
        "half the travel, half the range"
    );
    assert_eq!(
        sa.core.commanded.get(),
        Some(renderer_core::ScrollTo::at(0.0, 350.0)),
        "and the surface is asked to put the content there"
    );
}

/// A request stands until the surface says where the box went. The area is drawn again before a frame ships whenever the layout moves under it — a row typed into a text area at the bottom of the view does both — and a request taken by the first drawing never reached the surface: the view stayed where it was and the caret went on below it.
#[test]
fn a_request_stands_until_the_surface_says_where_the_box_went() {
    use crate::canvas::Canvas;
    use crate::context::{compute_layout, new_container, reset_layout_runtime};
    use layout_core::AvailableSpace;

    let _document = AsADocument::new();
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(400.0).height(1000.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let sa = LayoutScrollArea::new(
        LayoutStyle::new().width(400.0).height(300.0),
        Box::new(content),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(300.0),
        &[sa.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();

    let asked = |sa: &LayoutScrollArea| match sa.view() {
        RenderNode::Element { element, .. } => element.scroll_to,
        _ => panic!("a document backend gets an element"),
    };
    let mut sa = sa;
    sa.core.command(0.0, 350.0);
    assert_eq!(
        asked(&sa),
        Some(renderer_core::ScrollTo::at(0.0, 350.0)),
        "the frame carries the request"
    );
    assert_eq!(
        asked(&sa),
        Some(renderer_core::ScrollTo::at(0.0, 350.0)),
        "and so does a drawing made again before the frame ships"
    );
    sa.core.follow(0.0, 350.0);
    assert_eq!(asked(&sa), None, "until the surface says the box is there");

    sa.core.command(0.0, 600.0);
    let taller = LayoutStyle::new().width(400.0).height(900.0);
    crate::context::set_layout_style(sa.layout_node(), taller.clone()).unwrap();
    crate::context::set_layout_style(root, taller.flex_column()).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(900.0),
    )
    .unwrap();
    reactive_core::batch(|| {});
    assert_eq!(
        asked(&sa),
        Some(renderer_core::ScrollTo::at(0.0, 100.0)),
        "a view grown past the request asks for no more than the end, as the offset it clamps does"
    );
}

/// Where the content already is beats where this widget was about to ask for it: a fling is an offset reported a frame late, and answering it with a stale request stops it dead.
#[test]
fn a_scroll_the_surface_reports_drops_the_request_still_pending() {
    let _document = AsADocument::new();
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&moved(396.0, 45.0));
    sa.on_event(&press(396.0, 45.0));
    sa.on_event(&moved(396.0, 150.0));
    sa.core.follow(0.0, 120.0);
    assert_eq!(sa.core.commanded.get(), None);
    assert_eq!(sa.core.scroll_y.get(), 120.0);
}

/// A target that draws the content at the offset needs no request at all — there the signal *is* where the content is, and a backend asked to scroll a box it does not have would be answering nothing.
#[test]
fn a_target_that_draws_the_offset_asks_for_nothing() {
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&moved(396.0, 45.0));
    sa.on_event(&press(396.0, 45.0));
    sa.on_event(&moved(396.0, 150.0));
    assert_eq!(sa.core.scroll_y.get(), 350.0);
    assert_eq!(sa.core.commanded.get(), None);
}

/// The page's own scroll comes with the page's own bar, so the primary scroll on a surface that holds the content draws none of Telar's and leaves a press where the bar would be to the content.
#[test]
fn the_primary_scroll_leaves_the_bar_to_the_surface() {
    let _document = AsADocument::new();
    let (mut sa, _built) = make_scroll_area();
    sa.core.primary = true;
    assert!(matches!(sa.view(), RenderNode::Clip { .. }));
    assert!(!sa.core.draws_bars());
    assert!(
        !sa.core
            .grab_bar(Rect::new(0.0, 0.0, 400.0, 300.0), 396.0, 45.0)
    );
}

#[test]
fn the_primary_scroll_keeps_its_bar_where_the_content_is_drawn_at_the_offset() {
    let (mut sa, _built) = make_scroll_area();
    sa.core.primary = true;
    assert!(sa.core.draws_bars());
}

/// A scroll area 400×300 over content 1000 tall, laid out at the root, and its offset as the content built inside it reads it.
fn laid_out_area() -> (LayoutScrollArea, ReadSignal<f32>) {
    use crate::canvas::Canvas;
    use crate::context::{compute_layout, new_container, reset_layout_runtime};
    use layout_core::AvailableSpace;

    reset_layout_runtime();
    let handed = Rc::new(std::cell::Cell::new(None));
    let kept = handed.clone();
    let sa = LayoutScrollArea::new_with(
        LayoutStyle::new().width(400.0).height(300.0),
        move |viewport| {
            kept.set(Some(viewport.offset().1));
            let content = Canvas::new(LayoutStyle::new().width(400.0).height(1000.0), |_| {
                RenderNode::Empty
            })?;
            Ok(Box::new(content) as Box<dyn LayoutItem>)
        },
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(300.0),
        &[sa.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();
    let offset_y = handed.get().expect("the content was built");
    (sa, offset_y)
}

fn wheel_down(delivery: Delivery) -> Event {
    Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -60.0 },
        x: 100.0,
        y: 100.0,
        delivery,
    }
}

/// Where the frame asks the document to put the box, if anywhere.
fn asked_of_the_document(sa: &LayoutScrollArea) -> Option<renderer_core::ScrollTo> {
    match sa.view() {
        RenderNode::Element { element, .. } => element.scroll_to,
        _ => panic!("a document backend gets an element"),
    }
}

/// A document has already scrolled the box under a wheel it delivered, and reports where it went with `BoxScrolled`; a wheel delivered to the app alone, as a play's, is the area's own to scroll on a document too, and the document is asked to put the box there.
#[test]
fn on_a_document_only_a_wheel_the_document_did_not_deliver_moves_the_offset() {
    let _document = AsADocument::new();
    let (mut sa, offset_y) = laid_out_area();
    assert_eq!(
        sa.on_event(&wheel_down(Delivery::Document)),
        EventResult::Ignored
    );
    assert_eq!(offset_y.get(), 0.0, "the document scrolled the box itself");
    assert_eq!(asked_of_the_document(&sa), None);
    assert_eq!(
        sa.on_event(&wheel_down(Delivery::Direct)),
        EventResult::Handled
    );
    assert_eq!(offset_y.get(), 60.0);
    assert_eq!(
        asked_of_the_document(&sa),
        Some(renderer_core::ScrollTo::at(0.0, 60.0))
    );
}
