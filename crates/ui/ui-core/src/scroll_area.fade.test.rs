use geometry_core::Point;
use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle};
use renderer_core::{DrawCommand, LayerMask, Paint};

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_direction};
use crate::layout_item::{LayoutItem, box_item};

const VIEW: (f32, f32) = (300.0, 200.0);
const ITEM: f32 = 100.0;
const MIDDLE: (f32, f32) = (VIEW.0 / 2.0, VIEW.1 / 2.0);

fn depth() -> f32 {
    use_theme_tokens().scroll_fade()
}

fn block(width: f32, height: f32) -> Box<dyn LayoutItem> {
    box_item(
        Container::new(
            LayoutStyle::new()
                .width(width)
                .height(height)
                .flex_shrink(0.0),
            vec![],
        )
        .unwrap(),
    )
}

fn row(count: usize) -> Container {
    Container::new(
        LayoutStyle::new().flex_row(),
        (0..count).map(|_| block(ITEM, 40.0)).collect(),
    )
    .unwrap()
}

fn column(count: usize) -> Container {
    Container::new(
        LayoutStyle::new().flex_column(),
        (0..count).map(|_| block(ITEM, ITEM)).collect(),
    )
    .unwrap()
}

fn grid(across: usize, down: usize) -> Container {
    Container::new(
        LayoutStyle::new().flex_column(),
        (0..down)
            .map(|_| box_item(row(across)) as Box<dyn LayoutItem>)
            .collect(),
    )
    .unwrap()
}

/// An area over `content` that fades its edges, laid out, and the viewport that moves it.
fn faded(content: Container) -> (LayoutScrollArea, ScrollViewport) {
    let mut viewport = None;
    let area =
        LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW.0).height(VIEW.1), |handed| {
            viewport = Some(handed);
            Ok(box_item(content))
        })
        .unwrap()
        .fade_edges();
    compute_layout(
        area.layout_node(),
        AvailableSpace::Definite(VIEW.0),
        AvailableSpace::Definite(VIEW.1),
    )
    .unwrap();
    relayout_if_dirty();
    (area, viewport.unwrap())
}

/// How much of the area's content shows at `(x, y)`, from `0.0` to `1.0`: what every mask it is drawn through leaves of it there.
fn seen(area: &LayoutScrollArea, (x, y): (f32, f32)) -> f32 {
    seen_in(&area.view(), x, y).expect("the area draws its content")
}

fn seen_in(node: &RenderNode, x: f32, y: f32) -> Option<f32> {
    match node {
        RenderNode::Clip { .. } => Some(1.0),
        RenderNode::Group { children } => match &children[..] {
            [
                RenderNode::Layer {
                    mask: LayerMask::Source,
                    children: source,
                    ..
                },
                RenderNode::Layer {
                    mask: LayerMask::Apply,
                    children: content,
                    ..
                },
            ] => {
                let shown = content.iter().find_map(|child| seen_in(child, x, y))?;
                Some(shown * covered(source, x, y))
            }
            _ => children.iter().find_map(|child| seen_in(child, x, y)),
        },
        RenderNode::Element { children, .. }
        | RenderNode::Transform { children, .. }
        | RenderNode::Layer { children, .. } => {
            children.iter().find_map(|child| seen_in(child, x, y))
        }
        _ => None,
    }
}

/// How much of `(x, y)` what `nodes` draw covers, as a mask reads them: by their alpha, one over the other.
fn covered(nodes: &[RenderNode], x: f32, y: f32) -> f32 {
    nodes.iter().fold(0.0, |under, node| {
        let over = cover(node, x, y);
        under + over * (1.0 - under)
    })
}

fn cover(node: &RenderNode, x: f32, y: f32) -> f32 {
    match node {
        RenderNode::Primitive(DrawCommand::Rect { rect, style }) if rect.contains(x, y) => {
            match &style.fill {
                Some(Paint::Solid(color)) => color.a,
                Some(Paint::Gradient(gradient)) => gradient.color_at(Point::new(x, y)).a,
                None => 0.0,
            }
        }
        RenderNode::Group { children } => match &children[..] {
            [
                RenderNode::Layer {
                    mask: LayerMask::Source,
                    children: source,
                    ..
                },
                RenderNode::Layer {
                    mask: LayerMask::Apply,
                    children: content,
                    ..
                },
            ] => covered(source, x, y) * covered(content, x, y),
            _ => covered(children, x, y),
        },
        RenderNode::Layer {
            opacity, children, ..
        } => covered(children, x, y) * opacity,
        _ => 0.0,
    }
}

