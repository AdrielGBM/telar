//! What a hand does before it presses something: scrolls it into view, sees what of it is shown, and finds whether something else lies over it. For what drives a surface as a person would, a scripted play above all.

use geometry_core::Rect;
use layout_core::NodeId;
use platform_core::{AccessAction, AccessNode, AccessOrigin, Event};
use reactive_core::{ReadSignal, SurfaceHandle, current_surface};
use renderer_core::SurfaceKey;

use crate::accessibility::whole;
use crate::input_region::{self, InputMode};
use crate::scroll_viewports_of;

/// How far a scroll moves to bring something into view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    /// No further than it has to.
    Nearest,
    /// Until it stands in the middle of the view, clear of whatever is drawn over the view's edges.
    Centered,
}

reactive_core::dropless_thread_local! {
    static LANDED: released Option<Vec<(Option<SurfaceHandle>, NodeId)>> = const { None };
}

/// Notes that the move `event`, in the space `node` is laid out in at `laid`, is being delivered to it, for the [`landing`] under way if there is one.
pub(crate) fn note_landing(node: NodeId, laid: Option<&ReadSignal<Rect>>, event: &Event) {
    let Event::PointerMoved { x, y, .. } = event else {
        return;
    };
    if crate::pointer_occluded()
        || LANDED.with(|landed| landed.borrow().is_none())
        || input_region::mode_of(node) == InputMode::Transparent
    {
        return;
    }
    let on_it = laid.is_some_and(|laid| {
        input_region::target_for(node, laid.peek(), event).contains(*x as f32, *y as f32)
    });
    if on_it {
        LANDED.with(|landed| {
            if let Some(landed) = &mut *landed.borrow_mut() {
                landed.push((current_surface(), node));
            }
        });
    }
}

/// The boxes the move `dispatch` hands a surface lands on: those under the point with nothing drawn over them there, outermost first, as a snapshot of the surface entered now names each box whole.
pub(crate) fn landing(dispatch: impl FnOnce()) -> Vec<AccessOrigin> {
    let own = current_surface();
    LANDED.with(|landed| *landed.borrow_mut() = Some(Vec::new()));
    dispatch();
    let landed = LANDED.with(|landed| landed.borrow_mut().take());
    landed
        .unwrap_or_default()
        .into_iter()
        .map(|(surface, node)| AccessOrigin {
            surface: surface
                .filter(|surface| Some(*surface) != own)
                .map(|surface| SurfaceKey(surface.raw())),
            ..whole(node)
        })
        .collect()
}

/// The box `node`, of a snapshot of the surface entered now, was read from, where that surface drew it.
fn own_box(node: &AccessNode) -> Option<NodeId> {
    match node.origin.surface {
        None => node.origin.element.map(|element| NodeId::from(element.0)),
        Some(_) => None,
    }
}

/// Scrolls `node`, of a snapshot of the surface entered now, into view in every scroll it sits in. One of a nested surface is asked to come into view there, through `dispatch`.
pub(crate) fn reveal(node: &AccessNode, reveal: Reveal, dispatch: impl FnOnce(&Event)) {
    match (own_box(node), node.id) {
        (Some(node), _) => {
            let mut item = node;
            for viewport in scroll_viewports_of(node) {
                match reveal {
                    Reveal::Nearest => viewport.reveal(item, 0.0),
                    Reveal::Centered => {
                        let _ = viewport.reveal_at_center(item);
                    }
                }
                item = viewport.area();
            }
        }
        (None, Some(id)) => {
            crate::accessibility::perform_action(id, AccessAction::ScrollIntoView, dispatch)
        }
        (None, None) => {}
    }
}

/// The part of `node`, of a snapshot of the surface entered now, that is shown: what every scroll and clip around it and the edge of the surface leave of its rect. `None` where they leave nothing.
pub(crate) fn shown(node: &AccessNode) -> Option<Rect> {
    let surface = layout_reactive::peek_surface_size();
    let on_surface = node
        .rect
        .intersect(Rect::new(0.0, 0.0, surface.width, surface.height))?;
    match own_box(node) {
        Some(drawn) => on_surface.intersect(input_region::drawn_bounds(drawn)?),
        None => Some(on_surface),
    }
}
