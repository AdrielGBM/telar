use super::*;
use geometry_core::LayoutGrid;

fn border_of(style: LayoutStyle) -> (f32, f32) {
    border_on(style, Size::ZERO)
}

fn border_on(style: LayoutStyle, surface: Size) -> (f32, f32) {
    let resolved = style.resolve(Direction::Ltr, surface, cell());
    (
        length_of(resolved.border.left),
        length_of(resolved.border.top),
    )
}

fn cell() -> LayoutGrid {
    LayoutGrid::new(8.0, 16.0).expect("a positive, finite step")
}

/// The whole of the rule: a stroke needs one cell per side, and padding already supplies cells. Only the shortfall is reserved, so a roomy box does not pay twice for its own frame.
#[test]
fn a_border_reserves_only_what_the_padding_does_not_give() {
    assert_eq!(
        border_of(LayoutStyle::new().bordered()),
        (8.0, 16.0),
        "an unpadded box needs the whole cell"
    );
    assert_eq!(
        border_of(LayoutStyle::new().pad(16.0).bordered()),
        (0.0, 0.0),
        "a box padded a cell already has room for its frame"
    );
    assert_eq!(
        border_of(LayoutStyle::new().pad(32.0).bordered()),
        (0.0, 0.0),
        "and so does a roomier one"
    );
}

/// A surface that can put an edge anywhere draws a stroke inside the box, where it costs no layout.
#[test]
fn a_unit_grid_reserves_nothing() {
    let resolved =
        LayoutStyle::new()
            .bordered()
            .resolve(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT);
    assert_eq!(length_of(resolved.border.left), 0.0);
    assert_eq!(length_of(resolved.border.top), 0.0);
}

/// Padding written as a fraction of the surface has no value until the surface is known, so the frame has to be reserved from the padding it resolved to — read at the builder, it was zero and every such box paid a cell it already had.
#[test]
fn a_surface_fraction_of_padding_counts_once_it_has_resolved() {
    let style = LayoutStyle::new()
        .pad(SizeDimension::SurfaceWidth(0.02))
        .bordered();
    assert_eq!(
        border_on(style.clone(), Size::new(800.0, 400.0)),
        (0.0, 0.0),
        "16px of padding is a cell on both axes"
    );
    assert_eq!(
        border_on(style, Size::new(400.0, 400.0)),
        (0.0, 16.0),
        "8px of padding is a cell across and no row down"
    );
}

/// The logical edges resolve with the direction, so the reservation has to wait for them too — and a builder chain no longer has to put `bordered` last.
#[test]
fn logical_padding_counts_whichever_side_it_lands_on() {
    let style = LayoutStyle::new().bordered().pad_start(8.0).pad_y(16.0);
    let rtl = style.resolve(Direction::Rtl, Size::ZERO, cell());
    assert_eq!(length_of(rtl.border.right), 0.0);
    assert_eq!(length_of(rtl.border.left), 8.0);
    assert_eq!(length_of(rtl.border.top), 0.0);
}

/// A rule under a header costs the header one row, not a frame's worth of them.
#[test]
fn a_stroke_on_one_edge_reserves_room_on_that_edge_alone() {
    let ruled = LayoutStyle::new().bordered_edges([0.0, 0.0, 1.0, 0.0], None, None);
    let resolved = ruled.resolve(Direction::Ltr, Size::ZERO, cell());
    assert_eq!(length_of(resolved.border.bottom), 16.0);
    assert_eq!(length_of(resolved.border.top), 0.0);
    assert_eq!(length_of(resolved.border.left), 0.0);

    let started = LayoutStyle::new().bordered_edges([0.0; 4], Some(1.0), None);
    let rtl = started.resolve(Direction::Rtl, Size::ZERO, cell());
    assert_eq!(length_of(rtl.border.right), 8.0);
    assert_eq!(length_of(rtl.border.left), 0.0);
}

/// A box one row tall has no row for a top and a bottom that is not its content's, so a control of one line stays one line and its frame stands at its sides.
#[test]
fn a_box_one_row_tall_is_framed_at_its_sides_alone() {
    for style in [
        LayoutStyle::new().height(16.0),
        LayoutStyle::new().min_height(16.0),
    ] {
        assert_eq!(border_of(style.clone().bordered()), (8.0, 0.0));
        assert_eq!(
            border_of(style.clone().pad_x(8.0).bordered()),
            (0.0, 0.0),
            "the frame stands in the column padded for it"
        );
        assert_eq!(
            border_of(style.clone().pad_x(12.0).bordered()),
            (8.0, 0.0),
            "what is padded past the frame stays clear inside it"
        );
        assert_eq!(border_of(style.pad_x(16.0).bordered()), (0.0, 0.0));
    }
    for style in [
        LayoutStyle::new().height(48.0),
        LayoutStyle::new().min_height(0.0),
        LayoutStyle::new()
            .min_height(16.0)
            .height(SizeDimension::Percent(1.0)),
    ] {
        assert_eq!(border_of(style.bordered()), (8.0, 16.0));
    }
}
