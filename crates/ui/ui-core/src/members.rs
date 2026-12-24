//! [`Members`]: the members of a group, in the order they are drawn, each given up when the owner that claimed it is cleaned up.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use layout_core::NodeId;
use reactive_core::{Memo, RwSignal, memo, on_cleanup, signal};

use crate::focus::{self, FocusId};
use crate::input_region::{track_document_position, track_hidden, track_inside};

/// One member of a [`Members`], for as long as it is claimed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemberId(u64);

/// The members of a group, each claimed where it is built and holding a `T` the group reads back, read in the order a reader meets them on the surface.
///
/// A member counts while its box is drawn inside the group's own box: one not hung there yet, or hung somewhere else, does not. The order is where each member is drawn rather than when it was claimed, so a member an `if` or a `for` builds again in the middle of the group is still in the middle. It is worked out once each time a member joins, leaves, moves, or is hidden or shown, for every reader alike.
pub struct Members<T> {
    claimed: Rc<RefCell<Vec<Claim<T>>>>,
    next_id: Rc<Cell<u64>>,
    changed: RwSignal<u64>,
    drawn: Memo<Vec<MemberId>>,
}

impl<T> Clone for Members<T> {
    fn clone(&self) -> Self {
        Self {
            claimed: self.claimed.clone(),
            next_id: self.next_id.clone(),
            changed: self.changed,
            drawn: self.drawn,
        }
    }
}

struct Claim<T> {
    id: MemberId,
    at: Standing,
    value: T,
}

/// What a member stands on: the box of a control, followed through its focus id, or a box that takes no focus, followed through its node.
#[derive(Clone, Copy)]
enum Standing {
    Control(RwSignal<Option<FocusId>>),
    Box(RwSignal<Option<NodeId>>),
}

impl Standing {
    /// The box the member stands on, `None` while it has none, read reactively: a member built again writes its new id or node there, and an id is followed until it gains its node.
    fn drawn_at(self) -> Option<NodeId> {
        match self {
            Standing::Control(focus_id) => focus_id.get().and_then(focus::track_node_of),
            Standing::Box(node) => node.get(),
        }
    }
}

impl<T: Clone + 'static> Members<T> {
    /// A group with no members yet, whose own box is where `group` reads, `None` while it has none built, read reactively so a box built after the members is followed. Its order lives as long as the owner it is made under.
    pub fn new(group: impl Fn() -> Option<NodeId> + 'static) -> Self {
        let claimed: Rc<RefCell<Vec<Claim<T>>>> = Rc::new(RefCell::new(Vec::new()));
        let changed = signal(0u64);
        let drawn = {
            let claimed = claimed.clone();
            memo(move || {
                changed.get();
                let Some(group) = group() else {
                    return Vec::new();
                };
                let readers: Vec<_> = claimed
                    .borrow()
                    .iter()
                    .map(|claim| (claim.id, claim.at))
                    .collect();
                let mut drawn: Vec<(MemberId, NodeId)> = readers
                    .into_iter()
                    .filter_map(|(id, at)| Some((id, at.drawn_at()?)))
                    .filter(|&(_, node)| track_inside(node, group) && !track_hidden(node))
                    .collect();
                // Boxes inside one box share its root, so their paths below it alone order them.
                drawn.sort_by_cached_key(|&(_, node)| track_document_position(node).path);
                drawn.into_iter().map(|(id, _)| id).collect()
            })
        };
        Self {
            claimed,
            next_id: Rc::new(Cell::new(0)),
            changed,
            drawn,
        }
    }

    /// Makes the member being built one of the group's, holding `value`, and standing where the control whose focus id is written into `focus_id` stands, `None` until one is. A control the member builds again writes its new id there, and the member is followed to it.
    ///
    /// The member is given up when the owner it was claimed under is cleaned up, as one a rebuilt branch drops is.
    pub fn claim(&self, focus_id: RwSignal<Option<FocusId>>, value: T) -> MemberId {
        self.claim_standing(Standing::Control(focus_id), value)
    }

    /// Makes the member being built one of the group's, holding `value`, and standing on the box whose node is written into `node` (`track_node_id:` in a view), `None` until one is: a member that takes no focus, as the plain boxes of a group of them are. A box built again writes its new node there, and the member is followed to it.
    ///
    /// The member is given up when the owner it was claimed under is cleaned up, as [`claim`](Self::claim)'s is.
    pub fn claim_box(&self, node: RwSignal<Option<NodeId>>, value: T) -> MemberId {
        self.claim_standing(Standing::Box(node), value)
    }

    fn claim_standing(&self, at: Standing, value: T) -> MemberId {
        let id = MemberId(self.next_id.get());
        self.next_id.set(id.0 + 1);
        self.claimed.borrow_mut().push(Claim { id, at, value });
        self.bump();
        let members = self.clone();
        on_cleanup(move || {
            members.claimed.borrow_mut().retain(|claim| claim.id != id);
            members.bump();
        });
        id
    }

    /// The members drawn now inside the group's box, in the order a reader meets them, read reactively. A member with no box built, one whose box is outside the group's, and one whose box is hidden are left out.
    pub fn drawn(&self) -> Vec<MemberId> {
        self.drawn.get()
    }

    /// What `id` holds, `None` once it has been given up.
    pub fn get(&self, id: MemberId) -> Option<T> {
        self.claimed
            .borrow()
            .iter()
            .find(|claim| claim.id == id)
            .map(|claim| claim.value.clone())
    }

    /// The member standing where the control `focus_id` stands, read without subscribing; `None` where no member does.
    pub fn holding(&self, focus_id: FocusId) -> Option<MemberId> {
        self.claimed
            .borrow()
            .iter()
            .find(|claim| matches!(claim.at, Standing::Control(id) if id.peek() == Some(focus_id)))
            .map(|claim| claim.id)
    }

    fn bump(&self) {
        self.changed
            .update(|generation| *generation = generation.wrapping_add(1));
    }
}

#[cfg(test)]
#[path = "members.test.rs"]
mod tests;
