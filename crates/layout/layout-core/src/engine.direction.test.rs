use super::*;
use crate::style::AlignItems;
use crate::track::TemplateTrack;

const WIDTH: f32 = 300.0;

fn lay_out(engine: &mut LayoutEngine, root: NodeId) {
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(WIDTH),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
}

fn x_under(direction: Direction, build: impl Fn(&mut LayoutEngine) -> (NodeId, NodeId)) -> f32 {
    let mut engine = LayoutEngine::new();
    engine.set_direction(direction);
    let (root, probe) = build(&mut engine);
    lay_out(&mut engine, root);
    engine.layout(probe).unwrap().x
}

fn sized(engine: &mut LayoutEngine, width: f32) -> NodeId {
    engine
        .new_leaf(LayoutStyle::new().width(width).height(20.0))
        .unwrap()
}

/// A column's cross axis is the inline axis, so its start is the inline start: the right edge under RTL, as CSS has it.
#[test]
fn a_column_aligned_to_its_start_starts_at_the_right_under_rtl() {
    for align in [AlignItems::FLEX_START, AlignItems::START] {
        let build = |engine: &mut LayoutEngine| {
            let child = sized(engine, 50.0);
            let column = engine
                .new_container(
                    LayoutStyle::new().flex_column().width(WIDTH).align(align),
                    &[child],
                )
                .unwrap();
            (column, child)
        };
        assert_eq!(x_under(Direction::Ltr, build), 0.0, "{align:?}");
        assert_eq!(x_under(Direction::Rtl, build), 250.0, "{align:?}");
    }
}

#[test]
fn a_column_aligned_to_its_end_ends_at_the_left_under_rtl() {
    let build = |engine: &mut LayoutEngine| {
        let child = sized(engine, 50.0);
        let column = engine
            .new_container(
                LayoutStyle::new()
                    .flex_column()
                    .width(WIDTH)
                    .align(AlignItems::FLEX_END),
                &[child],
            )
            .unwrap();
        (column, child)
    };
    assert_eq!(x_under(Direction::Ltr, build), 250.0);
    assert_eq!(x_under(Direction::Rtl, build), 0.0);
}

#[test]
fn align_self_start_in_a_column_mirrors_under_rtl() {
    let build = |engine: &mut LayoutEngine| {
        let child = engine
            .new_leaf(
                LayoutStyle::new()
                    .width(50.0)
                    .height(20.0)
                    .align_self(AlignItems::START),
            )
            .unwrap();
        let column = engine
            .new_container(
                LayoutStyle::new()
                    .flex_column()
                    .width(WIDTH)
                    .align(AlignItems::CENTER),
                &[child],
            )
            .unwrap();
        (column, child)
    };
    assert_eq!(x_under(Direction::Ltr, build), 0.0);
    assert_eq!(x_under(Direction::Rtl, build), 250.0);
}

/// A fixed-width child cannot stretch, so the default alignment falls back to the start, which mirrors with it.
#[test]
fn a_fixed_width_child_of_a_stretching_column_sits_at_the_inline_start() {
    let build = |engine: &mut LayoutEngine| {
        let child = sized(engine, 50.0);
        let column = engine
            .new_container(LayoutStyle::new().flex_column().width(WIDTH), &[child])
            .unwrap();
        (column, child)
    };
    assert_eq!(x_under(Direction::Ltr, build), 0.0);
    assert_eq!(x_under(Direction::Rtl, build), 250.0);
}

/// The shape of a padded preview's page: a padded column aligned to its start, holding a column the preview's own size. Under RTL the preview belongs in the top-right corner, inside the padding.
#[test]
fn a_padded_page_places_its_preview_at_the_inline_start_corner() {
    let build = |engine: &mut LayoutEngine| {
        let preview = sized(engine, 80.0);
        let mount = engine
            .new_container(LayoutStyle::new().flex_column(), &[preview])
            .unwrap();
        let page = engine
            .new_container(
                LayoutStyle::new()
                    .flex_column()
                    .width(WIDTH)
                    .height(200.0)
                    .pad(16.0)
                    .align(AlignItems::FLEX_START),
                &[mount],
            )
            .unwrap();
        (page, mount)
    };
    assert_eq!(x_under(Direction::Ltr, build), 16.0);
    assert_eq!(x_under(Direction::Rtl, build), WIDTH - 16.0 - 80.0);
}

