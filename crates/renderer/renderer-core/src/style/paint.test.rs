use super::*;

#[test]
fn paint_from_color_creates_solid() {
    let color = Color::GREEN;
    let fill: Paint = color.into();
    assert_eq!(fill, Paint::Solid(color));
}

#[test]
fn line_cap_default_is_butt() {
    assert_eq!(LineCap::default(), LineCap::Butt);
}

#[test]
fn line_join_default_is_miter() {
    assert_eq!(LineJoin::default(), LineJoin::Miter);
}

#[test]
fn fill_rule_default_is_winding() {
    assert_eq!(FillRule::default(), FillRule::Winding);
}

#[test]
fn shadow_new_stores_fields_and_zero_spread() {
    let shadow = Shadow::new(2.0, 4.0, 8.0, Color::BLACK);
    assert_eq!(shadow.offset_x, 2.0);
    assert_eq!(shadow.offset_y, 4.0);
    assert_eq!(shadow.blur_radius, 8.0);
    assert_eq!(shadow.spread, 0.0);
    assert_eq!(shadow.color, Color::BLACK);
}

#[test]
fn shadow_with_spread_sets_spread() {
    let shadow = Shadow::new(0.0, 0.0, 4.0, Color::RED).with_spread(6.0);
    assert_eq!(shadow.spread, 6.0);
}

#[test]
fn stroke_new_stores_color_and_width() {
    let s = Stroke::new(Color::RED, 3.0);
    assert_eq!(s.paint, Paint::Solid(Color::RED));
    assert_eq!(s.width, 3.0);
}

#[test]
fn stroke_new_defaults_cap_to_butt() {
    let s = Stroke::new(Color::BLACK, 1.0);
    assert_eq!(s.cap, LineCap::Butt);
}

#[test]
fn stroke_new_defaults_join_to_miter() {
    let s = Stroke::new(Color::BLACK, 1.0);
    assert_eq!(s.join, LineJoin::Miter);
}

#[test]
fn stroke_with_cap_sets_cap() {
    let s = Stroke::new(Color::BLACK, 1.0).with_cap(LineCap::Square);
    assert_eq!(s.cap, LineCap::Square);
}

#[test]
fn stroke_with_join_sets_join() {
    let s = Stroke::new(Color::BLACK, 1.0).with_join(LineJoin::Bevel);
    assert_eq!(s.join, LineJoin::Bevel);
}

#[test]
fn stroke_new_is_solid() {
    assert_eq!(Stroke::new(Color::BLACK, 1.0).dash, None);
}

#[test]
fn stroke_with_dash_sets_the_pattern() {
    let s = Stroke::new(Color::BLACK, 1.0).with_dash(&[1.0, 4.0], 2.0);
    assert_eq!(s.dash, Dash::new(&[1.0, 4.0], 2.0));
    assert_eq!(s.dash.map(|d| d.lengths().to_vec()), Some(vec![1.0, 4.0]));
}

#[test]
fn stroke_with_a_pattern_that_draws_nothing_stays_solid() {
    let s = Stroke::new(Color::BLACK, 1.0).with_dash(&[0.0, 0.0], 0.0);
    assert_eq!(s.dash, None);
}

#[test]
fn scaling_a_stroke_scales_its_dash() {
    use crate::Scale;
    let s = Stroke::new(Color::BLACK, 1.0)
        .with_dash(&[1.0, 4.0], 1.0)
        .scale(2.0);
    assert_eq!(s.dash, Dash::new(&[2.0, 8.0], 2.0));
}

#[test]
fn a_color_with_no_alpha_is_clear_whatever_its_channels() {
    assert!(Paint::Solid(Color::WHITE.with_alpha(0.0)).is_clear());
    assert!(!Paint::Solid(Color::WHITE.with_alpha(0.004)).is_clear());
}

#[test]
fn a_gradient_is_clear_only_when_every_stop_is() {
    let gradient = |end: Color| {
        Paint::Gradient(super::super::gradient::Gradient::radial(
            geometry_core::Point::new(0.0, 0.0),
            4.0,
            &[(0.0, Color::TRANSPARENT), (1.0, end)],
        ))
    };
    assert!(gradient(Color::TRANSPARENT).is_clear());
    assert!(!gradient(Color::BLACK).is_clear());
}

#[test]
fn a_shadow_in_a_color_with_no_alpha_paints_nothing() {
    assert!(!Shadow::new(0.0, 4.0, 12.0, Color::TRANSPARENT).paints());
    assert!(Shadow::new(0.0, 4.0, 12.0, Color::BLACK.with_alpha(0.1)).paints());
}
