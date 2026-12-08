use geometry_core::Rect;
use layout_core::{LayoutStyle, SizeDimension};
use std::num::NonZeroU64;

use super::*;

// These hang rather than fail when the guard is gone, which is how the bug reached a desktop.
#[test]
fn an_overlay_is_refused_a_host_that_sits_inside_it() {
    reset_layout_runtime();
    let inner = new_container(LayoutStyle::new(), &[]).unwrap();
    let content = new_container(LayoutStyle::new(), &[inner]).unwrap();
    // What auto-detection can leave behind once a sub-root of the overlay has been laid out on its own.
    set_overlay_host(inner);

    assert!(
        !attach_overlay(content),
        "a host beneath the content it would carry closes a parent cycle"
    );
    assert_eq!(
        parent(content),
        None,
        "a refused attach leaves the content parentless rather than half-linked"
    );
}

#[test]
fn a_child_that_holds_its_new_parent_is_refused_and_left_where_it_was() {
    reset_layout_runtime();
    let inner = new_container(LayoutStyle::new(), &[]).unwrap();
    let outer = new_container(LayoutStyle::new(), &[inner]).unwrap();
    let holder = new_container(LayoutStyle::new(), &[outer]).unwrap();

    assert!(set_children(inner, &[outer]).is_err());
    assert_eq!(parent(outer), Some(holder));
    assert_eq!(children(holder), vec![outer]);
    assert_eq!(children(inner), Vec::<NodeId>::new());
}

#[test]
fn scroll_content_and_what_its_host_held_before_hang_from_nothing() {
    reset_layout_runtime();
    let content = new_container(LayoutStyle::new(), &[]).unwrap();
    let before = new_container(LayoutStyle::new(), &[]).unwrap();
    let host = new_container(LayoutStyle::new(), &[before]).unwrap();
    let _elsewhere = new_container(LayoutStyle::new(), &[content]).unwrap();

    set_scroll_content(host, content).unwrap();

    assert_eq!(
        parent(content),
        None,
        "a scroll's content is a root of its own"
    );
    assert_eq!(
        parent(before),
        None,
        "what the host held before is held no longer"
    );
}

#[test]
fn removing_a_node_leaves_no_link_pointing_at_it() {
    reset_layout_runtime();
    let child = new_container(LayoutStyle::new(), &[]).unwrap();
    let host = new_container(LayoutStyle::new(), &[child]).unwrap();
    assert_eq!(parent(child), Some(host));

    remove_node(host);

    assert_eq!(
        parent(child),
        None,
        "a link to a freed node outlives it and then names whatever reuses the id"
    );
}

#[test]
fn a_cycle_in_the_parent_links_ends_the_climb_instead_of_spinning() {
    reset_layout_runtime();
    let a = new_container(LayoutStyle::new(), &[]).unwrap();
    let b = new_container(LayoutStyle::new(), &[]).unwrap();
    let unrelated = new_container(LayoutStyle::new(), &[]).unwrap();
    with_parents(|p| {
        p.insert(a, b);
        p.insert(b, a);
    });

    let climbed: Vec<_> = ancestors(a).collect();
    assert!(
        climbed.iter().all(|node| *node == a || *node == b),
        "the climb stays inside the cycle it found: {climbed:?}"
    );
    assert!(
        !is_descendant_of(a, unrelated),
        "a question asked from inside a cycle answers instead of hanging"
    );
}

// Regression: taffy 0.11 measured a `max-width` box at its uncapped one-line intrinsic width, so this crate pinned every capped box to its resolved width and laid out a second time. That pass went with taffy 0.13; `telar/src/max_width_wrapping.test.rs` covers the same case through the real stack.
#[test]
fn a_maxwidth_box_measures_its_content_at_the_capped_width() {
    reset_layout_runtime();
    const TOTAL: f32 = 1200.0;
    const LINE: f32 = 20.0;
    let measure: layout_core::MeasureFn = Box::new(|available: layout_core::MeasureInput| {
        let width = match available.width {
            AvailableSpace::Definite(width) if width > 0.0 => width,
            _ => TOTAL,
        };
        (width, (TOTAL / width).ceil() * LINE)
    });
    let (text, text_rect) = new_measured_leaf(LayoutStyle::new(), measure).unwrap();
    let box_node =
        new_container(LayoutStyle::new().flex_column().max_width(400.0), &[text]).unwrap();
    let root = new_container(LayoutStyle::new().flex_column(), &[box_node]).unwrap();
    let box_rect = track_layout(box_node).unwrap();

    compute_layout(
        root,
        AvailableSpace::Definite(1000.0),
        AvailableSpace::Definite(1000.0),
    )
    .unwrap();

    assert_eq!(text_rect.get().width, 400.0);
    assert_eq!(
        box_rect.get().height,
        3.0 * LINE,
        "the box has to reserve the height its content takes at the width it was capped to"
    );
}