/// A box left to the default display places a narrower child at the inline start too.
#[test]
fn a_block_places_a_narrower_child_at_the_inline_start() {
    let build = |engine: &mut LayoutEngine| {
        let child = sized(engine, 50.0);
        let block = engine
            .new_container(LayoutStyle::new().width(WIDTH), &[child])
            .unwrap();
        (block, child)
    };
    assert_eq!(x_under(Direction::Ltr, build), 0.0);
    assert_eq!(x_under(Direction::Rtl, build), 250.0);
}

/// Grid columns run along the inline axis, so the first column is the rightmost under RTL.
#[test]
fn a_grid_places_its_first_column_at_the_inline_start() {
    let build = |engine: &mut LayoutEngine| {
        let first = engine.new_leaf(LayoutStyle::new().height(20.0)).unwrap();
        let second = engine.new_leaf(LayoutStyle::new().height(20.0)).unwrap();
        let grid = engine
            .new_container(
                LayoutStyle::new()
                    .display_grid()
                    .width(WIDTH)
                    .col_tracks(vec![TemplateTrack::px(100.0), TemplateTrack::px(200.0)]),
                &[first, second],
            )
            .unwrap();
        (grid, first)
    };
    assert_eq!(x_under(Direction::Ltr, build), 0.0);
    assert_eq!(x_under(Direction::Rtl, build), 200.0);
}

/// Taffy is told the direction, so a row is not also reversed for it: the first item of an RTL row is the rightmost, once.
#[test]
fn an_rtl_row_starts_at_the_right_exactly_once() {
    let build = |engine: &mut LayoutEngine| {
        let first = sized(engine, 50.0);
        let second = sized(engine, 50.0);
        let row = engine
            .new_container(LayoutStyle::new().flex_row().width(WIDTH), &[first, second])
            .unwrap();
        (row, first)
    };
    assert_eq!(x_under(Direction::Ltr, build), 0.0);
    assert_eq!(x_under(Direction::Rtl, build), 250.0);
}

#[test]
fn an_explicitly_reversed_row_runs_right_to_left_in_both_directions() {
    let build = |engine: &mut LayoutEngine| {
        let first = sized(engine, 50.0);
        let second = sized(engine, 50.0);
        let row = engine
            .new_container(
                LayoutStyle::new().flex_row_reverse().width(WIDTH),
                &[first, second],
            )
            .unwrap();
        (row, first)
    };
    assert_eq!(x_under(Direction::Ltr, build), 250.0);
    assert_eq!(x_under(Direction::Rtl, build), 250.0);
}

/// A logical start alignment of a row's main axis is the inline start, as a flex one is.
#[test]
fn a_row_justified_to_its_logical_start_starts_at_the_right_under_rtl() {
    let build = |engine: &mut LayoutEngine| {
        let child = sized(engine, 50.0);
        let row = engine
            .new_container(
                LayoutStyle::new()
                    .flex_row()
                    .width(WIDTH)
                    .justify(crate::style::JustifyContent::START),
                &[child],
            )
            .unwrap();
        (row, child)
    };
    assert_eq!(x_under(Direction::Ltr, build), 0.0);
    assert_eq!(x_under(Direction::Rtl, build), 250.0);
}

/// A box placed at a physical x stays at it under RTL, though the column it sits in now starts from the right.
#[test]
fn a_box_placed_from_the_left_stays_there_under_rtl() {
    let build = |engine: &mut LayoutEngine| {
        let panel = engine
            .new_leaf(
                LayoutStyle::new()
                    .width(80.0)
                    .height(40.0)
                    .margin_left(40.0),
            )
            .unwrap();
        let backdrop = engine
            .new_container(
                LayoutStyle::new().flex_column().width(WIDTH).height(200.0),
                &[panel],
            )
            .unwrap();
        (backdrop, panel)
    };
    assert_eq!(x_under(Direction::Ltr, build), 40.0);
    assert_eq!(x_under(Direction::Rtl, build), 40.0);
}

/// Flipping re-resolves every node, a parent possibly after its child, and the gap margin is placed from the parent's axis.
#[test]
fn a_gap_margin_lands_on_the_leading_edge_of_a_reversed_row_after_a_flip() {
    let mut engine = LayoutEngine::new();
    let first = sized(&mut engine, 50.0);
    let second = sized(&mut engine, 50.0);
    let row = engine
        .new_container(
            LayoutStyle::new().flex_row_reverse().width(WIDTH),
            &[first, second],
        )
        .unwrap();
    engine.set_leading_margin(second, true, 8.0);
    for direction in [Direction::Rtl, Direction::Ltr, Direction::Rtl] {
        engine.set_direction(direction);
        engine.mark_dirty(row).unwrap();
        lay_out(&mut engine, row);
        assert_eq!(
            engine.layout(second).unwrap().x,
            WIDTH - 50.0 - 8.0 - 50.0,
            "{direction:?}"
        );
    }
}