fn whole(shown: f32) -> bool {
    (shown - 1.0).abs() < 1e-4
}

fn left_edge() -> (f32, f32) {
    (0.5, MIDDLE.1)
}

fn right_edge() -> (f32, f32) {
    (VIEW.0 - 0.5, MIDDLE.1)
}

fn top_edge() -> (f32, f32) {
    (MIDDLE.0, 0.5)
}

fn bottom_edge() -> (f32, f32) {
    (MIDDLE.0, VIEW.1 - 0.5)
}

/// Whether the edge at `edge` fades: nearly unseen at the edge itself, and whole once the fade's depth in toward `inward`.
fn fades(area: &LayoutScrollArea, edge: (f32, f32), inward: (f32, f32)) -> bool {
    let at = seen(area, edge);
    let deep = (edge.0 + inward.0 * depth(), edge.1 + inward.1 * depth());
    at < 0.1 && whole(seen(area, deep))
}

fn draws_a_mask(node: &RenderNode) -> bool {
    match node {
        RenderNode::Layer {
            mask: LayerMask::Source | LayerMask::Apply,
            ..
        } => true,
        RenderNode::Group { children }
        | RenderNode::Element { children, .. }
        | RenderNode::Transform { children, .. }
        | RenderNode::Clip { children, .. }
        | RenderNode::Layer { children, .. } => children.iter().any(draws_a_mask),
        _ => false,
    }
}

#[test]
fn a_row_that_fits_fades_no_edge_and_draws_no_mask() {
    reset_layout_runtime();
    let (area, _) = faded(row(3));
    assert!(whole(seen(&area, left_edge())));
    assert!(whole(seen(&area, right_edge())));
    assert!(!draws_a_mask(&area.view()), "nothing is drawn for a fade");
}

#[test]
fn a_row_opened_at_its_start_fades_only_the_edge_it_runs_on_past() {
    reset_layout_runtime();
    let (area, _) = faded(row(5));
    assert!(
        whole(seen(&area, left_edge())),
        "nothing lies before the start"
    );
    assert!(
        fades(&area, right_edge(), (-1.0, 0.0)),
        "the rest of the row lies past the right edge"
    );
    assert!(whole(seen(&area, MIDDLE)));
}

#[test]
fn leaving_the_start_the_fade_there_grows_only_as_deep_as_the_view_has_gone() {
    reset_layout_runtime();
    let (area, viewport) = faded(row(5));
    let gone = depth() / 2.0;
    viewport.scroll_to(gone, 0.0);
    let halfway = seen(&area, (gone / 2.0, MIDDLE.1));
    assert!(
        halfway > 0.0 && halfway < 1.0,
        "half as far in as the view has gone, it is half faded: {halfway}"
    );
    assert!(
        whole(seen(&area, (gone + 0.5, MIDDLE.1))),
        "as far in as the view has gone, it is whole"
    );
}

#[test]
fn in_the_middle_of_a_row_both_edges_fade_and_at_its_end_only_the_start() {
    reset_layout_runtime();
    let (area, viewport) = faded(row(5));
    viewport.scroll_to(ITEM, 0.0);
    assert!(fades(&area, left_edge(), (1.0, 0.0)));
    assert!(fades(&area, right_edge(), (-1.0, 0.0)));

    viewport.scroll_to(2.0 * ITEM, 0.0);
    assert!(fades(&area, left_edge(), (1.0, 0.0)));
    assert!(
        whole(seen(&area, right_edge())),
        "nothing lies past the end"
    );
}

#[test]
fn right_to_left_a_row_opens_with_only_its_left_edge_faded_and_ends_with_only_its_right() {
    reset_layout_runtime();
    set_direction(Direction::Rtl);
    let (area, viewport) = faded(row(5));
    assert!(
        whole(seen(&area, right_edge())),
        "the row starts at the right edge"
    );
    assert!(
        fades(&area, left_edge(), (1.0, 0.0)),
        "and runs on past the left one"
    );

    viewport.scroll_to(-2.0 * ITEM, 0.0);
    assert!(whole(seen(&area, left_edge())), "its end is in view");
    assert!(fades(&area, right_edge(), (-1.0, 0.0)));
}