#[test]
fn maxwidth_box_reserves_height_for_wrapped_content() {
    reset_layout_runtime();
    let mut items = Vec::new();
    for _ in 0..4 {
        let (n, _) = new_leaf(
            LayoutStyle::new()
                .width(200.0)
                .height(100.0)
                .min_width(200.0)
                .flex_grow(1.0),
        )
        .unwrap();
        items.push(n);
    }
    let row = new_container(LayoutStyle::new().flex_row().flex_wrap().gap(24.0), &items).unwrap();
    let boxed = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0))
            .max_width(500.0),
        &[row],
    )
    .unwrap();
    let page = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0)),
        &[boxed],
    )
    .unwrap();
    compute_layout(
        page,
        AvailableSpace::Definite(900.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let box_rect = track_layout(boxed).unwrap().get();
    let row_rect = track_layout(row).unwrap().get();
    assert!(
        (box_rect.width - 500.0).abs() < 1.0,
        "box not capped: {box_rect:?}"
    );
    assert!(
        row_rect.height >= 200.0,
        "row did not wrap to 2 lines: {row_rect:?}"
    );
    assert!(
        box_rect.height >= row_rect.height - 0.5,
        "box too short for wrapped content: box={box_rect:?} row={row_rect:?}"
    );
}

#[test]
fn wrapped_flex_row_reserves_height_for_all_lines() {
    reset_layout_runtime();
    let mut cards = Vec::new();
    for _ in 0..4 {
        let (n, _) = new_leaf(
            LayoutStyle::new()
                .min_width(260.0)
                .height(100.0)
                .flex_grow(1.0),
        )
        .unwrap();
        cards.push(n);
    }
    let row = new_container(LayoutStyle::new().flex_row().flex_wrap().gap(24.0), &cards).unwrap();
    let (marker, _) = new_leaf(LayoutStyle::new().height(50.0)).unwrap();
    let col = new_container(LayoutStyle::new().flex_column().gap(20.0), &[row, marker]).unwrap();
    compute_layout(
        col,
        AvailableSpace::Definite(900.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let row_rect = track_layout(row).unwrap().get();
    let marker_rect = track_layout(marker).unwrap().get();
    assert!(
        row_rect.height >= 220.0,
        "wrapped row height {} should cover 2 lines (~224)",
        row_rect.height
    );
    assert!(
        marker_rect.y >= row_rect.y + row_rect.height - 0.5,
        "marker overlaps wrapped row: row.y={} row.h={} marker.y={}",
        row_rect.y,
        row_rect.height,
        marker_rect.y
    );
}

#[test]
fn wrapped_content_sized_cards_reserve_height() {
    reset_layout_runtime();
    let mut cards = Vec::new();
    for _ in 0..4 {
        let (inner, _) = new_leaf(LayoutStyle::new().height(100.0)).unwrap();
        let card = new_container(
            LayoutStyle::new()
                .flex_column()
                .min_width(260.0)
                .flex_grow(1.0),
            &[inner],
        )
        .unwrap();
        cards.push(card);
    }
    let row = new_container(LayoutStyle::new().flex_row().flex_wrap().gap(24.0), &cards).unwrap();
    let (marker, _) = new_leaf(LayoutStyle::new().height(50.0)).unwrap();
    let col = new_container(LayoutStyle::new().flex_column().gap(20.0), &[row, marker]).unwrap();
    compute_layout(
        col,
        AvailableSpace::Definite(900.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let row_rect = track_layout(row).unwrap().get();
    let marker_rect = track_layout(marker).unwrap().get();
    assert!(
        row_rect.height >= 220.0,
        "wrapped content-sized row height {} should cover 2 lines (~224)",
        row_rect.height
    );
    assert!(
        marker_rect.y >= row_rect.y + row_rect.height - 0.5,
        "marker overlaps row: row.y={} row.h={} marker.y={}",
        row_rect.y,
        row_rect.height,
        marker_rect.y
    );
}

#[test]
fn maxwidth_box_stable_across_recompute() {
    reset_layout_runtime();
    let mut items = Vec::new();
    for _ in 0..4 {
        let (n, _) = new_leaf(
            LayoutStyle::new()
                .width(200.0)
                .height(100.0)
                .min_width(200.0)
                .flex_grow(1.0),
        )
        .unwrap();
        items.push(n);
    }
    let row = new_container(LayoutStyle::new().flex_row().flex_wrap().gap(24.0), &items).unwrap();
    let boxed = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0))
            .max_width(500.0),
        &[row],
    )
    .unwrap();
    let page = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0)),
        &[boxed],
    )
    .unwrap();

    let space = (AvailableSpace::Definite(900.0), AvailableSpace::MaxContent);
    compute_layout(page, space.0, space.1).unwrap();
    let first = track_layout(boxed).unwrap().get();

    mark_dirty(page).unwrap();
    compute_layout(page, space.0, space.1).unwrap();
    let second = track_layout(boxed).unwrap().get();

    assert!(
        (second.width - 500.0).abs() < 1.0,
        "box not capped on recompute: {second:?}"
    );
    assert!(
        (first.width - second.width).abs() < 0.5 && (first.height - second.height).abs() < 0.5,
        "box layout drifted across recompute: first={first:?} second={second:?}"
    );
}

