use super::*;
use crate::style::AlignItems;
use geometry_core::Size;

fn scroll_in(
    engine: &mut LayoutEngine,
    host_style: LayoutStyle,
    content: (f32, f32),
) -> (NodeId, NodeId, NodeId) {
    let content = engine
        .new_leaf(LayoutStyle::new().width(content.0).height(content.1))
        .unwrap();
    let host = engine.new_scroll(host_style).unwrap();
    engine.set_scroll_content(host, content).unwrap();
    let root = engine
        .new_container(
            LayoutStyle::new().flex_row().align(AlignItems::START),
            &[host],
        )
        .unwrap();
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
    (root, host, content)
}

#[test]
fn a_scroll_container_contributes_its_contents_size() {
    let mut engine = LayoutEngine::new();
    let (_, host, _) = scroll_in(&mut engine, LayoutStyle::new(), (240.0, 90.0));
    assert_eq!(
        engine.layout(host).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 240.0, 90.0)
    );
}

#[test]
fn a_scroll_containers_max_size_clamps_what_its_content_asks_for() {
    let mut engine = LayoutEngine::new();
    let (_, host, _) = scroll_in(
        &mut engine,
        LayoutStyle::new().max_width(100.0).max_height(50.0),
        (240.0, 90.0),
    );
    assert_eq!(
        engine.layout(host).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 100.0, 50.0)
    );
}

#[test]
fn a_walk_stops_at_scroll_content_and_hands_it_back_to_walk_from_the_origin() {
    let mut engine = LayoutEngine::new();
    let (root, host, content) = scroll_in(&mut engine, LayoutStyle::new().pad(10.0), (240.0, 90.0));
    let mut met = Vec::new();
    let view = engine.root_rect(root).unwrap();
    let walked = engine
        .walk_in_view(root, view, &mut |node, _| {
            met.push(node);
            true
        })
        .unwrap();
    assert_eq!(met, [root, host]);
    assert_eq!(walked.scroll_contents, [content]);

    let mut placed = Vec::new();
    engine
        .walk_in_view(
            content,
            engine.root_rect(content).unwrap(),
            &mut |node, rect| {
                placed.push((node, rect));
                true
            },
        )
        .unwrap();
    assert_eq!(
        placed,
        [(content, geometry_core::Rect::new(10.0, 10.0, 240.0, 90.0))],
        "the content stands inside its host's padding, in the space the scroll offset indexes into"
    );
}

#[test]
fn a_hidden_scroll_container_hands_back_no_content() {
    let mut engine = LayoutEngine::new();
    let (root, host, _) = scroll_in(&mut engine, LayoutStyle::new(), (240.0, 90.0));
    engine.set_display(host, false);
    lay_out_again(&mut engine, root);
    let walked = engine
        .walk_in_view(root, engine.root_rect(root).unwrap(), &mut |_, _| true)
        .unwrap();
    assert!(walked.scroll_contents.is_empty());
}

fn lay_out_again(engine: &mut LayoutEngine, root: NodeId) {
    engine.mark_dirty(root).unwrap();
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
}

#[test]
fn a_document_is_told_the_scroll_container_is_a_block() {
    let mut engine = LayoutEngine::new();
    let content = engine.new_leaf(LayoutStyle::new()).unwrap();
    let host = engine.new_scroll(LayoutStyle::new().grow(1.0)).unwrap();
    engine.set_scroll_content(host, content).unwrap();
    let css =
        engine
            .declared_style(host)
            .unwrap()
            .to_css(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    assert!(
        css.as_str().starts_with("display:block;"),
        "the browser lays the content out as Taffy does, as a block child: {css}"
    );
    assert!(css.as_str().contains("flex-grow:1"), "{css}");
}

#[test]
fn restyling_a_scroll_container_keeps_it_one() {
    let mut engine = LayoutEngine::new();
    let (root, host, _) = scroll_in(&mut engine, LayoutStyle::new(), (240.0, 90.0));
    engine
        .set_style(host, LayoutStyle::new().max_height(50.0))
        .unwrap();
    lay_out_again(&mut engine, root);
    assert_eq!(
        engine.layout(host).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 240.0, 50.0)
    );
}

fn scroll_in_bounded_flex(row: bool, host_style: LayoutStyle) -> geometry_core::Rect {
    let mut engine = LayoutEngine::new();
    let content = engine
        .new_leaf(LayoutStyle::new().width(900.0).height(900.0))
        .unwrap();
    let host = engine.new_scroll(host_style).unwrap();
    engine.set_scroll_content(host, content).unwrap();
    let parent = if row {
        LayoutStyle::new().flex_row().width(200.0).height(100.0)
    } else {
        LayoutStyle::new().flex_column().width(200.0).height(100.0)
    };
    let root = engine.new_container(parent, &[host]).unwrap();
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
    engine.layout(host).unwrap()
}

