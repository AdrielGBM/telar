//! [`JoinedContext`]: the membership a group that joins controls into one shape gives them, and how each control learns which of its sides meet a neighbor.

use std::rc::Rc;

use telar::focus::FocusId;
use telar::{
    Axis, BorderRadius, Membership, NodeId, RectStyle, RwSignal, SurfaceStyle, amend_surface,
    logical_border_radius, logical_border_widths,
};

use crate::shared::members::{MemberId, Members};

/// The membership a group gives the controls it joins into one shape, laid side by side along `axis` with no gap between them, through which each control claims its place and reads which of its sides meet a neighbor.
///
/// The group builds its children with [`Children::build_with_membership`](telar::Children::build_with_membership) and names the box it lays them out in, and each member finds it with [`use_membership`](telar::use_membership), claims its own place with [`claim`](Self::claim) as it builds, and paints through [`JoinedPlace::surface`]. Content shown in an overlay is built where no membership is in force, so a menu or a popover opened from a member holds no members of the group.
///
/// A member's place is where it is drawn among the members drawn now inside the group's box, not when it was built: a member an `if` or a `for` builds again in the middle of the group is still in the middle, one moved by a keyed reorder moves with it, and one that leaves the group or is hidden gives its place up, so its neighbors become the first or the last.
///
/// Every member applies the same rule, which [`JoinedPlace::shape`] is:
///
/// - **Corners.** Both corners on a joined side are square. In a horizontal group the start and end sides follow the writing direction, so in right-to-left text the start side is the right one; in a vertical group the start side is the top and the end side the bottom.
/// - **Frame.** One line stands between two members: a member drops its frame on its joined start side only and keeps it on its end side, so the frame of the member before it is the line between them and no two frames are drawn side by side.
///
/// The rule holds in every state the member paints, hovered, pressed, disabled or on, and over a caller's `style` amendment, which [`JoinedPlace::surface`] runs first. A control outside any group claims nothing and paints as it always has.
#[derive(Clone)]
pub struct JoinedContext {
    axis: Axis,
    members: Members<()>,
}

impl Membership for JoinedContext {}

impl JoinedContext {
    /// The membership for a group that lays its members along `axis` inside its own box, which `group` reads: the box the group builds around them, `None` until it is built. Read reactively, so a group that builds its box after its members passes a signal it sets then. A member counts while it is drawn inside that box, and one not hung there yet, or hung somewhere else, does not.
    pub fn new(axis: Axis, group: impl Fn() -> Option<NodeId> + 'static) -> Self {
        Self {
            axis,
            members: Members::new(group),
        }
    }

    /// Makes the member being built one of the group's, standing where the control whose focus id is written into `focus_id` stands, `None` until one is. A control the member builds again writes its new id there, and the member is followed to it.
    ///
    /// Claimed once per member, where it is built; the place is given up when the owner it was claimed under is cleaned up, as a member a rebuilt branch drops is.
    pub fn claim(&self, focus_id: RwSignal<Option<FocusId>>) -> JoinedPlace {
        JoinedPlace {
            id: self.members.claim(focus_id, ()),
            group: self.clone(),
        }
    }
}

/// Which of a drawn member's two sides along its group's axis meet a neighbor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinedSides {
    /// A member is drawn before this one: true for every drawn member but the first.
    pub start: bool,
    /// A member is drawn after this one: true for every drawn member but the last.
    pub end: bool,
}

/// A member's place in a [`JoinedContext`], which it reads its joined sides and its shape through.
#[derive(Clone)]
pub struct JoinedPlace {
    group: JoinedContext,
    id: MemberId,
}

impl JoinedPlace {
    /// Which of this member's sides meet a neighbor among the members drawn now, read reactively: it changes as members join, leave, move, are hidden or shown, or are built again. `None` while this member is not drawn in the group itself: with no box built, its box outside the group's, or hidden.
    pub fn sides(&self) -> Option<JoinedSides> {
        let drawn = self.group.members.drawn();
        let at = drawn.iter().position(|&id| id == self.id)?;
        Some(JoinedSides {
            start: at > 0,
            end: at + 1 < drawn.len(),
        })
    }

    /// `style` in the joined shape: the corners on each joined side square, and the frame gone from the joined start side. See [`JoinedContext`] for the rule.
    pub fn shape(&self, mut style: RectStyle) -> RectStyle {
        let Some(sides) = self.sides() else {
            return style;
        };
        let square = |joined: bool| joined.then_some(0.0);
        let (start, end) = (square(sides.start), square(sides.end));
        let BorderRadius {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        } = style.radius;
        match self.group.axis {
            Axis::Horizontal => {
                style.radius = logical_border_radius(
                    top_left,
                    top_right,
                    bottom_right,
                    bottom_left,
                    start,
                    end,
                );
                if let Some(border) = &mut style.border {
                    let [top, right, bottom, left] = border.widths;
                    border.widths = logical_border_widths(top, right, bottom, left, start, None);
                }
            }
            Axis::Vertical => {
                style.radius = BorderRadius {
                    top_left: start.unwrap_or(top_left),
                    top_right: start.unwrap_or(top_right),
                    bottom_right: end.unwrap_or(bottom_right),
                    bottom_left: end.unwrap_or(bottom_left),
                };
                if let Some(border) = &mut style.border {
                    border.widths[0] = start.unwrap_or(border.widths[0]);
                }
            }
        }
        style
    }

    /// The amendment a control runs its principal surface through in every state: the caller's `style` alone outside any group, and in one, the caller's `style` first and then the joined [`shape`](Self::shape), so a caller restyling a member cannot round a corner the group joined.
    pub fn surface(place: Option<&JoinedPlace>, caller: SurfaceStyle) -> SurfaceStyle {
        let Some(place) = place.cloned() else {
            return caller;
        };
        Some(Rc::new(move |style| {
            place.shape(amend_surface(style, &caller))
        }))
    }
}

#[cfg(test)]
#[path = "joined.test.rs"]
mod tests;
