//! [`FramedContext`]: the membership a framed box gives what sits at its edges, through which a control set there rounds its corners concentric with the frame's.

use std::cell::Cell;
use std::rc::Rc;

use telar::{Membership, Reactive, RwSignal, on_cleanup, signal};

/// The membership a framed box gives the controls it sets at its edges, as a text input gives what its `leading` and `trailing` hold and a tag what its `action` holds, so their corners follow the frame's.
///
/// A control set at the edge stands as far from the frame's side as from its top and bottom, the [`inset`](Self::inset) the frame keeps for a control of its height, so the frame's corner and the control's curve about one center when the control's radius is the frame's less that inset. A member finds the frame with [`use_membership`](telar::use_membership) as it builds, says how tall it stands with [`stands`](Self::stands), and rounds its corners to [`concentric`](Self::concentric) for that height, in place of its own radius, since the frame's corner is the shape the control is set into; a `button` does. Content that says nothing, such as a glyph, stands where the frame places content of its own. The frame states the radius it paints, whatever set it, and every corner of it is rounded alike, so the rule is the same on either side and in either writing direction.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from a member is rounded as it always is.
#[derive(Clone)]
pub struct FramedContext {
    radius: Reactive<f32>,
    inset: Rc<dyn Fn(f32) -> f32>,
    standing: RwSignal<Vec<(u64, Reactive<f32>)>>,
    next: Rc<Cell<u64>>,
}

impl Membership for FramedContext {}

impl FramedContext {
    /// The membership for a frame painted with corners of `radius` ([`BorderRadius::FULL`](telar::BorderRadius::FULL) for as round as the frame allows), which sets a control `height` tall `inset(height)` in from its outer edge on every side, each read as it changes.
    pub fn new(radius: impl Fn() -> f32 + 'static, inset: impl Fn(f32) -> f32 + 'static) -> Self {
        Self {
            radius: Reactive::of(radius),
            inset: Rc::new(inset),
            standing: signal(Vec::new()),
            next: Rc::default(),
        }
    }

    /// Says how tall the control being built stands at the frame's edge, read as it changes, so the frame keeps it [`inset`](Self::inset) from its side as from its top and bottom. Said by a control being built, and withdrawn when that control is cleaned up.
    pub fn stands(&self, height: impl Fn() -> f32 + 'static) {
        let id = self.next.get();
        self.next.set(id + 1);
        self.standing
            .update(|standing| standing.push((id, Reactive::of(height))));
        let standing = self.standing;
        on_cleanup(move || standing.update(|standing| standing.retain(|(held, _)| *held != id)));
    }

    /// How tall the tallest control standing at the frame's edge is, or `None` while no control has said.
    pub fn standing_height(&self) -> Option<f32> {
        self.standing.with(|standing| {
            standing
                .iter()
                .map(|(_, height)| height.get())
                .reduce(f32::max)
        })
    }

    /// How far in from the frame's outer edge a control `height` tall stands, from the side as from the top and the bottom.
    pub fn inset(&self, height: f32) -> f32 {
        (self.inset)(height)
    }

    /// The corner radius for a control `height` tall set at the frame's edge: the frame's radius, as round as the frame around the control can be, less the [`inset`](Self::inset) between them, never below `0`.
    pub fn concentric(&self, height: f32) -> f32 {
        let inset = self.inset(height);
        let around = height + inset * 2.0;
        concentric(self.radius.get().min(around / 2.0), inset)
    }
}

/// The radius of a corner `inset` inside one of radius `outer`, so the two curve about one center: `outer` less `inset`, never below `0`.
pub(crate) fn concentric(outer: f32, inset: f32) -> f32 {
    (outer - inset).max(0.0)
}

/// The corner of a box `height` tall: concentric with the frame `framed` it is set into, or `own` outside one.
pub(crate) fn corner_in(framed: Option<&FramedContext>, own: f32, height: f32) -> f32 {
    framed.map_or(own, |frame| frame.concentric(height))
}

#[cfg(test)]
#[path = "framed.test.rs"]
mod tests;
