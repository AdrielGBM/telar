[logic]
use crate::layout::framed::framed::concentric;
use crate::shared;
use telar::{BorderRadius, Clip, ControlSize, Rect, RectStyle, RenderNode, ShapeStyle};

/// The squares a translucent color is shown over, so how much shows through can be seen: inside the hairline of what is drawn over it, cut to the corner `radius` leaves there, so none of it shows past the hairline's antialiased edge.
pub(crate) struct Props {
    /// How large the picker is drawn, which the squares follow.
    pub size: ControlSize,
    /// The corner of what is drawn over it.
    pub radius: Reactive<f32>,
}

let size = props.size;
let squares = move |rect: Rect| {
    let light = shared::surface();
    let dark = shared::border().over(light);
    let cell = shared::gap_sm(size);
    let columns = (rect.width / cell).ceil() as usize;
    let rows = (rect.height / cell).ceil() as usize;
    let mut cells = vec![RenderNode::rect(
        rect,
        RectStyle::default().with_fill(light),
    )];
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let x = column as f32 * cell;
            let y = row as f32 * cell;
            cells.push(RenderNode::rect(
                Rect::new(x, y, cell.min(rect.width - x), cell.min(rect.height - y)),
                RectStyle::default().with_fill(dark),
            ));
        }
    }
    RenderNode::group(cells)
};

[view]
canvas paint:squares absolute a11y:hidden
        inset_top:(shared::border_width()) inset_bottom:(shared::border_width()) inset_start:(shared::border_width()) inset_end:(shared::border_width())
        clip:(Clip::both().rounded(BorderRadius::all(concentric($props.radius, shared::border_width()))).paint_only())
