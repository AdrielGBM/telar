[logic]
use telar::{Color, Rect, RectStyle, RenderNode};

fn stripes(count: usize) -> impl Fn(Rect) -> RenderNode {
    move |area: Rect| {
        let width = area.width / (count * 2) as f32;
        let bars = (0..count)
            .map(|index| {
                let bar = Rect {
                    x: width * (index * 2) as f32,
                    y: 0.0,
                    width,
                    height: area.height,
                };
                let shade = 0.3 + 0.7 * index as f32 / count as f32;
                RenderNode::rect(
                    bar,
                    RectStyle::default().with_fill(Color::rgba(0.2, 0.4, 0.9, shade)),
                )
            })
            .collect::<Vec<_>>();
        RenderNode::group(bars)
    }
}

[previews "Built-in tags/canvas" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
canvas paint:(stripes(6)) width:192 height:96 a11y_label:"Canvas"

[preview "Following state" signals(count:4.0f32)]
col gap:12 width:240
    canvas paint:(move |area| stripes($count as usize)(area)) width:100% height:96 a11y_label:"Stripes"
    slider value:count min:1.0 max:12.0 step:1.0 label:"Stripes"
