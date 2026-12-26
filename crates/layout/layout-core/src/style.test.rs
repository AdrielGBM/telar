use super::*;

#[test]
fn logical_padding_resolves_to_the_edge_the_direction_starts_from() {
    let style = LayoutStyle::new().pad_start(8.0).pad_end(2.0);
    let ltr = style.resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(ltr.padding.left, LengthPercentage::length(8.0));
    assert_eq!(ltr.padding.right, LengthPercentage::length(2.0));
    let rtl = style.resolve(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(rtl.padding.right, LengthPercentage::length(8.0));
    assert_eq!(rtl.padding.left, LengthPercentage::length(2.0));
}

#[test]
fn a_physical_edge_is_left_alone_by_the_direction() {
    let style = LayoutStyle::new().pad_left(12.0);
    for direction in [Direction::Ltr, Direction::Rtl] {
        let resolved = style.resolve(direction, Size::ZERO, LayoutGrid::UNIT);
        assert_eq!(resolved.padding.left, LengthPercentage::length(12.0));
        assert_eq!(resolved.padding.right, LengthPercentage::length(0.0));
    }
}

#[test]
fn resolving_twice_does_not_accumulate() {
    // The engine re-resolves from the same LayoutStyle on every flip, so resolution must be a pure function of the intent.
    let style = LayoutStyle::new().pad_start(8.0);
    let _ = style.resolve(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT);
    let back = style.resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(back.padding.left, LengthPercentage::length(8.0));
    assert_eq!(back.padding.right, LengthPercentage::length(0.0));
}

#[test]
fn a_row_follows_the_direction_taffy_is_told_but_an_explicit_reverse_stays_right_to_left() {
    let row = LayoutStyle::new().flex_row();
    for (direction, told) in [
        (Direction::Ltr, taffy::Direction::Ltr),
        (Direction::Rtl, taffy::Direction::Rtl),
    ] {
        let resolved = row.resolve(direction, Size::ZERO, LayoutGrid::UNIT);
        assert_eq!(resolved.flex_direction, FlexDirection::Row);
        assert_eq!(resolved.direction, told);
    }
    let reversed = LayoutStyle::new().flex_row_reverse();
    assert_eq!(
        reversed
            .resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
            .flex_direction,
        FlexDirection::RowReverse
    );
    assert_eq!(
        reversed
            .resolve(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT)
            .flex_direction,
        FlexDirection::Row,
        "an explicit reverse is physical: under RTL a plain row already runs right to left"
    );
}

#[test]
fn a_column_keeps_its_axis_and_is_told_the_direction() {
    let col = LayoutStyle::new().flex_column();
    for (direction, told) in [
        (Direction::Ltr, taffy::Direction::Ltr),
        (Direction::Rtl, taffy::Direction::Rtl),
    ] {
        let resolved = col.resolve(direction, Size::ZERO, LayoutGrid::UNIT);
        assert_eq!(resolved.flex_direction, FlexDirection::Column);
        assert_eq!(resolved.direction, told);
    }
}

/// Children laid along an axis run as a row does horizontally, following the writing direction, and as a column vertically.
#[test]
fn an_axis_lays_children_as_the_row_or_the_column_along_it() {
    assert!(LayoutStyle::new().flex_axis(crate::Axis::Horizontal) == LayoutStyle::new().flex_row());
    assert!(
        LayoutStyle::new().flex_axis(crate::Axis::Vertical) == LayoutStyle::new().flex_column()
    );
}

/// The point of keeping the style a node was built from: a logical edge resolves against whichever direction is current, from the intent, rather than being un-swapped from a physical edge that no longer says which one it was.
#[test]
fn a_size_or_a_side_named_by_the_axis_is_the_one_it_is_on_a_box_laid_out_that_way() {
    use crate::Axis::{Horizontal, Vertical};
    type Declare = fn(LayoutStyle) -> LayoutStyle;
    let cases: [(Declare, Declare, Declare); 14] = [
        (|s| s.main_size(9.0), |s| s.width(9.0), |s| s.height(9.0)),
        (|s| s.cross_size(9.0), |s| s.height(9.0), |s| s.width(9.0)),
        (
            |s| s.min_main_size(9.0),
            |s| s.min_width(9.0),
            |s| s.min_height(9.0),
        ),
        (
            |s| s.min_cross_size(9.0),
            |s| s.min_height(9.0),
            |s| s.min_width(9.0),
        ),
        (
            |s| s.max_main_size(9.0),
            |s| s.max_width(9.0),
            |s| s.max_height(9.0),
        ),
        (
            |s| s.max_cross_size(9.0),
            |s| s.max_height(9.0),
            |s| s.max_width(9.0),
        ),
        (|s| s.pad_main(9.0), |s| s.pad_x(9.0), |s| s.pad_y(9.0)),
        (|s| s.pad_cross(9.0), |s| s.pad_y(9.0), |s| s.pad_x(9.0)),
        (
            |s| s.pad_main_start(9.0),
            |s| s.pad_start(9.0),
            |s| s.pad_top(9.0),
        ),
        (
            |s| s.pad_main_end(9.0),
            |s| s.pad_end(9.0),
            |s| s.pad_bottom(9.0),
        ),
        (
            |s| s.inset_main_start(9.0),
            |s| s.inset_start(9.0),
            |s| s.inset_top(9.0),
        ),
        (
            |s| s.inset_main_end(9.0),
            |s| s.inset_end(9.0),
            |s| s.inset_bottom(9.0),
        ),
        (
            |s| s.inset_cross_start(9.0),
            |s| s.inset_top(9.0),
            |s| s.inset_start(9.0),
        ),
        (
            |s| s.inset_cross_end(9.0),
            |s| s.inset_bottom(9.0),
            |s| s.inset_end(9.0),
        ),
    ];
    let kept = |style: LayoutStyle| style.accepted_by(Holds::default()).unwrap();
    for (at, (oriented, along_a_row, along_a_column)) in cases.into_iter().enumerate() {
        for (axis, outright) in [(Horizontal, along_a_row), (Vertical, along_a_column)] {
            let expected = kept(outright(LayoutStyle::new().flex_axis(axis)));
            for style in [
                oriented(LayoutStyle::new()).flex_axis(axis),
                oriented(LayoutStyle::new().flex_axis(axis)),
            ] {
                assert!(kept(style) == expected, "case {at} along {axis:?}");
            }
        }
    }
}

#[test]
fn a_side_named_by_the_axis_stands_over_both_sides_and_over_the_side_named_outright() {
    let kept = |style: LayoutStyle| {
        let style = style.accepted_by(Holds::default()).unwrap();
        style.resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
    };
    let one_side = |px: f32| LengthPercentage::length(px);
    let column = kept(
        LayoutStyle::column()
            .pad_main_start(2.0)
            .pad_main(9.0)
            .pad_y(5.0),
    );
    assert_eq!(column.padding.top, one_side(2.0));
    assert_eq!(column.padding.bottom, one_side(9.0));
    let row = kept(LayoutStyle::row().pad_main_end(2.0).pad_main(9.0));
    assert_eq!(
        (row.padding.left, row.padding.right),
        (one_side(9.0), one_side(2.0))
    );
}

#[test]
fn a_logical_edge_resolves_to_the_side_the_direction_chose() {
    let style = LayoutStyle::new().margin_start(4.0);
    let ltr = style
        .resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
        .margin;
    assert_eq!(ltr.left, LengthPercentageAuto::length(4.0));
    assert_eq!(ltr.right, LengthPercentageAuto::length(0.0));

    let rtl = style
        .resolve(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT)
        .margin;
    assert_eq!(rtl.right, LengthPercentageAuto::length(4.0));
    assert_eq!(rtl.left, LengthPercentageAuto::length(0.0));
}

#[test]
fn style_default_is_block() {
    let style = LayoutStyle::new();
    assert_eq!(style.inner.display, Display::Block);
}

#[test]
fn style_width_sets_dimension() {
    let style = LayoutStyle::new().width(120.0);
    assert_eq!(style.inner.size.width, Dimension::length(120.0));
}

#[test]
fn style_width_px_reads_back_length() {
    let style = LayoutStyle::new().width(120.0);
    assert_eq!(style.width_px(), Some(120.0));
    assert!(!style.is_width_auto(), "a width in px is not auto");
}

#[test]
fn style_width_px_none_for_percent_or_default() {
    assert_eq!(LayoutStyle::new().width_px(), None);
    assert!(
        LayoutStyle::new().is_width_auto(),
        "an undeclared width is auto"
    );
    let percent = LayoutStyle::new().width(SizeDimension::Percent(0.5));
    assert_eq!(percent.width_px(), None);
    assert!(!percent.is_width_auto(), "and a percentage width is not");
}

#[test]
fn style_width_percent_sets_dimension() {
    let style = LayoutStyle::new().width(SizeDimension::Percent(0.5));
    assert_eq!(style.inner.size.width, Dimension::percent(0.5));
}

#[test]
fn style_height_sets_dimension() {
    let style = LayoutStyle::new().height(80.0);
    assert_eq!(style.inner.size.height, Dimension::length(80.0));
}

#[test]
fn style_max_width_sets_dimension() {
    let style = LayoutStyle::new().max_width(200.0);
    assert_eq!(
        style.inner.max_size.width,
        LengthPercentageAuto::length(200.0)
    );
}

#[test]
fn style_max_height_sets_dimension() {
    let style = LayoutStyle::new().max_height(150.0);
    assert_eq!(
        style.inner.max_size.height,
        LengthPercentageAuto::length(150.0)
    );
}

#[test]
fn style_flex_basis_percent_sets_dimension() {
    let style = LayoutStyle::new().basis(SizeDimension::Percent(0.5));
    assert_eq!(style.inner.flex_basis, Dimension::percent(0.5));
}

#[test]
fn style_flex_row_sets_direction() {
    let style = LayoutStyle::new().flex_row();
    assert_eq!(style.inner.flex_direction, FlexDirection::Row);
}

#[test]
fn style_flex_column_sets_direction() {
    let style = LayoutStyle::new().flex_column();
    assert_eq!(style.inner.flex_direction, FlexDirection::Column);
}

#[test]
fn style_align_items_center_sets_field() {
    let style = LayoutStyle::new().align(AlignItems::CENTER);
    assert_eq!(style.inner.align_items, taffy::AlignItems::CENTER);
}

#[test]
fn style_justify_center_sets_field() {
    let style = LayoutStyle::new().justify(JustifyContent::CENTER);
    assert_eq!(style.inner.justify_content, taffy::JustifyContent::CENTER);
}

#[test]
fn style_default_impl_matches_new() {
    let style = LayoutStyle::default();
    assert_eq!(style.inner.display, Display::Block);
}

#[test]
fn style_padding_horizontal_sets_left_right() {
    let style = LayoutStyle::new().pad_x(10.0);
    assert_eq!(style.inner.padding.left, LengthPercentage::length(10.0));
    assert_eq!(style.inner.padding.right, LengthPercentage::length(10.0));
}

#[test]
fn style_padding_vertical_sets_top_bottom() {
    let style = LayoutStyle::new().pad_y(8.0);
    assert_eq!(style.inner.padding.top, LengthPercentage::length(8.0));
    assert_eq!(style.inner.padding.bottom, LengthPercentage::length(8.0));
}

#[test]
fn style_padding_top_sets_field() {
    let style = LayoutStyle::new().pad_top(4.0);
    assert_eq!(style.inner.padding.top, LengthPercentage::length(4.0));
}

// The block pair is physical-by-construction: there is no vertical writing mode here, so block start is the top in every direction. The inline pair is the one a flip moves, and it is the one kept in `logical` for `resolve` to place.
#[test]
fn margin_writes_the_block_pair_directly_and_defers_the_inline_pair() {
    let style = LayoutStyle::new().margin(Margin::symmetric(6.0, 12.0));
    assert_eq!(style.inner.margin.top, LengthPercentageAuto::length(6.0));
    assert_eq!(style.inner.margin.bottom, LengthPercentageAuto::length(6.0));
    assert_eq!(style.logical.margin_start, Some(SizeDimension::Px(12.0)));
    assert_eq!(style.logical.margin_end, Some(SizeDimension::Px(12.0)));
}

// What `margin_left` exists for: an x already in physical viewport coordinates must not mirror.
#[test]
fn a_margin_from_the_left_stays_left_under_rtl() {
    let style = LayoutStyle::new().margin_left(20.0);
    let ltr = style.resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    let rtl = style.resolve(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(ltr.margin.left, LengthPercentageAuto::length(20.0));
    assert_eq!(rtl.margin.left, LengthPercentageAuto::length(20.0));
}

/// Taffy has no sticky position, and an inset on a box it lays out in the flow is a relative offset — the one thing a sticky box must not be given.
#[test]
fn a_sticky_inset_never_reaches_taffy() {
    let style = LayoutStyle::new()
        .sticky()
        .inset_top(10.0)
        .inset_start(SizeDimension::Px(4.0));
    let resolved = style.resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(resolved.position, taffy::Position::Relative);
    assert!(resolved.inset.top.is_auto() && resolved.inset.left.is_auto());
    let insets = style
        .sticky_insets(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
        .expect("it sticks");
    assert_eq!(insets.top, Some(SizeDimension::Px(10.0)));
    assert_eq!(insets.left, Some(SizeDimension::Px(4.0)));
    assert_eq!(insets.bottom, None);
}

#[test]
fn a_sticky_inset_can_be_a_fraction_of_the_surface() {
    let style = LayoutStyle::new()
        .sticky()
        .inset_top(SizeDimension::SurfaceHeight(0.1));
    let insets = style
        .sticky_insets(Direction::Ltr, Size::new(800.0, 600.0), LayoutGrid::UNIT)
        .expect("it sticks");
    assert_eq!(insets.top, Some(SizeDimension::Px(60.0)));
}

#[test]
fn going_absolute_stops_sticking() {
    assert!(LayoutStyle::new().sticky().is_sticky());
    assert!(!LayoutStyle::new().sticky().absolute().is_sticky());
    assert!(!LayoutStyle::new().sticky().absolute_fill().is_sticky());
}

#[test]
fn a_sticky_box_switched_off_keeps_its_insets_from_taffy_too() {
    let style = LayoutStyle::new().sticky_when(false).inset_top(10.0);
    let resolved = style.resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(resolved.position, taffy::Position::Relative);
    assert!(resolved.inset.top.is_auto());
    assert!(
        style
            .sticky_insets(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
            .is_none()
    );
    assert!(!style.is_sticky());
}

#[test]
fn sticky_when_is_the_last_position_written() {
    assert!(LayoutStyle::new().sticky_when(true).is_sticky());
    assert!(LayoutStyle::new().absolute().sticky_when(true).is_sticky());
    assert!(!LayoutStyle::new().sticky().sticky_when(false).is_sticky());
    let absolute = LayoutStyle::new()
        .sticky_when(false)
        .absolute()
        .inset_top(4.0);
    assert!(
        !absolute
            .resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
            .inset
            .top
            .is_auto()
    );
}

#[test]
fn a_room_caps_a_box_where_its_own_max_is_larger_or_unset() {
    let room = Size::new(120.0, 80.0);
    let wide = LayoutStyle::new()
        .max_width(300.0)
        .max_size_within(room)
        .resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(wide.max_size.width, LengthPercentageAuto::length(120.0));
    assert_eq!(wide.max_size.height, LengthPercentageAuto::length(80.0));
}

#[test]
fn a_box_s_own_max_wins_where_it_is_smaller_than_the_room() {
    let phone = Size::new(400.0, 800.0);
    let narrow = LayoutStyle::new()
        .max_width(90.0)
        .max_height(SizeDimension::SurfaceHeight(0.05))
        .max_size_within(Size::new(120.0, 80.0))
        .resolve(Direction::Ltr, phone, LayoutGrid::UNIT);
    assert_eq!(narrow.max_size.width, LengthPercentageAuto::length(90.0));
    assert_eq!(narrow.max_size.height, LengthPercentageAuto::length(40.0));
}
