[logic]
use std::sync::Arc;

fn arrow(cx: f32, cy: f32, size: f32) -> PathData {
    let hs = size * 0.5;
    let head = size * 0.35;
    let sh = size * 0.18;
    PathData::new()
        .move_to(Point::new(cx - hs, cy - sh))
        .line_to(Point::new(cx + hs - head, cy - sh))
        .line_to(Point::new(cx + hs - head, cy - hs * 0.5))
        .line_to(Point::new(cx + hs, cy))
        .line_to(Point::new(cx + hs - head, cy + hs * 0.5))
        .line_to(Point::new(cx + hs - head, cy + sh))
        .line_to(Point::new(cx - hs, cy + sh))
        .close()
}

// Widest x reached by the fixed-coordinate cells below; the drawing is scaled to fit narrower canvases.
const TRANSFORMS_DESIGN_W: f32 = 640.0;

fn draw_transforms(rect: Rect) -> RenderNode {
    let t = crate::core::theme::theme();
    let muted = t.muted;
    let palette = [t.primary, t.success, t.warning, t.danger, t.purple];
    let mut kids: Vec<RenderNode> = Vec::new();

    kids.push(RenderNode::text(
        telar::static_rc_str!("scale around center — 0.5× · 0.75× · 1× · 1.5× · 2×"),
        Rect {
            x: 0.0,
            y: 8.0,
            width: 640.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));
    let scales = [0.5f32, 0.75, 1.0, 1.5, 2.0];
    for (i, (&s, &color)) in scales.iter().zip(palette.iter()).enumerate() {
        let cx = i as f32 * 130.0 + 40.0;
        let cy = 70.0f32;
        let m = Transform::scale_around(s, s, cx, cy);
        kids.push(RenderNode::transform_with(
            m,
            [RenderNode::rect(
                Rect {
                    x: cx - 26.0,
                    y: cy - 26.0,
                    width: 52.0,
                    height: 52.0,
                },
                RectStyle::filled(color, 6.0),
            )],
        ));
    }

    kids.push(RenderNode::text(
        telar::static_rc_str!("rotate around center — 0° · 30° · 60° · 90° · 120°"),
        Rect {
            x: 0.0,
            y: 140.0,
            width: 640.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));
    let angles = [0.0f32, 30.0, 60.0, 90.0, 120.0];
    for (i, (&a, &color)) in angles.iter().zip(palette.iter()).enumerate() {
        let cx = i as f32 * 130.0 + 45.0;
        let cy = 200.0f32;
        let m = Transform::rotate_around(a, cx, cy);
        kids.push(RenderNode::transform_with(
            m,
            [RenderNode::path(
                Arc::new(arrow(cx, cy, 54.0)),
                PathStyle::default().with_fill(color),
            )],
        ));
    }

    kids.push(RenderNode::text(
        telar::static_rc_str!("compose — rotate then scale (transforms multiply)"),
        Rect {
            x: 0.0,
            y: 270.0,
            width: 640.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));
    let steps = [0.0f32, 20.0, 40.0, 60.0, 80.0];
    for (i, &a) in steps.iter().enumerate() {
        let cx = i as f32 * 130.0 + 40.0;
        let cy = 325.0f32;
        let s = 1.0 - i as f32 * 0.16;
        let m = Transform::rotate_around(a, cx, cy).then(Transform::scale_around(s, s, cx, cy));
        kids.push(RenderNode::transform_with(
            m,
            [RenderNode::rect(
                Rect {
                    x: cx - 26.0,
                    y: cy - 26.0,
                    width: 52.0,
                    height: 52.0,
                },
                RectStyle::filled(palette[i % palette.len()], 8.0),
            )],
        ));
    }

    let scale = (rect.width / TRANSFORMS_DESIGN_W).min(1.0);
    RenderNode::transform_with(Transform::scale_around(scale, scale, 0.0, 0.0), kids)
}

[view]
canvas paint:draw_transforms width:100% height:360 a11y_label:"Squares scaled, arrows rotated, and squares rotated then scaled"