#[test]
fn a_scroll_host_shrinks_below_its_content_as_a_column_item_without_a_zero_minimum() {
    let rect = scroll_in_bounded_flex(false, LayoutStyle::new());
    assert_eq!(rect.height, 100.0);
    let grown = scroll_in_bounded_flex(false, LayoutStyle::new().grow(1.0));
    assert_eq!(grown.height, 100.0);
}

#[test]
fn a_scroll_host_shrinks_below_its_content_as_a_row_item_without_a_zero_minimum() {
    let rect = scroll_in_bounded_flex(true, LayoutStyle::new());
    assert_eq!(rect.width, 200.0);
    let grown = scroll_in_bounded_flex(true, LayoutStyle::new().grow(1.0));
    assert_eq!(grown.width, 200.0);
}

fn scroll_over_wide_row(
    host_style: LayoutStyle,
    row_style: LayoutStyle,
) -> (geometry_core::Rect, geometry_core::Rect) {
    let mut engine = LayoutEngine::new();
    let wide = engine
        .new_leaf(LayoutStyle::new().width(3000.0).height(20.0).shrink(0.0))
        .unwrap();
    let row = engine.new_container(row_style, &[wide]).unwrap();
    let host = engine.new_scroll(host_style).unwrap();
    engine.set_scroll_content(host, row).unwrap();
    let root = engine
        .new_container(
            LayoutStyle::new().flex_column().width(600.0).height(400.0),
            &[host],
        )
        .unwrap();
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(600.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
    (engine.layout(host).unwrap(), engine.layout(row).unwrap())
}

#[test]
fn scroll_content_wider_than_its_host_keeps_its_own_width() {
    let (host, content) = scroll_over_wide_row(LayoutStyle::new(), LayoutStyle::new().flex_row());
    assert_eq!(host.width, 600.0);
    assert_eq!(content.width, 3000.0);
}

/// A content reaches as far as the deepest box inside it, and follows that box when it grows: the size is kept from one layout to the next, and a box three levels down moving is what has to reach it.
#[test]
fn a_scroll_content_follows_a_box_deep_inside_it() {
    let mut engine = LayoutEngine::new();
    let deep = engine
        .new_leaf(LayoutStyle::new().width(300.0).height(20.0))
        .unwrap();
    let inner = engine
        .new_container(LayoutStyle::new().width(50.0).height(50.0), &[deep])
        .unwrap();
    let middle = engine
        .new_container(LayoutStyle::new().width(60.0).height(60.0), &[inner])
        .unwrap();
    let content = engine
        .new_container(LayoutStyle::new().width(100.0).height(100.0), &[middle])
        .unwrap();
    let host = engine
        .new_scroll(LayoutStyle::new().width(100.0).height(100.0))
        .unwrap();
    engine.set_scroll_content(host, content).unwrap();
    let root = engine
        .new_container(LayoutStyle::new().flex_row(), &[host])
        .unwrap();
    lay_out_again(&mut engine, root);
    assert_eq!(engine.root_rect(content).unwrap().width, 300.0);

    engine
        .set_style(deep, LayoutStyle::new().width(420.0).height(20.0))
        .unwrap();
    lay_out_again(&mut engine, root);
    assert_eq!(engine.root_rect(content).unwrap().width, 420.0);

    engine.set_display(inner, false);
    lay_out_again(&mut engine, root);
    assert_eq!(
        engine.root_rect(content).unwrap().width,
        100.0,
        "a hidden box reaches nowhere"
    );
}

fn scroll_over_row_in(direction: Direction, row_padding: f32) -> (LayoutEngine, NodeId, NodeId) {
    let mut engine = LayoutEngine::new();
    engine.set_direction(direction);
    let items: Vec<NodeId> = (0..3)
        .map(|_| {
            engine
                .new_leaf(LayoutStyle::new().width(400.0).height(20.0).shrink(0.0))
                .unwrap()
        })
        .collect();
    let row = engine
        .new_container(LayoutStyle::new().flex_row().pad(row_padding), &items)
        .unwrap();
    let host = engine.new_scroll(LayoutStyle::new()).unwrap();
    engine.set_scroll_content(host, row).unwrap();
    let root = engine
        .new_container(
            LayoutStyle::new().flex_column().width(600.0).height(400.0),
            &[host],
        )
        .unwrap();
    lay_out_again(&mut engine, root);
    (engine, row, items[0])
}

#[test]
fn a_scroll_content_read_right_to_left_reaches_as_far_left_as_its_line_runs() {
    let (engine, row, first) = scroll_over_row_in(Direction::Rtl, 0.0);
    let content = engine.root_rect(row).unwrap();
    assert_eq!(
        (content.x + content.width, content.width),
        (600.0, 1200.0),
        "it keeps its host's right edge, where its line starts, and runs on past the left one"
    );
    let mut first_placed = None;
    engine
        .walk_in_view(row, content, &mut |node, rect| {
            if node == first {
                first_placed = Some(rect);
            }
            true
        })
        .unwrap();
    assert_eq!(
        first_placed.map(|rect| rect.x + rect.width),
        Some(600.0),
        "the line's first box stays at the right edge, where the view opens"
    );
}

#[test]
fn a_scroll_content_read_right_to_left_keeps_its_end_padding_past_its_last_box() {
    let (engine, row, _) = scroll_over_row_in(Direction::Rtl, 10.0);
    let content = engine.root_rect(row).unwrap();
    assert_eq!(content.x + content.width, 600.0);
    assert_eq!(
        content.width,
        10.0 + 1200.0 + 10.0,
        "the padding on the line's end side is reached as it is left to right"
    );
}

/// A content wider than its host by its own width, rather than by what runs past it, starts at the edge its host is read from too.
#[test]
fn a_scroll_content_of_its_own_width_starts_where_its_host_is_read_from() {
    for (direction, width, start) in [
        (Direction::Ltr, 1000.0, 0.0),
        (Direction::Rtl, 1000.0, -400.0),
        (Direction::Ltr, 200.0, 0.0),
        (Direction::Rtl, 200.0, 400.0),
    ] {
        let mut engine = LayoutEngine::new();
        engine.set_direction(direction);
        let first = engine
            .new_leaf(LayoutStyle::new().width(100.0).height(20.0))
            .unwrap();
        let content = engine
            .new_container(LayoutStyle::new().flex_row().width(width), &[first])
            .unwrap();
        let host = engine.new_scroll(LayoutStyle::new()).unwrap();
        engine.set_scroll_content(host, content).unwrap();
        let root = engine
            .new_container(
                LayoutStyle::new().flex_column().width(600.0).height(400.0),
                &[host],
            )
            .unwrap();
        lay_out_again(&mut engine, root);
        let content = (content, engine.root_rect(content).unwrap());
        assert_eq!((content.1.x, content.1.width), (start, width));
        let mut placed = None;
        engine
            .walk_in_view(content.0, content.1, &mut |node, rect| {
                if node == first {
                    placed = Some(rect.x);
                }
                true
            })
            .unwrap();
        let at = match direction {
            Direction::Ltr => 0.0,
            Direction::Rtl => 500.0,
        };
        assert_eq!(placed, Some(at), "its first box stands at that edge");
    }
}

#[test]
fn a_scroll_content_reaches_only_toward_the_side_its_line_runs_to() {
    let (ltr, row, _) = scroll_over_row_in(Direction::Ltr, 0.0);
    assert_eq!(
        ltr.root_rect(row).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 1200.0, 20.0)
    );
}