#[test]
fn a_column_fades_its_bottom_at_the_top_and_its_top_at_the_bottom() {
    reset_layout_runtime();
    let (area, viewport) = faded(column(5));
    assert!(whole(seen(&area, top_edge())));
    assert!(fades(&area, bottom_edge(), (0.0, -1.0)));

    viewport.scroll_to(0.0, 5.0 * ITEM - VIEW.1);
    assert!(fades(&area, top_edge(), (0.0, 1.0)));
    assert!(whole(seen(&area, bottom_edge())));
}

#[test]
fn content_that_runs_on_both_ways_fades_a_corner_by_both_of_its_edges() {
    reset_layout_runtime();
    let (area, _) = faded(grid(5, 10));
    let from_corner = depth() / 2.0;
    let corner = seen(&area, (VIEW.0 - from_corner, VIEW.1 - from_corner));
    let along_right = seen(&area, (VIEW.0 - from_corner, MIDDLE.1));
    let along_bottom = seen(&area, (MIDDLE.0, VIEW.1 - from_corner));
    assert!(
        corner < along_right && corner < along_bottom,
        "the corner is fainter than either edge alone: {corner}, {along_right}, {along_bottom}"
    );
    assert!(
        whole(seen(&area, (0.5, 0.5))),
        "nothing lies above or before"
    );
}

#[test]
fn the_bars_and_the_keyboards_ring_stay_whole_over_a_faded_edge() {
    reset_layout_runtime();
    focus::clear();
    let (area, viewport) = faded(column(5));
    viewport.scroll_to(0.0, ITEM);
    area.core.bars_up();
    let lane = ScrollbarStyle::default().width;
    let thumb = (VIEW.0 - lane / 2.0, MIDDLE.1);
    assert!(fades(&area, bottom_edge(), (0.0, -1.0)));
    let low = (thumb.0, VIEW.1 - depth() / 2.0);
    assert!(
        seen(&area, low) < 1.0,
        "the lane fades where no thumb is drawn"
    );

    viewport.scroll_to(0.0, 5.0 * ITEM - VIEW.1 - depth());
    assert!(
        whole(seen(&area, low)),
        "under the thumb, come down into the faded edge, nothing fades"
    );

    focus::focus_next();
    assert!(focus::current().is_some(), "Tab reached the area");
    assert!(
        whole(seen(&area, (MIDDLE.0, VIEW.1 - 0.5))),
        "under the ring along the faded edge, nothing fades"
    );
}

#[test]
fn a_scroll_not_asked_to_fade_fades_nothing() {
    reset_layout_runtime();
    let area = LayoutScrollArea::new(
        LayoutStyle::new().width(VIEW.0).height(VIEW.1),
        box_item(row(5)),
    )
    .unwrap();
    compute_layout(
        area.layout_node(),
        AvailableSpace::Definite(VIEW.0),
        AvailableSpace::Definite(VIEW.1),
    )
    .unwrap();
    relayout_if_dirty();
    assert!(whole(seen(&area, right_edge())));
    assert!(!draws_a_mask(&area.view()));
}

#[test]
fn a_document_is_told_which_edges_fade_and_no_mask_is_drawn_for_it() {
    reset_layout_runtime();
    let (area, viewport) = faded(row(5));
    viewport.scroll_to(ITEM, 0.0);
    let was = ui_tree::set_element_capture(true);
    let view = area.view();
    ui_tree::set_element_capture(was);
    let RenderNode::Element { element, .. } = &view else {
        panic!("a document gets the area's element");
    };
    let fade = element
        .edge_fade
        .as_ref()
        .expect("the element says it fades");
    assert_eq!(
        (
            fade.depth.left,
            fade.depth.right,
            fade.depth.top,
            fade.depth.bottom
        ),
        (depth(), depth(), 0.0, 0.0),
        "across, both ways, and nothing down"
    );
    assert!(!draws_a_mask(&view), "the document applies the fade itself");
}
