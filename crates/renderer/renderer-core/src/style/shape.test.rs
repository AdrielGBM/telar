use super::*;

fn box_100() -> Rect {
    Rect::new(0.0, 0.0, 100.0, 100.0)
}

#[test]
fn a_uniform_border_means_all_four_sides() {
    let style = RectStyle::default().with_border(Border::uniform(Color::BLACK, 2.0));
    assert_eq!(
        style.painted_border(),
        Some((Paint::Solid(Color::BLACK), [2.0; 4]))
    );
}

/// The whole point of the type: a color with no side to paint it on draws nothing.
#[test]
fn every_side_at_zero_is_no_border_at_all() {
    let style =
        RectStyle::default().with_border(Border::per_side(Color::BLACK, 0.0, 0.0, 0.0, 0.0));
    assert_eq!(style.painted_border(), None);
}

#[test]
fn one_named_side_is_the_whole_frame() {
    let style =
        RectStyle::default().with_border(Border::per_side(Color::BLACK, 0.0, 0.0, 1.0, 0.0));
    assert_eq!(
        style.painted_border(),
        Some((Paint::Solid(Color::BLACK), [0.0, 0.0, 1.0, 0.0]))
    );
}

/// Thicknesses with no paint to draw them in used to be representable — a `border_widths` beside a `stroke: None`. Now there is nothing to construct.
#[test]
fn a_box_with_no_border_paints_none() {
    assert_eq!(RectStyle::default().painted_border(), None);
}

/// A side at zero leaves the inner edge flush with the outer one there, which is what makes the ring cover nothing along it — the rasterizer's two boundaries coincide and the shader's two SDFs agree.
#[test]
fn a_side_at_zero_leaves_the_inner_edge_flush_with_the_outer() {
    let (inner, _) =
        border_inner_shape(box_100(), BorderRadius::zero(), [0.0, 0.0, 1.0, 0.0]).unwrap();
    assert_eq!(inner, Rect::new(0.0, 0.0, 100.0, 99.0));
}

/// The uniform case has to come out exactly where the old single-stroke path put it: outer edge on the box, inner edge one width in, corners `r - w`.
#[test]
fn a_uniform_border_insets_every_side_and_tightens_every_corner() {
    let (inner, radius) = border_inner_shape(box_100(), BorderRadius::all(8.0), [2.0; 4]).unwrap();
    assert_eq!(inner, Rect::new(2.0, 2.0, 96.0, 96.0));
    assert_eq!(radius, BorderRadius::all(6.0));
}

/// Two sides of different thickness meet at a corner, and only one number is available to describe the arc between them.
#[test]
fn a_corner_is_tightened_by_the_thicker_of_the_two_sides_that_meet_there() {
    let (_, radius) =
        border_inner_shape(box_100(), BorderRadius::all(10.0), [1.0, 0.0, 0.0, 4.0]).unwrap();
    assert_eq!(radius.top_left, 6.0, "top 1, left 4 — the left side wins");
    assert_eq!(radius.top_right, 9.0, "top 1, right 0");
    assert_eq!(radius.bottom_right, 10.0, "neither side is drawn");
    assert_eq!(radius.bottom_left, 6.0, "bottom 0, left 4");
}

#[test]
fn a_corner_never_tightens_past_straight() {
    let (_, radius) = border_inner_shape(box_100(), BorderRadius::all(2.0), [8.0; 4]).unwrap();
    assert_eq!(radius, BorderRadius::zero());
}

/// The border is thicker than the box it frames, so there is no interior left to punch out and the caller paints the box solid instead.
#[test]
fn a_border_thicker_than_its_box_leaves_no_interior() {
    assert!(
        border_inner_shape(box_100(), BorderRadius::zero(), [60.0, 0.0, 60.0, 0.0]).is_none(),
        "borders wider than the box leave no interior"
    );
    assert!(
        border_inner_shape(box_100(), BorderRadius::zero(), [0.0, 50.0, 0.0, 50.0]).is_none(),
        "and neither do borders taller than it"
    );
}

fn clear_gradient() -> Paint {
    Paint::Gradient(crate::Gradient::linear(
        geometry_core::Point::new(0.0, 0.0),
        geometry_core::Point::new(1.0, 0.0),
        &[
            (0.0, Color::TRANSPARENT),
            (1.0, Color::BLACK.with_alpha(0.0)),
        ],
    ))
}