/// A 600 by 400 scroll over a row of three boxes 400 wide and 700 tall, padded 1, 2, 3 and 4 at its top, right, bottom and left.
fn padded_scroll_in(direction: Direction) -> (LayoutEngine, NodeId, NodeId) {
    let mut engine = LayoutEngine::new();
    engine.set_direction(direction);
    let items: Vec<NodeId> = (0..3)
        .map(|_| {
            engine
                .new_leaf(LayoutStyle::new().width(400.0).height(700.0).shrink(0.0))
                .unwrap()
        })
        .collect();
    let row = engine
        .new_container(LayoutStyle::new().flex_row(), &items)
        .unwrap();
    let padded = LayoutStyle::new()
        .pad_top(1.0)
        .pad_right(2.0)
        .pad_bottom(3.0)
        .pad_left(4.0);
    let host = engine.new_scroll(padded).unwrap();
    engine.set_scroll_content(host, row).unwrap();
    let root = engine
        .new_container(
            LayoutStyle::new().flex_column().width(600.0).height(400.0),
            &[host],
        )
        .unwrap();
    lay_out_again(&mut engine, root);
    (engine, host, row)
}

#[test]
fn a_scroll_s_padding_stands_around_its_content_and_scrolls_with_it_on_every_edge() {
    let (engine, host, row) = padded_scroll_in(Direction::Ltr);
    assert_eq!(
        engine.layout(host).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 600.0, 400.0)
    );
    assert_eq!(
        engine.root_rect(row).unwrap(),
        geometry_core::Rect::new(4.0, 1.0, 1200.0, 700.0)
    );
    assert_eq!(
        engine.scroll_extent(row).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 4.0 + 1200.0 + 2.0, 1.0 + 700.0 + 3.0),
        "what scrolls runs from edge to edge of the padding, the far ones included"
    );
}

