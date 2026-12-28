use super::*;

#[test]
fn overlaps_no_clip() {
    assert!(
        overlaps(0.0, 0.0, 10.0, 10.0, None),
        "with no clip every rect is visible"
    );
}

#[test]
fn overlaps_inside_clip() {
    let clip = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert!(
        overlaps(10.0, 10.0, 20.0, 20.0, Some(clip)),
        "the rect sits inside the clip"
    );
}

#[test]
fn overlaps_outside_clip() {
    let clip = Rect::new(0.0, 0.0, 10.0, 10.0);
    assert!(
        !overlaps(20.0, 20.0, 5.0, 5.0, Some(clip)),
        "the rect falls outside the clip entirely"
    );
}

#[test]
fn expand_for_shadow_expands_all_sides() {
    let r = Rect::new(10.0, 10.0, 20.0, 20.0);
    let result = expand_for_shadow(r, 5.0, 2.0, 0.0, 0.0);
    assert!(
        result.x < r.x,
        "a shadow must grow the left edge: {result:?} from {r:?}"
    );
    assert!(
        result.y < r.y,
        "a shadow must grow the top edge: {result:?} from {r:?}"
    );
    assert!(
        result.x + result.width > r.x + r.width,
        "a shadow must grow the right edge: {result:?} from {r:?}"
    );
    assert!(
        result.y + result.height > r.y + r.height,
        "a shadow must grow the bottom edge: {result:?} from {r:?}"
    );
}

#[test]
fn transform_clip_rect_identity() {
    let r = transform_clip_rect(Transform::IDENTITY, Rect::new(10.0, 20.0, 30.0, 40.0));
    assert_eq!(r.x, 10.0);
    assert_eq!(r.y, 20.0);
    assert_eq!(r.width, 30.0);
    assert_eq!(r.height, 40.0);
}

#[test]
fn transform_clip_rect_scale() {
    let scale = Transform::scale_around(2.0, 2.0, 0.0, 0.0);
    let r = transform_clip_rect(scale, Rect::new(5.0, 5.0, 10.0, 10.0));
    assert!((r.x - 10.0).abs() < 1e-4, "{r:?}");
    assert!((r.y - 10.0).abs() < 1e-4, "{r:?}");
    assert!((r.width - 20.0).abs() < 1e-4, "{r:?}");
    assert!((r.height - 20.0).abs() < 1e-4, "{r:?}");
}

fn stroked_line(points: &[(f32, f32)], stroke: Stroke) -> DrawCommand {
    let mut path = crate::PathData::new();
    for (at, &(x, y)) in points.iter().enumerate() {
        let point = geometry_core::Point::new(x, y);
        path = match at {
            0 => path.move_to(point),
            _ => path.line_to(point),
        };
    }
    DrawCommand::Path {
        data: std::sync::Arc::new(path),
        style: std::sync::Arc::new(crate::PathStyle {
            stroke: Some(stroke),
            ..Default::default()
        }),
    }
}

fn painted(command: &DrawCommand, matrix: Transform) -> Rect {
    command_visual_rect(command, matrix, &FontMetrics::default()).expect("it paints")
}

/// Left out, the outer edge of a stroke that moves is never repainted, and it leaves a trail behind it.
#[test]
fn a_stroke_reaches_half_its_width_past_its_path() {
    let stroke = Stroke::new(crate::Color::BLACK, 6.0);
    let line = stroked_line(&[(10.0, 10.0), (40.0, 10.0)], stroke);
    let expected = Rect::new(7.0, 7.0, 36.0, 6.0);
    assert_eq!(painted(&line, Transform::IDENTITY), expected);
}

#[test]
fn a_sharp_corner_of_a_stroke_reaches_further_than_its_sides() {
    let corner = [(0.0, 0.0), (40.0, 0.0), (0.0, 10.0)];
    let stroke = Stroke::new(crate::Color::BLACK, 4.0);
    let right = |stroke| {
        let painted = painted(&stroked_line(&corner, stroke), Transform::IDENTITY);
        painted.x + painted.width
    };
    // The two sides meet at an angle of atan(10 / 40), and the point sticks out by half the width over the sine of half of it.
    let point = 40.0 + 2.0 / (0.25_f32.atan() / 2.0).sin();
    let cut_at_the_limit = 40.0 + 2.0 * MITER_LIMIT;
    assert!(right(stroke) >= point.min(cut_at_the_limit));
    assert_eq!(right(stroke.with_join(LineJoin::Round)), 42.0);
}

#[test]
fn a_stroke_drawn_larger_reaches_as_much_further() {
    let stroke = Stroke::new(crate::Color::BLACK, 6.0);
    let line = stroked_line(&[(10.0, 10.0), (40.0, 10.0)], stroke);
    let larger = Transform::scale_around(2.0, 3.0, 0.0, 0.0);
    assert_eq!(painted(&line, larger), Rect::new(14.0, 21.0, 72.0, 18.0));
}

#[test]
fn a_shadow_drawn_larger_reaches_as_much_further() {
    let shadow = Shadow::new(4.0, 0.0, 0.0, crate::Color::BLACK);
    let command = DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        style: std::sync::Arc::new(crate::RectStyle {
            shadow: Some(shadow),
            ..Default::default()
        }),
    };
    let right = |matrix| {
        let painted = painted(&command, matrix);
        painted.x + painted.width
    };
    let twice = right(Transform::scale_around(2.0, 2.0, 0.0, 0.0));
    assert_eq!(twice, right(Transform::IDENTITY) * 2.0);
}

/// The last line of a text is drawn whole when it starts inside the box, however little of it fits.
#[test]
fn a_text_taller_than_its_box_paints_past_the_bottom_of_it() {
    let text = DrawCommand::Text {
        text: std::sync::Arc::from("typo"),
        spans: None,
        rect: Rect::new(0.0, 0.0, 40.0, 2.0),
        style: std::sync::Arc::new(TextStyle::new(20.0, crate::Color::BLACK)),
    };
    let painted = painted(&text, Transform::IDENTITY);
    assert!(painted.y + painted.height >= 20.0, "{painted:?}");
}

/// A wavy underline swings below where a straight one lies, so what a text paints reaches further down with one.
#[test]
fn a_wavy_underline_paints_further_below_its_text_than_a_straight_one() {
    let bottom = |style: TextStyle| {
        let text = DrawCommand::Text {
            text: std::sync::Arc::from("typo"),
            spans: None,
            rect: Rect::new(0.0, 0.0, 40.0, 20.0),
            style: std::sync::Arc::new(style),
        };
        let painted = command_visual_rect(&text, Transform::IDENTITY, &FontMetrics::default())
            .expect("a text paints");
        painted.y + painted.height
    };
    let straight = crate::TextStyle::new(14.0, crate::Color::BLACK).with_underline(true);
    let wavy = straight
        .clone()
        .with_decoration_style(DecorationStyle::Wavy);
    assert!(bottom(wavy) > bottom(straight));
}