#[test]
fn a_box_with_nothing_set_paints_nothing() {
    assert!(!RectStyle::default().paints());
}

#[test]
fn a_corner_radius_alone_paints_nothing() {
    assert!(
        !RectStyle::default()
            .with_radius(BorderRadius::all(6.0))
            .paints()
    );
}

#[test]
fn a_clear_fill_and_a_clear_frame_paint_nothing() {
    let style = RectStyle::filled(Color::TRANSPARENT, 10.0)
        .with_border(Border::uniform(Color::TRANSPARENT, 1.5));
    assert!(!style.paints());
}

#[test]
fn a_gradient_with_no_opaque_stop_paints_nothing() {
    let style = RectStyle::default().with_fill(clear_gradient());
    assert!(!style.paints());
}

#[test]
fn a_frame_with_no_thickness_paints_nothing_whatever_its_color() {
    let style = RectStyle::default().with_border(Border::uniform(Color::BLACK, 0.0));
    assert!(!style.paints());
}

#[test]
fn a_shadow_in_a_clear_color_paints_nothing() {
    let style = RectStyle::default().with_shadow(Shadow::new(0.0, 2.0, 8.0, Color::TRANSPARENT));
    assert!(!style.paints());
}

#[test]
fn a_fill_with_any_alpha_paints() {
    assert!(RectStyle::filled(Color::BLACK.with_alpha(0.01), 0.0).paints());
}

#[test]
fn a_gradient_with_one_stop_that_shows_paints() {
    let style = RectStyle::default().with_fill(Paint::Gradient(crate::Gradient::linear(
        geometry_core::Point::new(0.0, 0.0),
        geometry_core::Point::new(1.0, 0.0),
        &[(0.0, Color::TRANSPARENT), (1.0, Color::BLACK)],
    )));
    assert!(style.paints());
}

#[test]
fn a_frame_that_shows_paints_over_a_clear_fill() {
    let style = RectStyle::filled(Color::TRANSPARENT, 6.0).with_border(Border::per_side(
        Color::BLACK,
        0.0,
        0.0,
        1.0,
        0.0,
    ));
    assert!(style.paints());
}

#[test]
fn a_shadow_that_shows_paints_under_a_clear_fill() {
    let style = RectStyle::filled(Color::TRANSPARENT, 6.0).with_shadow(Shadow::new(
        0.0,
        2.0,
        8.0,
        Color::BLACK.with_alpha(0.2),
    ));
    assert!(style.paints());
}

/// A clear frame keeps its thickness, which is what a document still declares for a reader's forced colors to repaint.
#[test]
fn a_clear_frame_has_a_thickness_but_paints_nothing() {
    let border = Border::uniform(Color::TRANSPARENT, 1.0);
    assert!(border.is_visible());
    assert!(!border.paints());
}

#[test]
fn a_box_that_paints_nothing_declares_its_clear_frame_on_corners_fitted_to_it() {
    let style = RectStyle::filled(Color::TRANSPARENT, BorderRadius::FULL)
        .with_border(Border::uniform(Color::TRANSPARENT, 1.5).as_focus_ring());
    assert_eq!(
        style.unpainted_frame(Rect::new(0.0, 0.0, 80.0, 32.0)),
        Some(UnpaintedFrame {
            widths: [1.5; 4],
            kind: BorderKind::FocusRing,
            radius: BorderRadius::all(16.0),
        })
    );
}

/// A box whose fill shows is drawn, and its frame, clear or not, is drawn with it.
#[test]
fn a_box_that_paints_carries_its_frame_in_its_paint_rather_than_apart() {
    let style =
        RectStyle::filled(Color::BLACK, 6.0).with_border(Border::uniform(Color::TRANSPARENT, 1.0));
    assert_eq!(style.unpainted_frame(box_100()), None);
}

#[test]
fn a_box_that_paints_nothing_and_has_no_frame_declares_none() {
    let style = RectStyle::filled(Color::TRANSPARENT, 6.0)
        .with_border(Border::uniform(Color::TRANSPARENT, 0.0));
    assert_eq!(style.unpainted_frame(box_100()), None);
}
