use layout_core::LayoutStyle;
use ui_tree::RenderNode;

use super::*;
use crate::canvas::Canvas;
use crate::context::reset_layout_runtime;
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::LayoutScrollArea;
use crate::scroll_page::ScrollPage;

fn block() -> Canvas {
    Canvas::new(LayoutStyle::new().width(10.0).height(10.0), |_| {
        RenderNode::Empty
    })
    .unwrap()
}

#[test]
fn a_node_finds_every_scroll_it_is_in_whatever_order_they_were_built() {
    reset_layout_runtime();
    let inner_item = block();
    let item = inner_item.layout_node();
    let inner = LayoutScrollArea::new(LayoutStyle::new(), box_item(inner_item)).unwrap();
    let inner_area = inner.layout_node();
    let page = ScrollPage::new(box_item(inner)).unwrap();
    let chain: Vec<_> = scroll_viewports_of(item).iter().map(|v| v.area()).collect();
    assert_eq!(chain, [inner_area, page.viewport().area()]);
    assert!(enclosing_scroll_viewport(page.viewport().area()).is_none());
}

/// A 200 px tall scroll holding 600 px of content, at the top of a 200 by 400 box beside a 200 px block below it.
fn scroll_in_a_box() -> (crate::Container, ScrollViewport, layout_core::NodeId) {
    reset_layout_runtime();
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let sink = std::rc::Rc::clone(&captured);
    let scroll = LayoutScrollArea::new_with(
        LayoutStyle::new().width(200.0).height(200.0),
        move |viewport| {
            *sink.borrow_mut() = Some(viewport);
            let content = Canvas::new(LayoutStyle::new().width(200.0).height(600.0), |_| {
                RenderNode::Empty
            })?;
            Ok(box_item(content))
        },
    )
    .unwrap();
    let below = Canvas::new(LayoutStyle::new().width(200.0).height(200.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let holder = crate::Container::new(
        LayoutStyle::new().flex_column().width(200.0).height(400.0),
        vec![box_item(scroll), box_item(below)],
    )
    .unwrap();
    crate::context::compute_layout(
        holder.layout_node(),
        layout_core::AvailableSpace::Definite(200.0),
        layout_core::AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let viewport = captured.borrow().clone().expect("the builder ran");
    let within = holder.layout_node();
    (holder, viewport, within)
}

#[test]
fn a_stroke_is_a_scroll_s_only_while_its_content_can_go_the_way_the_hand_does() {
    let (_holder, viewport, within) = scroll_in_a_box();
    let (down, up) = ((0.0, 1.0), (0.0, -1.0));
    let on_scroll = (100.0, 100.0);

    assert!(
        !scroll_takes_stroke(within, on_scroll, down),
        "content at its top has nowhere to go with a hand moving down"
    );
    assert!(scroll_takes_stroke(within, on_scroll, up));

    viewport.scroll_to(0.0, 150.0);
    reactive_core::batch(|| {});
    assert!(scroll_takes_stroke(within, on_scroll, down));
    assert!(scroll_takes_stroke(within, on_scroll, up));

    viewport.scroll_to(0.0, 400.0);
    reactive_core::batch(|| {});
    assert!(scroll_takes_stroke(within, on_scroll, down));
    assert!(
        !scroll_takes_stroke(within, on_scroll, up),
        "content at its end has nowhere to go with a hand moving up"
    );
    assert!(
        !scroll_takes_stroke(within, on_scroll, (1.0, 0.0)),
        "nor across, where it does not scroll"
    );
}

#[test]
fn a_stroke_beside_a_scroll_or_on_one_outside_the_box_is_no_scroll_s() {
    let (_holder, viewport, within) = scroll_in_a_box();
    viewport.scroll_to(0.0, 150.0);
    reactive_core::batch(|| {});
    assert!(!scroll_takes_stroke(within, (100.0, 300.0), (0.0, 1.0)));

    let elsewhere = block();
    assert!(
        !scroll_takes_stroke(elsewhere.layout_node(), (100.0, 100.0), (0.0, 1.0)),
        "a scroll that is not inside the box is not the box's to yield to"
    );
}