/// A document lays a box out itself, so the margin layout placed on the leading edge is in the CSS it is told, on the edge a row starts from in either direction.
#[test]
fn a_leading_margin_reaches_a_document_on_the_edge_the_row_leads_from() {
    for (direction, edge) in [
        (Direction::Ltr, "margin:0 0 0 -2px"),
        (Direction::Rtl, "margin:0 -2px 0 0"),
    ] {
        let mut engine = LayoutEngine::new();
        engine.set_direction(direction);
        let (row, _, second) = row_of_two(&mut engine);
        engine.set_leading_margin(second, true, -2.0);
        lay_out(&mut engine, row);
        let css = engine
            .declared_css(second, engine.surface_size(), engine.grid())
            .unwrap()
            .to_string();
        assert!(css.contains(edge), "{direction:?}: {css}");
    }
}

fn row_of_two(engine: &mut LayoutEngine) -> (NodeId, NodeId, NodeId) {
    let first = sized(engine, 50.0);
    let second = sized(engine, 50.0);
    let row = engine
        .new_container(
            LayoutStyle::new().flex_row().width(WIDTH).height(20.0),
            &[first, second],
        )
        .unwrap();
    (row, first, second)
}

/// The two rows of a right-to-left surface, one inside a box that says left to right: `(root, inner row's first, outer row's first)`.
fn rows_inside_and_outside_a_left_to_right_box(
    engine: &mut LayoutEngine,
) -> (NodeId, NodeId, NodeId, NodeId) {
    engine.set_direction(Direction::Rtl);
    let (inner, inner_first, _) = row_of_two(engine);
    let island = engine
        .new_container(LayoutStyle::new().flex_column().width(WIDTH), &[inner])
        .unwrap();
    engine.set_own_direction(island, Some(Direction::Ltr));
    let (outer, outer_first, _) = row_of_two(engine);
    let root = engine
        .new_container(
            LayoutStyle::new().flex_column().width(WIDTH),
            &[island, outer],
        )
        .unwrap();
    (root, island, inner_first, outer_first)
}

/// A box that says its own direction lays out everything beneath it in that direction, while the rows beside it keep the surface's.
#[test]
fn a_row_beneath_a_box_with_its_own_direction_follows_that_box() {
    let mut engine = LayoutEngine::new();
    let (root, island, inner_first, outer_first) =
        rows_inside_and_outside_a_left_to_right_box(&mut engine);
    lay_out(&mut engine, root);
    assert_eq!(engine.layout(inner_first).unwrap().x, 0.0);
    assert_eq!(engine.layout(outer_first).unwrap().x, WIDTH - 50.0);
    assert_eq!(engine.direction_at(inner_first), Direction::Ltr);
    assert_eq!(engine.direction_at(island), Direction::Ltr);
    assert_eq!(engine.direction_at(outer_first), Direction::Rtl);
}

/// A box's own direction outlasts a flip of the surface's, and handing it back lets everything beneath it follow the surface again.
#[test]
fn a_boxs_own_direction_holds_through_a_flip_until_it_is_handed_back() {
    let mut engine = LayoutEngine::new();
    let (root, island, inner_first, _) = rows_inside_and_outside_a_left_to_right_box(&mut engine);
    engine.set_direction(Direction::Ltr);
    engine.set_direction(Direction::Rtl);
    engine.mark_dirty(root).unwrap();
    lay_out(&mut engine, root);
    assert_eq!(engine.layout(inner_first).unwrap().x, 0.0);

    engine.set_own_direction(island, None);
    engine.mark_dirty(root).unwrap();
    lay_out(&mut engine, root);
    assert_eq!(engine.layout(inner_first).unwrap().x, WIDTH - 50.0);
}

