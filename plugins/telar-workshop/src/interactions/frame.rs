//! A frame a step left, drawn again: over the canvas in place of the live preview while the step is picked, and small beside a step that failed.

use telar::preview::Frame;
use telar::{DrawCommand, Rect, RenderNode, Size, Transform, composite_surface};

/// `frame` scaled to fit `rect` whole, centered in it, and clipped to its own size.
///
/// The boxes and surfaces its commands name are left out: they belong to the canvas that drew them, and drawn again here they would tell a reader of controls that are only pictured.
pub(super) fn drawn(frame: &Frame, rect: Rect) -> RenderNode {
    let Size { width, height } = frame.size;
    if width <= 0.0 || height <= 0.0 {
        return RenderNode::Empty;
    }
    let scale = (rect.width / width).min(rect.height / height);
    let x = rect.x + (rect.width - width * scale) / 2.0;
    let y = rect.y + (rect.height - height * scale) / 2.0;
    let painted = frame
        .commands
        .iter()
        .filter(|command| !is_marker(command))
        .cloned()
        .map(RenderNode::Primitive);
    composite_surface(
        Transform::scale_around(scale, scale, 0.0, 0.0).then(Transform::translate(x, y)),
        frame.size,
        painted,
    )
}

fn is_marker(command: &DrawCommand) -> bool {
    matches!(
        command,
        DrawCommand::PushElement { .. }
            | DrawCommand::PopElement
            | DrawCommand::PushSurface { .. }
            | DrawCommand::PopSurface
    )
}
