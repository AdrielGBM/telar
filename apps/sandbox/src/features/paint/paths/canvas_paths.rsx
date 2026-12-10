[logic]
use std::sync::Arc;

// The widest x the fixed-coordinate art reaches, so the drawing can be scaled to fit a narrower canvas.
const PATHS_DESIGN_W: f32 = 520.0;

fn draw_paths(rect: Rect) -> RenderNode {
    let t = crate::core::theme::theme();
    let (primary, success, danger, warning, purple, ink, muted) = (
        t.primary, t.success, t.danger, t.warning, t.purple, t.ink, t.muted,
    );
    let mut kids: Vec<RenderNode> = Vec::new();

    let triangle = Arc::new(PathData::polygon(&[
        Point::new(60.0, 30.0),
        Point::new(110.0, 120.0),
        Point::new(10.0, 120.0),
    ]));
    kids.push(RenderNode::path(
        triangle,
        PathStyle::default().with_fill(primary),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("polygon fill"),
        Rect {
            x: 0.0,
            y: 128.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let star = {
        let (cx, cy, outer, inner) = (230.0f32, 76.0f32, 48.0f32, 20.0f32);
        let pts: Vec<Point> = (0..10)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 10.0 - std::f32::consts::FRAC_PI_2;
                let r = if i % 2 == 0 { outer } else { inner };
                Point::new(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        Arc::new(PathData::polygon(&pts))
    };
    kids.push(RenderNode::path(
        star,
        PathStyle::default()
            .with_fill(warning)
            .with_stroke(Stroke::new(ink, 1.5)),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("fill + stroke"),
        Rect {
            x: 175.0,
            y: 128.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let donut = Arc::new(
        PathData::new()
            .move_to(Point::new(360.0, 30.0))
            .line_to(Point::new(460.0, 30.0))
            .line_to(Point::new(460.0, 120.0))
            .line_to(Point::new(360.0, 120.0))
            .close()
            .move_to(Point::new(385.0, 55.0))
            .line_to(Point::new(435.0, 55.0))
            .line_to(Point::new(435.0, 95.0))
            .line_to(Point::new(385.0, 95.0))
            .close(),
    );
    kids.push(RenderNode::path(
        donut,
        PathStyle::default()
            .with_fill(purple)
            .with_fill_rule(FillRule::EvenOdd),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("even-odd fill"),
        Rect {
            x: 350.0,
            y: 128.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let quad = Arc::new(
        PathData::new()
            .move_to(Point::new(10.0, 250.0))
            .quad_to(Point::new(80.0, 180.0), Point::new(150.0, 250.0)),
    );
    kids.push(RenderNode::path(
        quad,
        PathStyle::default().with_stroke(Stroke::new(success, 3.0).with_cap(LineCap::Round)),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("quad_to arch"),
        Rect {
            x: 0.0,
            y: 258.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let cubic = Arc::new(PathData::new().move_to(Point::new(185.0, 200.0)).cubic_to(
        Point::new(260.0, 200.0),
        Point::new(185.0, 250.0),
        Point::new(260.0, 250.0),
    ));
    kids.push(RenderNode::path(
        cubic,
        PathStyle::default().with_stroke(Stroke::new(danger, 3.0).with_cap(LineCap::Round)),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("cubic_to S-curve"),
        Rect {
            x: 175.0,
            y: 258.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let k = 0.5523f32;
    let (cx, cy, r) = (410.0f32, 220.0f32, 34.0f32);
    let circle = Arc::new(
        PathData::new()
            .move_to(Point::new(cx, cy - r))
            .cubic_to(
                Point::new(cx + k * r, cy - r),
                Point::new(cx + r, cy - k * r),
                Point::new(cx + r, cy),
            )
            .cubic_to(
                Point::new(cx + r, cy + k * r),
                Point::new(cx + k * r, cy + r),
                Point::new(cx, cy + r),
            )
            .cubic_to(
                Point::new(cx - k * r, cy + r),
                Point::new(cx - r, cy + k * r),
                Point::new(cx - r, cy),
            )
            .cubic_to(
                Point::new(cx - r, cy - k * r),
                Point::new(cx - k * r, cy - r),
                Point::new(cx, cy - r),
            )
            .close(),
    );
    kids.push(RenderNode::path(
        circle,
        PathStyle::default()
            .with_fill(primary)
            .with_shadow(Shadow::new(3.0, 5.0, 8.0, Color::rgba(0.0, 0.0, 0.0, 0.4))),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("path + drop shadow"),
        Rect {
            x: 350.0,
            y: 268.0,
            width: 170.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let scale = (rect.width / PATHS_DESIGN_W).min(1.0);
    RenderNode::transform_with(Transform::scale_around(scale, scale, 0.0, 0.0), kids)
}

[view]
canvas paint:draw_paths width:100% height:300 a11y_label:"Polygons, curves, an even-odd fill and a shadowed circle"
