[logic]
use std::sync::Arc;

const MONTHS: [(&str, f32); 3] = [("Jan", 12.0), ("Feb", 20.0), ("Mar", 30.0)];

fn draw_sales(rect: Rect) -> RenderNode {
    let t = crate::theme::theme();
    let baseline = rect.height - 20.0;
    let step = rect.width / MONTHS.len() as f32;
    let scale = (baseline - 8.0) / 30.0;
    let bars = MONTHS.iter().enumerate().flat_map(|(i, (month, sales))| {
        let x = i as f32 * step + step * 0.25;
        let top = baseline - sales * scale;
        let bar = Arc::new(PathData::polygon(&[
            Point::new(x, top),
            Point::new(x + step * 0.5, top),
            Point::new(x + step * 0.5, baseline),
            Point::new(x, baseline),
        ]));
        [
            RenderNode::path(bar, PathStyle::default().with_fill(t.primary)),
            RenderNode::text(
                *month,
                Rect::new(i as f32 * step, baseline + 4.0, step, 16.0),
                TextStyle::new(12.0, t.muted).with_text_align(TextAlign::Center),
            ),
        ]
    });
    let axis = Arc::new(
        PathData::new()
            .move_to(Point::new(0.0, baseline))
            .line_to(Point::new(rect.width, baseline)),
    );
    RenderNode::group(bars.chain([RenderNode::path(
        axis,
        PathStyle::default().with_stroke(Stroke::new(t.ink, 1.0)),
    )]))
}

[view]
canvas paint:draw_sales width:240 height:140 a11y_label:"Sales by month: 12 in January, 20 in February, 30 in March"

[previews "Drawing/Canvas" layout:padded]
A `canvas` paints whatever its `paint:` closure draws. With `a11y_label:` it is one picture under that name, the bars and the words it paints included, so a reader hears the name and nothing it draws on its own.

[preview "Named chart" matrix:themes]
sales_chart

[play]
canvas.expect(
    by_role(Role::Drawing).named("Sales by month: 12 in January, 20 in February, 30 in March"),
)?;
canvas.expect_text("Jan")?;
canvas.expect_absent(by_text("Jan"))?;
canvas.expect_accessible()?;
