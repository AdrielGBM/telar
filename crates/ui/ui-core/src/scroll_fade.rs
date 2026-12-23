//! A scroll's edges faded where there is more of its content past them.

use geometry_core::{Insets, Point, Rect};
use renderer_core::{Color, EdgeFade, Gradient, Paint, RectStyle};
use ui_tree::RenderNode;

use crate::scroll_area::Travel;

/// How a view `viewport` fades toward its edges while it shows the content from `(x, y)` along the travels `across` and `down`, with `whole` drawn over it: along each edge as deep as `depth`, never deeper than the content still runs past that edge nor than half the view. `None` while nothing runs past any edge.
pub(crate) fn edge_fade(
    viewport: Rect,
    (x, y): (f32, f32),
    (across, down): (Travel, Travel),
    depth: f32,
    whole: Vec<(Rect, f32)>,
) -> Option<EdgeFade> {
    let side = |past: f32, view: f32| past.min(depth).min(view / 2.0).max(0.0);
    let depth = Insets::new(
        side(y - down.lowest(), viewport.height),
        side(across.highest() - x, viewport.width),
        side(down.highest() - y, viewport.height),
        side(x - across.lowest(), viewport.width),
    );
    (depth != Insets::default()).then(|| EdgeFade {
        depth,
        whole: whole.into(),
    })
}

/// `drawn` seen through `fade` over `viewport`: faded toward each edge as deep as the fade says, and as whole as it says under what is drawn over it.
pub(crate) fn through(fade: &EdgeFade, viewport: Rect, drawn: RenderNode) -> RenderNode {
    let Rect {
        x,
        y,
        width,
        height,
    } = viewport;
    let depth = fade.depth;
    let across = ramp(
        viewport,
        (Point::new(x, y), Point::new(x + width, y)),
        width,
        (depth.left, depth.right),
    );
    let down = ramp(
        viewport,
        (Point::new(x, y), Point::new(x, y + height)),
        height,
        (depth.top, depth.bottom),
    );
    let edges = match (across, down) {
        (Some(across), Some(down)) => RenderNode::masked(down, across),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => return drawn,
    };
    let whole = fade.whole.iter().map(|(at, kept)| {
        RenderNode::rect(
            Rect::new(x + at.x, y + at.y, at.width, at.height),
            RectStyle::filled(Color::BLACK.with_alpha(*kept), 0.0),
        )
    });
    RenderNode::masked(
        RenderNode::group(std::iter::once(edges).chain(whole)),
        drawn,
    )
}

/// `viewport` covered from `line.0` to `line.1`, `length` apart, clear at either end that fades and whole once `near` and `far` in from them; `None` when neither end fades.
fn ramp(
    viewport: Rect,
    line: (Point, Point),
    length: f32,
    (near, far): (f32, f32),
) -> Option<RenderNode> {
    if near <= 0.0 && far <= 0.0 {
        return None;
    }
    let mut stops = Vec::with_capacity(4);
    if near > 0.0 {
        stops.push((0.0, Color::TRANSPARENT));
    }
    stops.push((near / length, Color::BLACK));
    stops.push((1.0 - far / length, Color::BLACK));
    if far > 0.0 {
        stops.push((1.0, Color::TRANSPARENT));
    }
    let paint = Paint::Gradient(Gradient::linear(line.0, line.1, &stops));
    Some(RenderNode::rect(
        viewport,
        RectStyle {
            fill: Some(paint),
            ..RectStyle::default()
        },
    ))
}

/// A frame `reach` wide along the inside of the edges of a box `width` by `height`, placed from its top-left corner, as four strips.
pub(crate) fn frame(width: f32, height: f32, reach: f32) -> [Rect; 4] {
    let reach = reach.min(width / 2.0).min(height / 2.0).max(0.0);
    let side = (height - 2.0 * reach).max(0.0);
    [
        Rect::new(0.0, 0.0, width, reach),
        Rect::new(0.0, height - reach, width, reach),
        Rect::new(0.0, reach, reach, side),
        Rect::new(width - reach, reach, reach, side),
    ]
}
