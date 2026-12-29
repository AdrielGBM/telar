//! [`Members`]: the members of a group, in the order they are drawn, each given up when the owner that claimed it is cleaned up.

use layout_core::NodeId;
use reactive_core::{Memo, OwnerCell, RwSignal, memo, on_cleanup, signal};

use crate::focus::{self, FocusId};
use crate::input_region::{use_document_position, use_hidden, use_inside};

/// One member of a [`Members`], for as long as it is claimed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemberId(u64);

/// The members of a group, each claimed where it is built and holding a `T` the group reads back, read in the order a reader meets them on the surface.
///
/// A member counts while its box is drawn inside the group's own box: one not hung there yet, or hung somewhere else, does not. The order is where each member is drawn rather than when it was claimed, so a member an `if` or a `for` builds again in the middle of the group is still in the middle. It is worked out once each time a member joins, leaves, moves, or is hidden or shown, for every reader alike.
///
/// A `Copy` handle, which lives as long as the owner the group is made under.
pub struct Members<T: 'static> {
    claims: OwnerCell<Claims<T>>,
    changed: RwSignal<u64>,
    drawn: Memo<Vec<MemberId>>,
}

impl<T> Clone for Members<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Members<T> {}

struct Claims<T> {
    held: Vec<Claim<T>>,
    next_id: u64,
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
            Standing::Control(focus_id) => focus_id.get().and_then(focus::use_node_of),
            Standing::Box(node) => node.get(),
        }
    }
}

impl<T: Clone + 'static> Members<T> {
    /// A group with no members yet, whose own box is where `group` reads, `None` while it has none built, read reactively so a box built after the members is followed.
    pub fn new(group: impl Fn() -> Option<NodeId> + 'static) -> Self {
        let claims = OwnerCell::new(Claims {
            held: Vec::new(),
            next_id: 0,
        });
        let changed = signal(0u64);
        let drawn = memo(move || {
            changed.get();
            let Some(group) = group() else {
                return Vec::new();
            };
            let readers: Vec<_> = claims.with(|claims| {
                let held = claims.held.iter();
                held.map(|claim| (claim.id, claim.at)).collect()
            });
            let mut drawn: Vec<(MemberId, NodeId)> = readers
                .into_iter()
                .filter_map(|(id, at)| Some((id, at.drawn_at()?)))
                .filter(|&(_, node)| use_inside(node, group) && !use_hidden(node))
                .collect();
            // Boxes inside one box share its root, so their paths below it alone order them.
            drawn.sort_by_cached_key(|&(_, node)| use_document_position(node).path);
            drawn.into_iter().map(|(id, _)| id).collect()
        });
        Self {
            claims,
            changed,
            drawn,
        }
    }

    /// Whether the owner the group was made under is still there, which what is kept past it asks before reading the group.
    pub(crate) fn is_alive(&self) -> bool {
        self.changed.is_alive()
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
        let mut id = MemberId(0);
        self.claims.update(|claims| {
            id = MemberId(claims.next_id);
            claims.next_id += 1;
            claims.held.push(Claim { id, at, value });
        });
        self.bump();
        let members = *self;
        on_cleanup(move || {
            members
                .claims
                .update(|claims| claims.held.retain(|claim| claim.id != id));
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
        self.claims.with(|claims| {
            let claim = claims.held.iter().find(|claim| claim.id == id)?;
            Some(claim.value.clone())
        })
    }

    /// The member standing where the control `focus_id` stands, read without subscribing; `None` where no member does.
    pub fn holding(&self, focus_id: FocusId) -> Option<MemberId> {
        let stands = |claim: &&Claim<T>| matches!(claim.at, Standing::Control(id) if id.peek() == Some(focus_id));
        self.claims
            .with(|claims| claims.held.iter().find(stands).map(|claim| claim.id))
    }

    fn bump(&self) {
        self.changed
            .update(|generation| *generation = generation.wrapping_add(1));
    }
}

#[cfg(test)]
#[path = "members.test.rs"]
mod tests;