#[test]
fn hidden_maxwidth_box_stays_hidden_after_a_resize() {
    reset_layout_runtime();
    let mut items = Vec::new();
    for _ in 0..4 {
        let (n, _) = new_leaf(
            LayoutStyle::new()
                .width(200.0)
                .height(100.0)
                .min_width(200.0)
                .flex_grow(1.0),
        )
        .unwrap();
        items.push(n);
    }
    let row = new_container(LayoutStyle::new().flex_row().flex_wrap().gap(24.0), &items).unwrap();
    let boxed = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0))
            .max_width(500.0),
        &[row],
    )
    .unwrap();
    let page = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0)),
        &[boxed],
    )
    .unwrap();

    compute_layout(
        page,
        AvailableSpace::Definite(900.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();

    set_display(boxed, false);
    mark_dirty(page).unwrap();
    assert!(is_hidden(boxed), "hidden right after set_display");

    compute_layout(
        page,
        AvailableSpace::Definite(700.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert!(
        is_hidden(boxed),
        "resize must not revert the out-of-band hide"
    );
}

/// **A style that says «shown» is heard, however the node was hidden before.** The declared answer and the out-of-band one used to be one flag OR-ed into whatever came next, so a node taken out of flow once could never be put back by a style — which is what a `shown:` re-resolved from what it reads does on every change. The out-of-band answer still survives a restyle, because a fresh style cannot know it was ever given.
#[test]
fn a_style_may_show_what_a_style_hid_and_may_not_show_what_set_display_hid() {
    reset_layout_runtime();
    let node = new_container(
        LayoutStyle::new().width(100.0).height(10.0).shown(false),
        &[],
    )
    .unwrap();
    let page = new_container(LayoutStyle::new().flex_column().width(200.0), &[node]).unwrap();
    compute_layout(
        page,
        AvailableSpace::Definite(200.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert!(is_hidden(node), "the style declared it out of flow");

    set_layout_style(
        node,
        LayoutStyle::new().width(100.0).height(10.0).shown(true),
    )
    .unwrap();
    compute_layout(
        page,
        AvailableSpace::Definite(200.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert!(
        !is_hidden(node),
        "and the next style put it back, which is what a re-resolved `shown:` asks for"
    );

    set_display(node, false);
    set_layout_style(
        node,
        LayoutStyle::new().width(100.0).height(10.0).shown(true),
    )
    .unwrap();
    compute_layout(
        page,
        AvailableSpace::Definite(200.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert!(
        is_hidden(node),
        "an out-of-band hide is nobody else's to lift: the style never knew about it"
    );
}

#[test]
fn auto_root_fills_definite_width() {
    reset_layout_runtime();
    let (child, _) = new_leaf(LayoutStyle::new().height(40.0)).unwrap();
    let page = new_container(LayoutStyle::new().flex_column(), &[child]).unwrap();
    compute_layout(
        page,
        AvailableSpace::Definite(1000.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let w = track_layout(page).unwrap().get().width;
    assert!(
        (w - 1000.0).abs() < 1.0,
        "auto root did not fill width: {w}"
    );
}

#[test]
fn hidden_child_collapses_to_zero_rect() {
    reset_layout_runtime();
    let (a, _) = new_leaf(LayoutStyle::new().width(50.0).height(30.0)).unwrap();
    let (b, b_rect) = new_leaf(LayoutStyle::new().width(50.0).height(30.0)).unwrap();
    let root = new_container(LayoutStyle::new().flex_column(), &[a, b]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    assert!(b_rect.get().height > 0.0, "b should start visible");

    set_display(b, false);
    mark_dirty(root).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let r = b_rect.get();
    assert_eq!(
        (r.width, r.height),
        (0.0, 0.0),
        "hidden child not collapsed: {r:?}"
    );
}

#[test]
fn hidden_subtree_collapses_descendants() {
    reset_layout_runtime();
    let (grandchild, gc_rect) = new_leaf(LayoutStyle::new().width(40.0).height(20.0)).unwrap();
    let section = new_container(LayoutStyle::new().flex_column(), &[grandchild]).unwrap();
    let root = new_container(LayoutStyle::new().flex_column(), &[section]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    assert!(gc_rect.get().width > 0.0, "grandchild should start visible");

    set_display(section, false);
    mark_dirty(root).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let r = gc_rect.get();
    assert_eq!(
        (r.width, r.height),
        (0.0, 0.0),
        "descendant of hidden section not collapsed: {r:?}"
    );
}

#[test]
fn auto_root_with_max_width_fills_capped() {
    reset_layout_runtime();
    let (child, _) = new_leaf(LayoutStyle::new().height(40.0)).unwrap();
    let page = new_container(LayoutStyle::new().flex_column().max_width(600.0), &[child]).unwrap();
    compute_layout(
        page,
        AvailableSpace::Definite(1000.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let w = track_layout(page).unwrap().get().width;
    assert!((w - 600.0).abs() < 1.0, "capped fill failed: {w}");
    compute_layout(
        page,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let w = track_layout(page).unwrap().get().width;
    assert!((w - 400.0).abs() < 1.0, "sub-cap fill failed: {w}");
}

#[test]
fn centered_capped_column_tracks_width() {
    reset_layout_runtime();
    let (child, _) = new_leaf(LayoutStyle::new().height(40.0)).unwrap();
    let inner = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0))
            .max_width(960.0),
        &[child],
    )
    .unwrap();
    let outer = new_container(
        LayoutStyle::new()
            .flex_column()
            .align_items(layout_core::AlignItems::CENTER),
        &[inner],
    )
    .unwrap();
    let inner_rect = track_layout(inner).unwrap();
    let outer_rect = track_layout(outer).unwrap();
    compute_layout(
        outer,
        AvailableSpace::Definite(1400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert!(
        (outer_rect.get().width - 1400.0).abs() < 1.0,
        "outer fill: {}",
        outer_rect.get().width
    );
    assert!(
        (inner_rect.get().width - 960.0).abs() < 1.0,
        "inner cap: {}",
        inner_rect.get().width
    );
    assert!(
        (inner_rect.get().x - 220.0).abs() < 1.0,
        "inner centered: {}",
        inner_rect.get().x
    );
    compute_layout(
        outer,
        AvailableSpace::Definite(700.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert!(
        (inner_rect.get().width - 700.0).abs() < 1.0,
        "inner tracks narrow: {}",
        inner_rect.get().width
    );
    assert!(
        inner_rect.get().x.abs() < 1.0,
        "no margin when full: {}",
        inner_rect.get().x
    );
}

// set_min_height grows a content-measured leaf to fill a viewport it would otherwise underflow (the notebook editor's fill-the-viewport trick); a leaf whose content already exceeds the floor is untouched.
#[test]
fn set_min_height_grows_short_measured_leaf() {
    reset_layout_runtime();
    let (leaf, rect) = new_measured_leaf(
        LayoutStyle::new().width(SizeDimension::Percent(1.0)),
        Box::new(|_w| (0.0, 20.0)),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0)),
        &[leaf],
    )
    .unwrap();
    let space = (AvailableSpace::Definite(300.0), AvailableSpace::MaxContent);
    compute_layout(root, space.0, space.1).unwrap();
    assert!(
        (rect.get().height - 20.0).abs() < 0.5,
        "starts at its content height: {:?}",
        rect.get()
    );

    set_min_height(leaf, 200.0);
    compute_layout(root, space.0, space.1).unwrap();
    assert!(
        (rect.get().height - 200.0).abs() < 0.5,
        "min_height fills the short leaf: {:?}",
        rect.get()
    );

    set_min_height(leaf, 0.0);
    compute_layout(root, space.0, space.1).unwrap();
    assert!(
        (rect.get().height - 20.0).abs() < 0.5,
        "a zero floor restores the content height: {:?}",
        rect.get()
    );
}

// Regression: set_layout_style (what a styled_by closure calls on every reactive re-run) used to overwrite the node's whole style, discarding an unrelated out-of-band set_min_height. No max_width involved.
#[test]
fn min_height_survives_a_later_set_layout_style() {
    reset_layout_runtime();
    let (leaf, rect) = new_measured_leaf(
        LayoutStyle::new().width(SizeDimension::Percent(1.0)),
        Box::new(|_w| (0.0, 20.0)),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0)),
        &[leaf],
    )
    .unwrap();
    let space = (AvailableSpace::Definite(300.0), AvailableSpace::MaxContent);
    compute_layout(root, space.0, space.1).unwrap();

    set_min_height(leaf, 200.0);
    compute_layout(root, space.0, space.1).unwrap();
    assert!(
        (rect.get().height - 200.0).abs() < 0.5,
        "min_height applied: {:?}",
        rect.get()
    );

    set_layout_style(leaf, LayoutStyle::new().width(SizeDimension::Percent(1.0))).unwrap();
    compute_layout(root, space.0, space.1).unwrap();
    assert!(
        (rect.get().height - 200.0).abs() < 0.5,
        "min_height survives a later set_layout_style: {:?}",
        rect.get()
    );
}

#[test]
fn ctx_register_leaf_returns_ok() {
    reset_layout_runtime();
    let result = new_leaf(LayoutStyle::new());
    assert!(result.is_ok(), "registering a leaf in a fresh runtime");
}

#[test]
fn ctx_new_container_returns_ok() {
    reset_layout_runtime();
    let leaf_result = new_leaf(LayoutStyle::new());
    assert!(leaf_result.is_ok(), "the child leaf builds");
    let (leaf, _) = leaf_result.unwrap();
    let container_result = new_container(LayoutStyle::new(), &[leaf]);
    assert!(container_result.is_ok(), "and the container that holds it");
}

#[test]
fn ctx_register_leaf_returns_zero_rect() {
    reset_layout_runtime();
    let (_node, rect) = new_leaf(LayoutStyle::new()).unwrap();
    assert_eq!(rect.get(), Rect::default());
}

#[test]
fn ctx_compute_updates_rect() {
    reset_layout_runtime();
    let (leaf, rect) = new_leaf(LayoutStyle::new().width(100.0).height(50.0)).unwrap();
    let root = new_container(
        LayoutStyle::new().flex_row().width(200.0).height(100.0),
        &[leaf],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    assert_eq!(rect.get().width, 100.0);
    assert_eq!(rect.get().height, 50.0);
}

#[test]
fn setting_the_direction_signal_reaches_the_engine_on_the_next_layout_pass() {
    reset_layout_runtime();
    crate::set_direction(i18n_core::Direction::Ltr);
    let (first, first_rect) = new_leaf(LayoutStyle::new().width(40.0).height(10.0)).unwrap();
    let (second, second_rect) = new_leaf(LayoutStyle::new().width(40.0).height(10.0)).unwrap();
    let root = new_container(
        LayoutStyle::new().flex_row().width(200.0).height(100.0),
        &[first, second],
    )
    .unwrap();
    let space = || {
        (
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(100.0),
        )
    };
    let (w, h) = space();
    compute_layout(root, w, h).unwrap();
    assert_eq!(first_rect.get().x, 0.0);
    assert_eq!(second_rect.get().x, 40.0);

    crate::set_direction(i18n_core::Direction::Rtl);
    mark_dirty(root).unwrap();
    let (w, h) = space();
    compute_layout(root, w, h).unwrap();
    assert_eq!(first_rect.get().x, 160.0, "the row now starts at the right");
    assert_eq!(second_rect.get().x, 120.0);
    crate::set_direction(i18n_core::Direction::Ltr);
}

// An overlay's content, attached to the host, fills the viewport — not the small box it was declared in.
#[test]
fn attached_overlay_fills_host_viewport_not_its_small_parent() {
    reset_layout_runtime();
    let (small, _) = new_leaf(LayoutStyle::new().width(50.0).height(50.0)).unwrap();
    let root = new_container(LayoutStyle::new().flex_column(), &[small]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();

    let (inner, inner_rect) = new_leaf(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
    )
    .unwrap();
    let content = new_container(LayoutStyle::new().absolute_fill(), &[inner]).unwrap();
    assert!(
        attach_overlay(content),
        "the host must be set after the first compute"
    );
    relayout_if_dirty();

    let r = inner_rect.get();
    assert!(
        (r.width - 800.0).abs() < 0.5 && (r.height - 600.0).abs() < 0.5,
        "an overlay fills the viewport, not its 50px parent: {r:?}"
    );

    detach_overlay(content);
    remove_node(content);
    relayout_if_dirty();
}

fn viewport_filling_content() -> (NodeId, RwSignal<Rect>) {
    let (inner, inner_rect) = new_leaf(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
    )
    .unwrap();
    let content = new_container(LayoutStyle::new().absolute_fill(), &[inner]).unwrap();
    (content, inner_rect)
}

#[test]
fn an_overlay_opened_before_any_host_waits_for_the_first_layout_pass() {
    reset_layout_runtime();
    let (content, inner_rect) = viewport_filling_content();
    assert!(
        attach_overlay(content),
        "an overlay built open, with its tree, is taken rather than left in the flow"
    );
    assert_eq!(parent(content), None, "there is no host to hang from yet");

    let (small, _) = new_leaf(LayoutStyle::new().width(50.0).height(50.0)).unwrap();
    let root = new_container(LayoutStyle::new().flex_column(), &[small]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();

    assert_eq!(parent(content), Some(root));
    assert_eq!(inner_rect.get(), Rect::new(0.0, 0.0, 800.0, 600.0));
}

#[test]
fn a_host_whose_own_children_change_keeps_the_overlays_it_carries() {
    reset_layout_runtime();
    let (small, _) = new_leaf(LayoutStyle::new().width(50.0).height(50.0)).unwrap();
    let root = new_container(LayoutStyle::new().flex_column(), &[small]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();
    let (content, inner_rect) = viewport_filling_content();
    assert!(attach_overlay(content));

    let (placeholder, _) = new_leaf(LayoutStyle::new()).unwrap();
    set_children(root, &[small, placeholder]).unwrap();
    relayout_if_dirty();

    assert_eq!(parent(content), Some(root));
    assert_eq!(inner_rect.get(), Rect::new(0.0, 0.0, 800.0, 600.0));

    detach_overlay(content);
    set_children(root, &[small]).unwrap();
    assert_eq!(
        children(root),
        vec![small],
        "a detached overlay is not kept"
    );
}

#[test]
fn a_pinned_host_takes_the_overlays_waiting_for_one() {
    reset_layout_runtime();
    let (content, _) = viewport_filling_content();
    assert!(attach_overlay(content));
    let layer = new_container(LayoutStyle::new().absolute_fill(), &[]).unwrap();

    set_overlay_host(layer);

    assert_eq!(parent(content), Some(layer));
}

#[test]
fn an_overlay_closed_while_waiting_is_never_attached() {
    reset_layout_runtime();
    let (content, _) = viewport_filling_content();
    assert!(attach_overlay(content));
    detach_overlay(content);

    let root = new_container(LayoutStyle::new(), &[]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();

    assert_eq!(parent(content), None);
}

#[test]
fn a_freed_host_is_forgotten_so_the_next_tree_hosts_its_own_overlays() {
    reset_layout_runtime();
    let old = new_container(LayoutStyle::new(), &[]).unwrap();
    compute_layout(
        old,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();
    remove_node(old);

    let (content, _) = viewport_filling_content();
    assert!(attach_overlay(content));
    assert_eq!(parent(content), None, "the freed root hosts nothing");
    let root = new_container(LayoutStyle::new(), &[]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();

    assert_eq!(parent(content), Some(root));
}

// Reproduces the sandbox shell's coordinate trap: a `[sidebar | content]` window root, then the `content` computed AGAIN as its own root (for scroll-height measurement) — which rewrites the content subtree's rect signals to content-local coords. `absolute_rect` must still report a trigger's WINDOW-absolute position (past the sidebar), so a hoisted dropdown anchors correctly instead of landing over the sidebar.
#[test]
fn absolute_rect_stays_window_absolute_across_a_separate_content_root() {
    reset_layout_runtime();
    let (sidebar, _) = new_leaf(LayoutStyle::new().width(248.0).height(600.0)).unwrap();
    let (trigger, trigger_sig) = new_leaf(LayoutStyle::new().width(120.0).height(30.0)).unwrap();
    let content =
        new_container(LayoutStyle::new().flex_column().flex_grow(1.0), &[trigger]).unwrap();
    let root = new_container(LayoutStyle::new().flex_row(), &[sidebar, content]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(1000.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();
    set_overlay_host(root);
    assert!(
        (absolute_rect(trigger).unwrap().x - 248.0).abs() < 1.0,
        "abs x should be past the 248px sidebar: {:?}",
        absolute_rect(trigger)
    );

    mark_dirty(content).unwrap();
    compute_layout(
        content,
        AvailableSpace::Definite(752.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert!(
        trigger_sig.get().x < 1.0,
        "the rect signal is now content-local (~0): {:?}",
        trigger_sig.get()
    );
    assert!(
        (absolute_rect(trigger).unwrap().x - 248.0).abs() < 1.0,
        "absolute_rect must stay window-absolute across the sub-root compute: {:?}",
        absolute_rect(trigger)
    );
}

#[test]
fn removing_a_node_frees_everything_beneath_it() {
    reset_layout_runtime();
    let baseline = live_node_count();
    let (a, _) = new_leaf(LayoutStyle::new()).unwrap();
    let (b, _) = new_leaf(LayoutStyle::new()).unwrap();
    let inner = new_container(LayoutStyle::new(), &[a, b]).unwrap();
    let root = new_container(LayoutStyle::new(), &[inner]).unwrap();
    assert_eq!(live_node_count(), baseline + 4);

    remove_node(root);

    assert_eq!(live_node_count(), baseline);
    assert!(track_layout(a).is_none(), "its rect signal went with it");
    assert_eq!(parent(a), None, "and so did its parent link");
    remove_node(a);
}

#[test]
fn a_dropped_recording_frees_what_it_recorded_and_a_kept_one_does_not() {
    reset_layout_runtime();
    let baseline = live_node_count();

    let kept = record_nodes();
    let (survivor, _) = new_leaf(LayoutStyle::new()).unwrap();
    kept.keep();

    let recording = record_nodes();
    let (loose, _) = new_leaf(LayoutStyle::new()).unwrap();
    let _attached = new_container(LayoutStyle::new(), &[loose]).unwrap();
    drop(recording);

    assert_eq!(live_node_count(), baseline + 1);
    assert!(track_layout(survivor).is_some());
}

/// A build that writes a signal flushes effects elsewhere, and what those create is theirs, not the build's to free.
#[test]
fn a_recording_frees_only_what_its_owner_built() {
    reset_layout_runtime();
    let elsewhere = reactive_core::owner_scope();
    let elsewhere_id = elsewhere.id();
    drop(elsewhere);
    let baseline = live_node_count();

    let building = reactive_core::owner_scope();
    let recording = record_nodes();
    let (mine, _) = new_leaf(LayoutStyle::new()).unwrap();
    let (theirs, _) =
        reactive_core::with_owner(Some(elsewhere_id), || new_leaf(LayoutStyle::new())).unwrap();
    drop(recording);
    drop(building);

    assert!(track_layout(mine).is_none());
    assert!(track_layout(theirs).is_some());
    assert_eq!(live_node_count(), baseline + 1);
}

/// What a mounted tree frees its layout with: its owner frees none of it, so the roots it keeps have to reach every node it built, and naming a node something else frees would only free it twice.
#[test]
fn a_recording_kept_for_its_roots_names_only_the_nodes_nothing_else_frees() {
    reset_layout_runtime();
    let baseline = live_node_count();

    let recording = record_nodes();
    let (leaf, _) = new_leaf(LayoutStyle::new()).unwrap();
    let tree = new_container(LayoutStyle::new(), &[leaf]).unwrap();
    let (scroll_content, _) = new_leaf(LayoutStyle::new()).unwrap();
    let scroll = new_container(LayoutStyle::new(), &[]).unwrap();
    set_scroll_content(scroll, scroll_content).unwrap();
    let (layer, _) = new_leaf(LayoutStyle::new()).unwrap();
    free_with(layer, scroll);
    let (loose, _) = new_leaf(LayoutStyle::new()).unwrap();
    let roots = recording.keep_roots();

    assert_eq!(roots, [tree, scroll, loose]);
    for root in roots {
        remove_node(root);
    }
    assert_eq!(live_node_count(), baseline, "and they reach every node");
}

#[test]
fn an_unwind_through_a_recording_frees_what_it_recorded() {
    reset_layout_runtime();
    let baseline = live_node_count();
    let outcome = std::panic::catch_unwind(|| {
        let _recording = record_nodes();
        let _ = new_leaf(LayoutStyle::new()).unwrap();
        panic!("mid-build");
    });
    assert!(outcome.is_err());
    assert_eq!(live_node_count(), baseline);
}

/// A list elsewhere in the tree reconciles in a flush a build set off and keeps its new rows: they are that list's, and the build failing later must not free them.
#[test]
fn a_kept_inner_recording_hands_its_nodes_only_to_an_enclosing_recording_that_owns_them() {
    reset_layout_runtime();
    let elsewhere = reactive_core::owner_scope();
    let baseline = live_node_count();

    let building = reactive_core::owner_scope();
    let outer = record_nodes();
    let (theirs, _) = reactive_core::with_owner(Some(elsewhere.id()), || {
        let inner = record_nodes();
        let created = new_leaf(LayoutStyle::new()).unwrap();
        inner.keep();
        created
    });
    let inner = record_nodes();
    let (mine, _) = new_leaf(LayoutStyle::new()).unwrap();
    inner.keep();
    drop(outer);
    drop(building);

    assert!(
        track_layout(mine).is_none(),
        "a kept row of the failed build goes with it"
    );
    assert!(
        track_layout(theirs).is_some(),
        "a row another list kept stays"
    );
    assert_eq!(live_node_count(), baseline + 1);
    drop(elsewhere);
}

/// Node ids are per surface, so a recording opened on one surface must not free an id minted on another — it names a different node there.
#[test]
fn a_recording_never_frees_a_node_built_on_another_surface() {
    use reactive_core::{SurfaceHandle, enter_surface, with_current_surface};

    type Worlds = (LayoutContext, ParentsContext);
    fn enter(handle: SurfaceHandle, worlds: &Worlds, run: &mut dyn FnMut()) {
        with_current_surface(Some(handle), || {
            worlds.0.with_entered(|| worlds.1.with_entered(run))
        });
    }
    let (a, b) = (handle(1), handle(2));
    let a_worlds: &'static Worlds =
        Box::leak(Box::new((LayoutContext::new(), ParentsContext::new())));
    let b_worlds: &'static Worlds =
        Box::leak(Box::new((LayoutContext::new(), ParentsContext::new())));
    reactive_core::set_surface_enter_hook(move |handle, run| match handle {
        h if h == Some(a) => enter(a, a_worlds, run),
        h if h == Some(b) => enter(b, b_worlds, run),
        _ => run(),
    });

    let (b_loose, b_kept) = enter_surface(Some(a), || {
        let (a_survivor, _) = new_leaf(LayoutStyle::new()).unwrap();
        let recording = record_nodes();
        let (b_loose, b_kept) = enter_surface(Some(b), || {
            let (loose, _) = new_leaf(LayoutStyle::new()).unwrap();
            let inner = record_nodes();
            let (kept, _) = new_leaf(LayoutStyle::new()).unwrap();
            inner.keep();
            (loose, kept)
        });
        let (a_failed, _) = new_leaf(LayoutStyle::new()).unwrap();
        drop(recording);

        assert!(track_layout(a_survivor).is_some());
        assert!(track_layout(a_failed).is_none());
        assert_eq!(live_node_count(), 1);
        (b_loose, b_kept)
    });
    enter_surface(Some(b), || {
        assert!(track_layout(b_loose).is_some());
        assert!(track_layout(b_kept).is_some());
        assert_eq!(live_node_count(), 2);
    });
}

#[test]
fn a_sub_root_under_a_fixed_size_parent_is_laid_out_as_asked() {
    reset_layout_runtime();
    let (leaf, leaf_rect) = new_leaf(LayoutStyle::new().width(40.0).height(10.0)).unwrap();
    let content = new_container(LayoutStyle::new().flex_column(), &[leaf]).unwrap();
    let frame = new_container(
        LayoutStyle::new()
            .width(300.0)
            .height(200.0)
            .padding_all(10.0),
        &[content],
    )
    .unwrap();
    let frame_rect = track_layout(frame).unwrap();
    let content_rect = track_layout(content).unwrap();

    compute_layout(
        content,
        AvailableSpace::Definite(80.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();

    assert_eq!(content_rect.get(), Rect::new(0.0, 0.0, 80.0, 30.0));
    assert_eq!(leaf_rect.get(), Rect::new(0.0, 0.0, 40.0, 10.0));
    assert_eq!(
        frame_rect.get(),
        Rect::default(),
        "the fixed-size parent was laid out in place of the root that was asked for"
    );
}

#[test]
fn a_resize_relays_out_a_surface_fraction_without_anyone_marking_it() {
    reset_layout_runtime();
    crate::set_surface_size(geometry_core::Size::new(1000.0, 800.0));
    let (half, half_rect) = new_leaf(
        LayoutStyle::new()
            .width(SizeDimension::SurfaceWidth(0.5))
            .height(SizeDimension::SurfaceHeight(0.1)),
    )
    .unwrap();
    let root = new_container(LayoutStyle::new().flex_column(), &[half]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(1000.0),
        AvailableSpace::Definite(800.0),
    )
    .unwrap();
    assert_eq!(half_rect.get().width, 500.0);
    assert_eq!(half_rect.get().height, 80.0);

    crate::set_surface_size(geometry_core::Size::new(600.0, 400.0));
    relayout_if_dirty();
    assert_eq!(
        half_rect.get().width,
        300.0,
        "the root's space is unchanged, so only the surface can have moved it"
    );
    assert_eq!(half_rect.get().height, 40.0);
}

#[test]
fn a_document_hears_a_surface_fraction_as_the_pixels_it_resolved_to() {
    reset_layout_runtime();
    crate::set_surface_size(geometry_core::Size::new(1000.0, 800.0));
    let (node, _) = new_leaf(LayoutStyle::new().width(SizeDimension::SurfaceWidth(0.25))).unwrap();
    let css = declared_css(node).unwrap();
    assert!(css.as_str().contains("width:250px;"), "{css}");
}

/// A document lays text out itself, but it cannot see what a leaf that draws its own content holds, so that leaf says the size it measured to.
#[test]
fn a_document_is_told_the_size_a_drawn_leaf_measured_to_and_not_a_text_leaf() {
    reset_layout_runtime();
    let (drawn, _) = new_drawn_leaf(LayoutStyle::new(), Box::new(|_| (30.0, 128.0))).unwrap();
    let (text, _) = new_measured_leaf(LayoutStyle::new(), Box::new(|_| (30.0, 16.0))).unwrap();
    let root = new_container(LayoutStyle::new().width(200.0), &[drawn, text]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let css = declared_css(drawn).unwrap();
    assert!(
        css.as_str()
            .contains("contain:size;contain-intrinsic-size:200px 128px;"),
        "{css}"
    );
    assert!(!declared_css(text).unwrap().as_str().contains("contain"));
}

/// A document lays a box at a share of its height out at the height layout gave it, cutting off what it holds past that, and as it declared itself again once it is whole.
#[test]
fn a_document_is_told_the_height_a_box_at_a_share_of_it_was_laid_out_at() {
    reset_layout_runtime();
    let (inner, _) = new_leaf(LayoutStyle::new().height(40.0)).unwrap();
    let opening = new_container(LayoutStyle::column(), &[inner]).unwrap();
    let root = new_container(LayoutStyle::column().width(200.0), &[opening]).unwrap();
    set_height_share(opening, Some(0.25));
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let css = declared_css(opening).unwrap();
    assert!(
        css.as_str().contains("height:10px;") && css.as_str().contains("overflow:clip;"),
        "{css}"
    );

    set_height_share(opening, None);
    relayout_if_dirty();
    let css = declared_css(opening).unwrap();
    assert!(!css.as_str().contains("overflow:clip"), "{css}");
}

#[test]
fn a_new_measurement_generation_relays_measured_text_once() {
    use std::cell::Cell;
    use std::rc::Rc;

    reset_layout_runtime();
    let width = Rc::new(Cell::new(40.0_f32));
    let measured = width.clone();
    let calls = Rc::new(Cell::new(0));
    let counted = calls.clone();
    let measure: layout_core::MeasureFn = Box::new(move |_| {
        counted.set(counted.get() + 1);
        (measured.get(), 10.0)
    });
    let (text, text_rect) = new_measured_leaf(LayoutStyle::new(), measure).unwrap();
    let root = new_container(LayoutStyle::new().flex_row(), &[text]).unwrap();
    let space = AvailableSpace::Definite(500.0);
    compute_layout(root, space, space).unwrap();
    assert_eq!(text_rect.get().width, 40.0);

    width.set(90.0);
    remeasure_since(1);
    relayout_if_dirty();
    assert_eq!(text_rect.get().width, 90.0);

    let after = calls.get();
    remeasure_since(1);
    relayout_if_dirty();
    assert_eq!(
        calls.get(),
        after,
        "the same generation twice measures nothing again"
    );
}

#[test]
fn a_root_against_the_surface_is_laid_out_at_its_size_and_never_hosts_overlays() {
    reset_layout_runtime();
    crate::set_surface_size(geometry_core::Size::new(800.0, 600.0));
    let page = new_container(LayoutStyle::new(), &[]).unwrap();
    compute_layout(
        page,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();
    let (bar, _) = new_leaf(LayoutStyle::new().height(48.0)).unwrap();
    let layer = new_container(LayoutStyle::new().flex_column(), &[bar]).unwrap();
    lay_out_against_surface(layer);

    relayout_if_dirty();
    assert_eq!(
        track_layout(layer).unwrap().get(),
        Rect::new(0.0, 0.0, 800.0, 600.0)
    );
    assert_eq!(
        absolute_rect(bar),
        Some(Rect::new(0.0, 0.0, 800.0, 48.0)),
        "its positions are the surface's, as the main root's are"
    );

    let (content, _) = new_leaf(LayoutStyle::new()).unwrap();
    assert!(attach_overlay(content));
    assert_eq!(
        parent(content),
        Some(page),
        "overlays still attach to the page, though the layer was laid out after it"
    );

    remove_node(layer);
    relayout_if_dirty();
    assert!(track_layout(bar).is_none(), "freed with its root");
}

#[test]
fn a_root_held_by_a_node_is_freed_with_it_and_stops_being_laid_out() {
    reset_layout_runtime();
    let (row, _) = new_leaf(LayoutStyle::new().height(20.0)).unwrap();
    let content = new_container(LayoutStyle::new().flex_column(), &[row]).unwrap();
    let (viewport, _) = new_leaf(LayoutStyle::new()).unwrap();
    let page = new_container(LayoutStyle::new(), &[viewport]).unwrap();
    free_with(content, viewport);
    compute_layout(
        content,
        AvailableSpace::Definite(200.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let passes = layout_passes();

    mark_dirty(row).unwrap();
    set_children(page, &[]).unwrap();
    remove_node(viewport);
    relayout_if_dirty();

    assert!(track_layout(content).is_none(), "freed with its holder");
    assert!(track_layout(row).is_none(), "with everything beneath it");
    assert_eq!(layout_passes(), passes, "and no relayout reaches it again");
}

#[test]
fn a_tracked_display_wakes_its_reader_when_the_node_is_hidden_or_shown() {
    use std::cell::Cell;
    use std::rc::Rc;

    reset_layout_runtime();
    let (node, _) = new_leaf(LayoutStyle::new()).unwrap();
    let seen = Rc::new(Cell::new(None));
    let wrote = seen.clone();
    reactive_core::effect(move || wrote.set(Some(track_display_none(node))));
    assert_eq!(seen.get(), Some(false));

    set_layout_style(node, LayoutStyle::new().shown(false)).unwrap();
    assert_eq!(seen.get(), Some(true));
    set_display(node, true);
    assert_eq!(seen.get(), Some(false));
}

/// A measure runs under the runtime's borrow, so what it learns for its view waits for the pass to publish, and arrives with the rects that pass moved.
#[test]
fn what_a_measure_learns_reaches_its_signal_once_the_pass_publishes() {
    reset_layout_runtime();
    let learned = reactive_core::signal(0.0_f32);
    let measure: layout_core::MeasureFn = Box::new(move |input: layout_core::MeasureInput| {
        let width = input.containing_width.unwrap_or(0.0);
        crate::after_layout(move || learned.set(width));
        (10.0, 10.0)
    });
    let (text, _) = new_measured_leaf(LayoutStyle::new(), measure).unwrap();
    let root = new_container(LayoutStyle::new().flex_column().width(240.0), &[text]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(500.0),
        AvailableSpace::Definite(500.0),
    )
    .unwrap();
    assert_eq!(learned.peek(), 240.0);
}

/// A row sizes its items without telling them its width, so a leaf whose size is a fraction of it guesses in those probes and only hears the width in the pass that places it; asking to be measured again lays it out at what it heard before the pass publishes.
#[test]
fn a_leaf_measured_again_is_placed_by_what_it_learned_in_the_same_pass() {
    use std::cell::Cell;
    use std::rc::Rc;

    reset_layout_runtime();
    let heard = Rc::new(Cell::new(None::<f32>));
    let node_cell = Rc::new(Cell::new(None::<NodeId>));
    let measure: layout_core::MeasureFn = {
        let heard = heard.clone();
        let node_cell = node_cell.clone();
        Box::new(move |input: layout_core::MeasureInput| {
            if let Some(width) = input.containing_width
                && heard.get() != Some(width)
            {
                heard.set(Some(width));
                crate::measure_again(node_cell.get().unwrap());
            }
            (heard.get().unwrap_or(0.0) / 2.0, 10.0)
        })
    };
    let (leaf, rect) = new_measured_leaf(LayoutStyle::new(), measure).unwrap();
    node_cell.set(Some(leaf));
    let root = new_container(LayoutStyle::new().flex_row().width(400.0), &[leaf]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    assert_eq!(rect.peek().width, 200.0);
}

#[test]
fn a_relayout_hook_runs_after_the_roots_are_laid_out_until_its_handle_drops() {
    use std::cell::RefCell;

    reset_layout_runtime();
    let (leaf, rect) = new_leaf(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(10.0),
    )
    .unwrap();
    let root = new_container(LayoutStyle::new().width(100.0).height(10.0), &[leaf]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(10.0),
    )
    .unwrap();

    let seen = Rc::new(RefCell::new(Vec::new()));
    let hook = on_relayout({
        let seen = Rc::clone(&seen);
        move || seen.borrow_mut().push(rect.peek().width)
    });

    set_layout_style(root, LayoutStyle::new().width(60.0).height(10.0)).unwrap();
    relayout_if_dirty();
    assert_eq!(
        *seen.borrow(),
        [60.0],
        "the hook ran once, and after the pass that gave the leaf its new box"
    );

    drop(hook);
    relayout_if_dirty();
    assert_eq!(seen.borrow().len(), 1, "a dropped hook no longer runs");
}

#[test]
fn the_box_model_reads_the_active_surfaces_layout() {
    reset_layout_runtime();
    let (leaf, _) = new_leaf(LayoutStyle::new().padding_all(5.0).gap(2.0)).unwrap();
    compute_layout(
        leaf,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let model = box_model(leaf).unwrap();
    assert_eq!(model.padding, geometry_core::Insets::all(5.0));
    assert_eq!(model.gap, geometry_core::Size::new(2.0, 2.0));

    remove_node(leaf);
    assert_eq!(box_model(leaf), None, "a freed node answers None");
}

#[test]
fn a_detached_subtree_outlives_the_parent_it_left_and_can_hang_from_another() {
    reset_layout_runtime();
    let (leaf, _) = new_leaf(LayoutStyle::new().width(10.0).height(10.0)).unwrap();
    let moved = new_container(LayoutStyle::new(), &[leaf]).unwrap();
    let old = new_container(LayoutStyle::new(), &[moved]).unwrap();
    let new = new_container(LayoutStyle::new().padding_all(5.0), &[]).unwrap();

    detach_node(moved);
    assert_eq!(parent(moved), None);
    assert!(children(old).is_empty());

    remove_node(old);
    assert!(
        track_layout(leaf).is_some(),
        "freeing the parent it left does not free the subtree"
    );

    set_children(new, &[moved]).unwrap();
    compute_layout(
        new,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    assert_eq!(parent(moved), Some(new));
    assert_eq!(
        track_layout(moved).unwrap().get().x,
        5.0,
        "laid out where it hangs now"
    );

    detach_node(moved);
    detach_node(moved);
    assert_eq!(parent(moved), None, "detaching twice is harmless");
}

#[test]
fn a_tracked_parent_is_read_again_whenever_the_node_moves() {
    use std::cell::Cell;
    use std::rc::Rc;

    reset_layout_runtime();
    let (node, _) = new_leaf(LayoutStyle::new()).unwrap();
    let first = new_container(LayoutStyle::new(), &[node]).unwrap();
    let second = new_container(LayoutStyle::new(), &[]).unwrap();
    let seen = Rc::new(Cell::new(None));
    let runs = Rc::new(Cell::new(0));
    let (wrote, ran) = (seen.clone(), runs.clone());
    reactive_core::effect(move || {
        ran.set(ran.get() + 1);
        wrote.set(track_parent(node));
    });
    assert_eq!(seen.get(), Some(first));

    set_children(second, &[node]).unwrap();
    assert_eq!(seen.get(), Some(second), "hung somewhere else");
    detach_node(node);
    assert_eq!(seen.get(), None, "taken down");
    set_children(first, &[node]).unwrap();
    assert_eq!(seen.get(), Some(first), "and hung back");
    set_children(first, &[]).unwrap();
    assert_eq!(seen.get(), None, "and let go of");

    let before = runs.get();
    let (sibling, _) = new_leaf(LayoutStyle::new()).unwrap();
    set_children(second, &[sibling]).unwrap();
    assert_eq!(runs.get(), before, "a move elsewhere is not this node's");
}

#[test]
fn tracked_children_are_read_again_whenever_the_list_changes_a_reorder_included() {
    use std::cell::RefCell;
    use std::rc::Rc;

    reset_layout_runtime();
    let (a, _) = new_leaf(LayoutStyle::new()).unwrap();
    let (b, _) = new_leaf(LayoutStyle::new()).unwrap();
    let holder = new_container(LayoutStyle::new(), &[a, b]).unwrap();
    let elsewhere = new_container(LayoutStyle::new(), &[]).unwrap();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let wrote = seen.clone();
    reactive_core::effect(move || *wrote.borrow_mut() = track_children(holder));
    assert_eq!(*seen.borrow(), vec![a, b]);

    set_children(holder, &[b, a]).unwrap();
    assert_eq!(*seen.borrow(), vec![b, a], "reordered");
    set_children(elsewhere, &[a]).unwrap();
    assert_eq!(*seen.borrow(), vec![b], "taken by another parent");
    detach_node(b);
    assert_eq!(*seen.borrow(), Vec::<NodeId>::new(), "detached");
    set_children(holder, &[b]).unwrap();
    remove_node(b);
    assert_eq!(
        *seen.borrow(),
        Vec::<NodeId>::new(),
        "a child freed in place"
    );

    set_overlay_host(holder);
    let content = new_container(LayoutStyle::new(), &[]).unwrap();
    assert!(attach_overlay(content));
    assert_eq!(*seen.borrow(), vec![content], "an overlay attached");
    detach_overlay(content);
    assert_eq!(*seen.borrow(), Vec::<NodeId>::new(), "and detached");
}

fn laid_out_clean(root: NodeId) {
    compute_layout(
        root,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
}

fn is_dirty(node: NodeId) -> bool {
    with_runtime_ref(|rt| rt.engine.is_dirty(node))
}

#[test]
fn a_child_given_to_new_container_leaves_the_parent_that_held_it() {
    reset_layout_runtime();
    let (child, _) = new_leaf(LayoutStyle::new()).unwrap();
    let old = new_container(LayoutStyle::new(), &[child]).unwrap();
    laid_out_clean(old);

    let new = new_container(LayoutStyle::new(), &[child]).unwrap();

    assert_eq!(children(old), Vec::<NodeId>::new());
    assert_eq!(children(new), vec![child]);
    assert_eq!(parent(child), Some(new));
    assert!(is_dirty(old), "the parent that lost a child is relaid out");
    laid_out_clean(new);
    mark_dirty(child).unwrap();
    assert!(
        is_dirty(new),
        "a change inside the child reaches its new parent"
    );
}

#[test]
fn a_child_given_to_set_children_leaves_the_parent_that_held_it() {
    reset_layout_runtime();
    let (child, _) = new_leaf(LayoutStyle::new()).unwrap();
    let old = new_container(LayoutStyle::new(), &[child]).unwrap();
    let new = new_container(LayoutStyle::new(), &[]).unwrap();
    laid_out_clean(old);
    laid_out_clean(new);

    set_children(new, &[child]).unwrap();

    assert_eq!(children(old), Vec::<NodeId>::new());
    assert_eq!(children(new), vec![child]);
    assert_eq!(parent(child), Some(new));
    assert!(
        is_dirty(old) && is_dirty(new),
        "both parents are relaid out"
    );
    laid_out_clean(new);
    mark_dirty(child).unwrap();
    assert!(
        is_dirty(new),
        "a change inside the child reaches its new parent"
    );
}

#[test]
fn a_child_attached_as_an_overlay_leaves_the_parent_that_held_it() {
    reset_layout_runtime();
    let (content, _) = new_leaf(LayoutStyle::new()).unwrap();
    let old = new_container(LayoutStyle::new(), &[content]).unwrap();
    let host = new_container(LayoutStyle::new(), &[]).unwrap();
    set_overlay_host(host);

    assert!(attach_overlay(content));

    assert_eq!(children(old), Vec::<NodeId>::new());
    assert_eq!(children(host), vec![content]);
}

#[test]
fn a_dead_child_under_a_live_parent_is_named() {
    reset_layout_runtime();
    let live = new_container(LayoutStyle::new(), &[]).unwrap();
    let dead = new_container(LayoutStyle::new(), &[]).unwrap();
    let parent = new_container(LayoutStyle::new(), &[]).unwrap();
    remove_node(dead);

    let named =
        with_runtime_ref(|rt| dead_child_under_live_parent(&rt.engine, parent, &[live, dead]));

    assert_eq!(named, Some(dead));
}

#[test]
fn a_dead_parent_names_no_child() {
    reset_layout_runtime();
    let dead_child = new_container(LayoutStyle::new(), &[]).unwrap();
    let dead_parent = new_container(LayoutStyle::new(), &[]).unwrap();
    remove_node(dead_child);
    remove_node(dead_parent);

    let named =
        with_runtime_ref(|rt| dead_child_under_live_parent(&rt.engine, dead_parent, &[dead_child]));

    assert_eq!(named, None);
}

#[test]
fn live_children_name_nothing() {
    reset_layout_runtime();
    let child = new_container(LayoutStyle::new(), &[]).unwrap();
    let parent = new_container(LayoutStyle::new(), &[]).unwrap();

    let named = with_runtime_ref(|rt| dead_child_under_live_parent(&rt.engine, parent, &[child]));

    assert_eq!(named, None);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "no longer exists")]
fn set_children_asserts_on_a_dead_child_under_a_live_parent() {
    reset_layout_runtime();
    let dead = new_container(LayoutStyle::new(), &[]).unwrap();
    let parent = new_container(LayoutStyle::new(), &[]).unwrap();
    remove_node(dead);

    let _ = set_children(parent, &[dead]);
}

#[test]
fn set_children_under_a_dead_parent_errs_silently() {
    reset_layout_runtime();
    let child = new_container(LayoutStyle::new(), &[]).unwrap();
    let parent = new_container(LayoutStyle::new(), &[]).unwrap();
    remove_node(parent);

    assert!(set_children(parent, &[child]).is_err());
}

fn handle(id: u64) -> SurfaceHandle {
    SurfaceHandle::from_raw(NonZeroU64::new(id).expect("a surface id counts from one"))
}

/// A list that reconciles to the children it has, and a style closure that runs again for a signal its style does not depend on, change nothing about the layout, so nothing is laid out again: on a page of thousands of nodes a pass is the whole page.
#[test]
fn restating_a_layout_lays_out_nothing_anew() {
    reset_layout_runtime();
    let (a, _) = new_leaf(LayoutStyle::new().height(20.0)).unwrap();
    let (b, _) = new_leaf(LayoutStyle::new().height(20.0)).unwrap();
    let list = new_container(LayoutStyle::new().flex_column(), &[a, b]).unwrap();
    compute_layout(
        list,
        AvailableSpace::Definite(200.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let passes = layout_passes();

    set_children(list, &[a, b]).unwrap();
    set_layout_style(a, LayoutStyle::new().height(20.0)).unwrap();
    relayout_if_dirty();
    assert_eq!(layout_passes(), passes);

    set_layout_style(a, LayoutStyle::new().height(30.0)).unwrap();
    relayout_if_dirty();
    assert_eq!(
        layout_passes(),
        passes + 1,
        "a style that changed is laid out"
    );
    set_children(list, &[b, a]).unwrap();
    relayout_if_dirty();
    assert_eq!(layout_passes(), passes + 2, "and children that moved");
}

/// A pass whose rects make something add to the tree, as a list that builds only the rows on screen fills the room its measured rows left, is laid out again before the relayout returns: what was added has its place, and the growth stops where the room does.
#[test]
fn what_a_pass_adds_to_the_tree_is_placed_before_the_relayout_returns() {
    reset_layout_runtime();
    let (first, first_rect) = new_leaf(LayoutStyle::new().height(20.0)).unwrap();
    let list = new_container(LayoutStyle::new().flex_column(), &[first]).unwrap();
    let root = new_container(LayoutStyle::new().width(100.0).height(100.0), &[list]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let rows: Rc<std::cell::RefCell<Vec<(NodeId, RwSignal<Rect>)>>> =
        Rc::new(std::cell::RefCell::new(vec![(first, first_rect)]));
    let filled = Rc::clone(&rows);
    let list_rect = track_layout(list).unwrap();
    reactive_core::effect(move || {
        let bottom = {
            let rect = list_rect.get();
            rect.y + rect.height
        };
        let last = filled.borrow().last().map(|(_, rect)| rect.get());
        if bottom < 100.0 && last.is_some_and(|rect| rect.height > 0.0) {
            let (row, rect) = new_leaf(LayoutStyle::new().height(20.0)).unwrap();
            filled.borrow_mut().push((row, rect));
            let children: Vec<NodeId> = filled.borrow().iter().map(|(node, _)| *node).collect();
            set_children(list, &children).unwrap();
        }
    });

    relayout_if_dirty();

    let rows = rows.borrow();
    assert_eq!(rows.len(), 5, "five 20px rows fill the 100px list");
    assert!(
        rows.iter().all(|(_, rect)| rect.peek().height == 20.0),
        "every row added is placed: {:?}",
        rows.iter().map(|(_, rect)| rect.peek()).collect::<Vec<_>>()
    );
}