#[test]
fn a_scroll_read_right_to_left_keeps_its_padding_on_every_edge() {
    let (engine, _, row) = padded_scroll_in(Direction::Rtl);
    let content = engine.root_rect(row).unwrap();
    assert_eq!(
        (content.x + content.width, content.y, content.width),
        (600.0 - 2.0, 1.0, 1200.0),
        "the line starts inside the padding of the right edge, where the view opens"
    );
    let extent = engine.scroll_extent(row).unwrap();
    assert_eq!(
        (extent.x + extent.width, extent.width),
        (600.0, 4.0 + 1200.0 + 2.0),
        "and what scrolls ends past the padding of the left one"
    );
}

#[test]
fn a_scroll_sized_by_its_content_has_room_for_its_padding() {
    let mut engine = LayoutEngine::new();
    let (_, host, content) = scroll_in(&mut engine, LayoutStyle::new().pad(10.0), (240.0, 90.0));
    assert_eq!(
        engine.layout(host).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 260.0, 110.0)
    );
    assert_eq!(
        engine.scroll_extent(content).unwrap(),
        geometry_core::Rect::new(0.0, 0.0, 260.0, 110.0),
        "so nothing is left to scroll"
    );
}

/// How tall what a scroll shows is, where its content is padded by 2 and holds one box 300 tall with `margin` under it, in a scroll 100 tall or as tall as it takes.
fn scrolled_height(margin: f32, is_bounded: bool) -> f32 {
    let mut engine = LayoutEngine::new();
    let held = engine
        .new_leaf(
            LayoutStyle::new()
                .height(300.0)
                .shrink(0.0)
                .margin_bottom(margin),
        )
        .unwrap();
    let padded = LayoutStyle::new().flex_column().pad(2.0).max_height(100.0);
    let content = match is_bounded {
        true => engine.new_container(padded, &[held]),
        false => engine.new_container(LayoutStyle::new().flex_column().pad(2.0), &[held]),
    }
    .unwrap();
    let host = engine.new_scroll(LayoutStyle::new()).unwrap();
    engine.set_scroll_content(host, content).unwrap();
    let root = engine.new_container(LayoutStyle::new(), &[host]).unwrap();
    lay_out_again(&mut engine, root);
    engine.scroll_extent(content).unwrap().height
}

#[test]
fn what_scrolls_ends_past_the_margin_of_the_last_box_and_the_padding_after_it() {
    for is_bounded in [true, false] {
        assert_eq!(scrolled_height(10.0, is_bounded), 2.0 + 300.0 + 10.0 + 2.0);
        assert_eq!(
            scrolled_height(-2.0, is_bounded),
            2.0 + 300.0,
            "a box drawn into the padding adds nothing to it"
        );
    }
}

#[test]
fn a_sticky_box_sticks_inside_the_padding_of_its_scroll() {
    let mut engine = LayoutEngine::new();
    let bar = engine
        .new_leaf(LayoutStyle::new().sticky().inset_top(0.0).height(40.0))
        .unwrap();
    let rest = engine
        .new_leaf(LayoutStyle::new().height(1000.0).shrink(0.0))
        .unwrap();
    let content = engine
        .new_container(LayoutStyle::new().flex_column(), &[bar, rest])
        .unwrap();
    let host = engine
        .new_scroll(LayoutStyle::new().width(300.0).height(200.0).pad(10.0))
        .unwrap();
    engine.set_scroll_content(host, content).unwrap();
    let root = engine
        .new_container(LayoutStyle::new().flex_row(), &[host])
        .unwrap();
    lay_out_again(&mut engine, root);
    let window = geometry_core::Rect::new(0.0, 500.0, 300.0, 200.0);
    let mut stuck = None;
    engine
        .walk_in_view(content, window, &mut |node, rect| {
            if node == bar {
                stuck = Some(rect);
            }
            true
        })
        .unwrap();
    assert_eq!(
        stuck,
        Some(geometry_core::Rect::new(10.0, 510.0, 280.0, 40.0))
    );
}
