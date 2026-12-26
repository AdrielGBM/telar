use super::*;
use crate::style::{AlignItems, JustifyContent, Margin, Occupancy};
use crate::track::TemplateTrack;

/// What `made` is refused for, or `None` where the engine takes the style.
fn idle<T>(made: Result<T, LayoutError>) -> Option<&'static str> {
    match made {
        Ok(_) => None,
        Err(LayoutError::Idle { declared, .. }) => Some(declared),
        Err(error) => panic!("{error}"),
    }
}

fn paddings() -> [LayoutStyle; 5] {
    [
        LayoutStyle::new().pad(4.0),
        LayoutStyle::new().pad_x(4.0),
        LayoutStyle::new().pad_bottom(4.0),
        LayoutStyle::new().pad_start(4.0),
        LayoutStyle::new().pad_end(4.0),
    ]
}

/// What places the boxes a box holds, on a style that never says they are laid out in a line or a grid.
fn placements() -> [(&'static str, LayoutStyle); 5] {
    [
        ("gap", LayoutStyle::new().gap(4.0)),
        ("gap", LayoutStyle::new().gap_y(4.0)),
        ("align", LayoutStyle::new().align(AlignItems::CENTER)),
        ("justify", LayoutStyle::new().justify(JustifyContent::END)),
        ("wrap", LayoutStyle::new().wrap()),
    ]
}

#[test]
fn a_leaf_refuses_padding_and_what_places_boxes() {
    let mut engine = LayoutEngine::new();
    let measured = |engine: &mut LayoutEngine, style| {
        engine.new_measured_leaf(style, Box::new(|_| (10.0, 10.0).into()))
    };
    for style in paddings() {
        assert_eq!(idle(engine.new_leaf(style.clone())), Some("pad"));
        assert_eq!(idle(measured(&mut engine, style)), Some("pad"));
    }
    for (declared, style) in placements() {
        assert_eq!(idle(engine.new_leaf(style.clone())), Some(declared));
        assert_eq!(idle(measured(&mut engine, style)), Some(declared));
    }
    assert_eq!(idle(engine.new_leaf(LayoutStyle::row())), Some("display"));
}

#[test]
fn a_scroll_takes_padding_and_refuses_what_places_boxes() {
    let mut engine = LayoutEngine::new();
    for style in paddings() {
        assert_eq!(idle(engine.new_scroll(style)), None);
    }
    for (declared, style) in placements() {
        assert_eq!(idle(engine.new_scroll(style)), Some(declared));
    }
    assert_eq!(
        idle(engine.new_scroll(LayoutStyle::column().gap(4.0))),
        Some("display")
    );
}

#[test]
fn a_box_refuses_what_places_boxes_until_it_lays_them_out_in_a_line_or_a_grid() {
    let mut engine = LayoutEngine::new();
    for style in paddings() {
        assert_eq!(idle(engine.new_container(style, &[])), None);
    }
    for (declared, style) in placements() {
        assert_eq!(
            idle(engine.new_container(style.clone(), &[])),
            Some(declared)
        );
        for arranged in [style.clone().flex_row(), style.clone().flex_column()] {
            assert_eq!(idle(engine.new_container(arranged, &[])), None);
        }
        let in_a_grid = (declared == "wrap").then_some(declared);
        assert_eq!(
            idle(engine.new_container(style.display_grid(), &[])),
            in_a_grid
        );
    }
}

#[test]
fn a_refused_restyle_leaves_the_node_with_the_style_it_had() {
    let mut engine = LayoutEngine::new();
    let leaf = engine.new_leaf(LayoutStyle::new().width(40.0)).unwrap();
    assert_eq!(
        idle(engine.set_style(leaf, LayoutStyle::new().width(50.0).pad(4.0))),
        Some("pad")
    );
    assert_eq!(engine.declared_style(leaf).unwrap().width_px(), Some(40.0));
}

#[test]
fn only_a_scroll_container_is_given_something_to_scroll() {
    let mut engine = LayoutEngine::new();
    let content = engine.new_leaf(LayoutStyle::new()).unwrap();
    let plain = engine.new_container(LayoutStyle::new(), &[]).unwrap();
    assert!(engine.set_scroll_content(plain, content).is_err());
    assert!(!engine.is_scroll_content(content));
}

#[test]
fn a_box_holding_one_other_places_it_and_refuses_what_only_says_something_between_two() {
    let mut engine = LayoutEngine::new();
    let mut held = |style| idle(engine.new_container_holding(Occupancy::One, style, &[]));
    for style in paddings() {
        assert_eq!(held(style), None);
    }
    for (declared, style) in placements() {
        let expected = matches!(declared, "gap" | "wrap").then_some(declared);
        assert_eq!(held(style.flex_column()), expected, "{declared}");
    }
    assert_eq!(held(LayoutStyle::new().display_grid().cols(2)), None);
}

#[test]
fn a_virtual_list_stacks_its_rows_and_refuses_whatever_would_move_one_from_its_place() {
    let mut engine = LayoutEngine::new();
    let mut listed = |style| idle(engine.new_container_holding(Occupancy::Windowed, style, &[]));
    assert_eq!(listed(LayoutStyle::new()), None);
    for style in paddings() {
        assert_eq!(listed(style.flex_column()), None);
    }
    for (declared, style) in placements() {
        let expected = (declared != "align").then_some(declared);
        assert_eq!(listed(style.flex_column()), expected, "{declared}");
    }
    for style in [
        LayoutStyle::row(),
        LayoutStyle::new().display_grid().cols(2),
    ] {
        assert_eq!(listed(style), Some("display"));
    }
}

#[test]
fn a_side_named_by_the_main_axis_is_refused_where_nothing_is_laid_out_along_one() {
    let mut engine = LayoutEngine::new();
    let named = || LayoutStyle::new().main_size(40.0);
    assert_eq!(idle(engine.new_leaf(named())), Some("main_size"));
    assert_eq!(idle(engine.new_scroll(named())), Some("main_size"));
    assert_eq!(idle(engine.new_container(named(), &[])), Some("main_size"));
    let grid = named().display_grid().cols(2);
    assert_eq!(idle(engine.new_container(grid, &[])), Some("main_size"));
    for style in [named().flex_row(), named().flex_column()] {
        assert_eq!(idle(engine.new_container(style, &[])), None);
    }
}

#[test]
fn a_box_its_picture_fills_takes_padding_and_refuses_every_way_to_place_it() {
    let mut engine = LayoutEngine::new();
    let mut filled = |style| idle(engine.new_container_holding(Occupancy::Filling, style, &[]));
    for style in paddings() {
        assert_eq!(filled(style.width(40.0)), None);
    }
    for (declared, style) in placements() {
        assert_eq!(filled(style), Some(declared));
    }
    assert_eq!(filled(LayoutStyle::row()), Some("display"));
}

#[test]
fn a_box_with_contents_refuses_everything_but_whether_it_is_shown() {
    let tracks = || vec![TemplateTrack::fr(1.0)];
    let bare = LayoutStyle::new;
    let declarations = [
        ("width", bare().width(4.0)),
        ("height", bare().height(4.0)),
        ("min_width", bare().min_width(4.0)),
        ("min_height", bare().min_height(4.0)),
        ("max_width", bare().max_width(4.0)),
        ("max_height", bare().max_height(4.0)),
        (
            "max_size_within",
            bare().max_size_within(Size::new(4.0, 4.0)),
        ),
        ("aspect", bare().aspect(2.0)),
        ("basis", bare().basis(4.0)),
        ("grow", bare().grow(1.0)),
        ("shrink", bare().shrink(0.0)),
        ("align_self", bare().align_self(AlignItems::CENTER)),
        ("margin", bare().margin(Margin::all(4.0))),
        ("margin", bare().margin_top(4.0)),
        ("margin", bare().margin_end(4.0)),
        ("margin", bare().margin_left(4.0)),
        ("inset", bare().inset_top(4.0)),
        ("inset", bare().inset_start(4.0)),
        ("absolute", bare().absolute()),
        ("sticky", bare().sticky()),
        ("col_span", bare().col_span(2)),
        ("row_span", bare().row_span(2)),
        ("display", bare().flex_row()),
        ("display", bare().display_grid()),
        ("justify_items", bare().justify_items(AlignItems::CENTER)),
        ("col_tracks", bare().col_tracks(tracks())),
        ("col_tracks", bare().cols(2)),
        ("row_tracks", bare().row_tracks(tracks())),
        ("auto_cols", bare().auto_cols(tracks())),
        ("auto_rows", bare().auto_rows(tracks())),
    ];
    let mut engine = LayoutEngine::new();
    let mut grouping = |style: LayoutStyle| idle(engine.new_container(style.contents(), &[]));
    for style in paddings() {
        assert_eq!(grouping(style), Some("pad"));
    }
    for (declared, style) in placements().into_iter().chain(declarations) {
        assert_eq!(grouping(style), Some(declared));
    }
    assert_eq!(grouping(bare()), None);
    assert_eq!(grouping(bare().shown(false)), None);
}

#[test]
fn a_node_that_holds_no_boxes_cannot_give_its_place_to_them() {
    let mut engine = LayoutEngine::new();
    let contents = LayoutStyle::new().contents();
    assert_eq!(idle(engine.new_leaf(contents.clone())), Some("contents"));
    assert_eq!(idle(engine.new_scroll(contents.clone())), Some("contents"));
    assert_eq!(
        idle(engine.new_container_holding(Occupancy::Filling, contents.clone(), &[])),
        Some("contents")
    );
    assert_eq!(
        idle(engine.new_container_holding(Occupancy::One, contents, &[])),
        None
    );
}

#[test]
fn a_grid_refuses_to_wrap_and_only_a_grid_takes_columns() {
    let mut engine = LayoutEngine::new();
    let mut made = |style| idle(engine.new_container(style, &[]));
    assert_eq!(made(LayoutStyle::new().display_grid().wrap()), Some("wrap"));
    assert_eq!(made(LayoutStyle::row().cols(2)), Some("col_tracks"));
    assert_eq!(
        made(LayoutStyle::row().justify_items(AlignItems::CENTER)),
        Some("justify_items")
    );
    assert_eq!(
        made(
            LayoutStyle::new()
                .display_grid()
                .cols(2)
                .justify_items(AlignItems::CENTER)
        ),
        None
    );
}
