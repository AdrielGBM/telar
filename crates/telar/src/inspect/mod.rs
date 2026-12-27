//! Reading a surface the way the inspection panels and the accessibility checks read it.
//!
//! [`snapshot`] is what a reader is told about the surface entered, read from the commands it drew, and [`FrameReading`] the same frame box by box, as a checker asks of it. [`a11y::check`] reports what would keep someone from using one surface, from a [`Frame`] of it and its snapshot; [`audit`] is what a reader is told about a whole surface and what checking it finds, the surfaces nested in its frame included, each read in its own world. The devtools and the workshop show the same audit, of the window and of a canvas, so the two agree wherever they show the same thing.

pub mod a11y;
pub(crate) mod frame;
mod structure;

pub use frame::{Frame, FrameAccess};
pub use ui_core::accessibility::{FrameReading, snapshot};

use platform_core::AccessAudit;
use ui_core::accessibility::{SurfaceTree, graft, surface_tree};

use crate::{Color, DrawCommand, Rect, Size};

/// What a reader is told about the surface entered now, which drew `commands`, and what [`a11y::check`] finds in it — and the same for every surface nested in its frame, each read and checked in its own world and placed where the frame shows it, inside the node it is drawn in. A [foreign](ui_core::ForeignSurface) one, which has no world here, is read and checked where its world is, as [`ForeignSurface::access_audit`](ui_core::ForeignSurface::access_audit) reports it, with `background` behind it, and read unchecked as it reports itself where it cannot check itself.
///
/// `background` is what shows behind everything the commands draw, where it is known. Read with the surface entered and before anything in it changes, as the checks are.
pub fn audit(commands: &[DrawCommand], background: Option<Color>) -> AccessAudit {
    audit_over(commands, background, &|_, _| background)
}

/// [`audit`] of a surface whose frame shows `behind` under a point, in its own coordinates, wherever it paints nothing opaque itself.
fn audit_over(
    commands: &[DrawCommand],
    background: Option<Color>,
    behind: &dyn Fn(f32, f32) -> Option<Color>,
) -> AccessAudit {
    let SurfaceTree { nodes, nested } = surface_tree(commands);
    let frame = Frame::new(commands, Size::ZERO)
        .with_direction(crate::peek_direction())
        .with_lang(i18n_core::peek_locale())
        .with_background(background)
        .with_access(Some(FrameAccess::with_snapshot(commands, nodes.clone())));
    let mut violations = a11y::check_over(&frame, &nodes, behind).violations;
    let painted = (!nested.is_empty()).then(|| a11y::Painted::of(&frame));
    let mut grafts = Vec::new();
    for (nested, parent) in nested {
        let inner = match nested.foreign() {
            Some(foreign) => foreign
                .access_audit(background)
                .unwrap_or_else(|| AccessAudit {
                    nodes: foreign.access_snapshot(),
                    violations: Vec::new(),
                }),
            None => {
                let audited = nested.with_entered(|| {
                    let painted = painted.as_ref().expect("read once a surface is nested");
                    let under = |x: f32, y: f32| {
                        let at = nested.place_rect(Rect::new(x, y, 0.0, 0.0));
                        painted.at(at.x, at.y, behind(at.x, at.y))
                    };
                    audit_over(&commands[nested.commands.clone()], None, &under)
                });
                let Some(audited) = audited else {
                    continue;
                };
                audited
            }
        };
        grafts.push((
            parent,
            inner
                .nodes
                .into_iter()
                .map(|node| nested.place(node))
                .collect(),
        ));
        violations.extend(inner.violations.into_iter().map(|violation| {
            let rect = violation.rect.map(|rect| nested.place_rect(rect));
            violation.at(rect)
        }));
    }
    AccessAudit {
        nodes: graft(nodes, grafts, frame.direction),
        violations,
    }
}

#[cfg(test)]
#[path = "inspect.test.rs"]
mod tests;