/// A row moved out from under a box with its own direction takes the direction of the place it moves to, and one moved under it takes the box's.
#[test]
fn a_row_moved_across_a_box_with_its_own_direction_follows_where_it_lands() {
    let mut engine = LayoutEngine::new();
    engine.set_direction(Direction::Rtl);
    let (row, first, _) = row_of_two(&mut engine);
    let island = engine
        .new_container(LayoutStyle::new().flex_column().width(WIDTH), &[])
        .unwrap();
    engine.set_own_direction(island, Some(Direction::Ltr));
    let elsewhere = engine
        .new_container(LayoutStyle::new().flex_column().width(WIDTH), &[])
        .unwrap();
    let root = engine
        .new_container(
            LayoutStyle::new().flex_column().width(WIDTH),
            &[island, elsewhere],
        )
        .unwrap();

    engine.add_child(island, row).unwrap();
    lay_out(&mut engine, root);
    assert_eq!(engine.layout(first).unwrap().x, 0.0);

    engine.set_children(island, &[]).unwrap();
    engine.set_children(elsewhere, &[row]).unwrap();
    lay_out(&mut engine, root);
    assert_eq!(engine.layout(first).unwrap().x, WIDTH - 50.0);
}

/// Logical padding resolves against the box's own direction: its start is the left edge in a left-to-right box of a right-to-left surface.
#[test]
fn a_boxs_start_padding_sits_on_the_start_of_its_own_direction() {
    let mut engine = LayoutEngine::new();
    engine.set_direction(Direction::Rtl);
    let child = sized(&mut engine, 50.0);
    let padded = engine
        .new_container(
            LayoutStyle::new()
                .flex_column()
                .width(WIDTH)
                .align(AlignItems::START)
                .pad_start(12.0),
            &[child],
        )
        .unwrap();
    engine.set_own_direction(padded, Some(Direction::Ltr));
    lay_out(&mut engine, padded);
    assert_eq!(engine.layout(child).unwrap().x, 12.0);
}

#[test]
fn flipping_the_direction_redirects_every_box_whose_css_it_rewrote() {
    let mut engine = LayoutEngine::new();
    let item = sized(&mut engine, 50.0);
    let row = engine
        .new_container(LayoutStyle::row().width(WIDTH), &[item])
        .unwrap();
    let ltr = engine.new_leaf(LayoutStyle::new().width(10.0)).unwrap();
    engine.set_own_direction(ltr, Some(Direction::Ltr));
    let root = engine
        .new_container(LayoutStyle::column(), &[row, ltr])
        .unwrap();
    lay_out(&mut engine, root);
    let _ = engine.take_redirected();

    engine.set_direction(Direction::Rtl);
    let redirected = engine.take_redirected();
    assert!(
        [root, row, item]
            .iter()
            .all(|node| redirected.contains(node)),
        "every box now said right to left is redirected: {redirected:?}"
    );
    assert!(
        !redirected.contains(&ltr),
        "a box keeping a direction of its own is not"
    );
    engine.set_direction(Direction::Rtl);
    assert!(
        engine.take_redirected().is_empty(),
        "the same direction again rewrites nothing"
    );
}

/// A margin the box holding a node places on its leading edge, a gap or the overlap of joined frames, adds to the clearance the node declares there rather than taking its place, in either direction.
#[test]
fn a_leading_margin_adds_to_the_margin_the_node_declares_on_that_edge() {
    for (direction, x) in [
        (Direction::Ltr, 50.0 + 4.0 - 1.0),
        (Direction::Rtl, WIDTH - 50.0 - 4.0 + 1.0 - 30.0),
    ] {
        let mut engine = LayoutEngine::new();
        engine.set_direction(direction);
        let first = sized(&mut engine, 50.0);
        let second = engine
            .new_leaf(
                LayoutStyle::new()
                    .width(30.0)
                    .height(20.0)
                    .margin_start(4.0),
            )
            .unwrap();
        let row = engine
            .new_container(LayoutStyle::new().flex_row().width(WIDTH), &[first, second])
            .unwrap();
        engine.set_leading_margin(second, true, -1.0);
        lay_out(&mut engine, row);
        assert_eq!(engine.layout(second).unwrap().x, x, "{direction:?}");
    }
}

/// A box says what direction it reads in for as long as whoever said it lives, which may outlast the box.
#[test]
fn a_freed_node_takes_no_direction() {
    let mut engine = LayoutEngine::new();
    let child = sized(&mut engine, 50.0);
    let row = engine
        .new_container(LayoutStyle::new().flex_row(), &[child])
        .unwrap();
    engine.set_own_direction(row, Some(Direction::Rtl));
    engine.remove(row);
    engine.set_own_direction(row, None);
    assert_eq!(engine.children(row), []);
}
