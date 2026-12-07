//! [`RovingGroup`]: items that are one Tab stop between them and are walked with the arrows, each holding focus itself as the arrows reach it; or, [made](RovingGroup::each_a_stop) for items that each stay a stop, walked with the arrows as well as with Tab.
//!
//! A set of tabs or of radios is one control made of several. Tab enters it once, on the item chosen, and leaves it on the next press; the arrows move focus from item to item and choose the one they reach. Unlike a toolbar, which keeps focus while a cursor walks items that never hold it, every item here is a control of its own that takes focus, so a reader follows the arrows the way it follows Tab. Only the item that is the group's stop right now is in the tab order, and the stop moves with focus: whichever item holds focus is it.

use std::rc::{Rc, Weak};

use layout_core::NodeId;
use platform_core::{ConsumedKeys, Key, ModifiersState};
use reactive_core::RwSignal;

use crate::context::current_direction;
use crate::focus::{self, FocusId};
use crate::inherit::direction_at;
use crate::keynav::{KeyNav, KeyNavMove, key_nav_apply};
use crate::members::{MemberId, Members};

/// Which arrows walk a [`RovingGroup`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RovingAxis {
    /// Left and Right, read along the writing direction the items sit in: a row of tabs.
    Horizontal,
    /// Up and Down: a column of options.
    Vertical,
    /// Both pairs, Right and Down toward the last item and Left and Up toward the first, with Left and Right read along the writing direction: radios, however they wrap.
    Both,
}

impl RovingAxis {
    fn keys(self) -> ConsumedKeys {
        let arrows = match self {
            Self::Horizontal => ConsumedKeys::HORIZONTAL_ARROWS,
            Self::Vertical => ConsumedKeys::VERTICAL_ARROWS,
            Self::Both => ConsumedKeys::ARROWS,
        };
        arrows.with(ConsumedKeys::EDGES)
    }
}

/// Items that are one stop in the tab order between them: Tab lands on the item chosen, or the first while none is, and the next Tab leaves the group; the arrows, Home and End, pressed alone or with Shift, move focus along the items in the order they are drawn, wrapping at either end, and choose the item they reach. Both pass over an item out of reach, disabled or hidden.
///
/// Each item joins as a member where it is built ([`claim`](Self::claim)), saying whether it is the one chosen and how to choose it, and its control is the item through [`StyledContainer::roving`](crate::StyledContainer::roving). A press or a reader moving to an item gives it focus directly, and the item holding focus is the group's stop, so Tab leaves from wherever focus is.
pub struct RovingGroup<T: 'static = ()>(Rc<Group<T>>);

impl<T> Clone for RovingGroup<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

struct Group<T: 'static> {
    axis: RovingAxis,
    each_a_stop: bool,
    items: Members<Item<T>>,
}

struct Item<T> {
    focus_id: RwSignal<Option<FocusId>>,
    chosen: Rc<dyn Fn() -> bool>,
    choose: Rc<dyn Fn()>,
    value: T,
}

impl<T: Clone> Clone for Item<T> {
    fn clone(&self) -> Self {
        Self {
            focus_id: self.focus_id,
            chosen: Rc::clone(&self.chosen),
            choose: Rc::clone(&self.choose),
            value: self.value.clone(),
        }
    }
}

/// What a control that is an item of a [`RovingGroup`] asks of it, whatever the group holds for each item.
pub(crate) trait Roving {
    /// The keys an item keeps for the group: the arrows of its axis, Home and End.
    fn keys(&self) -> ConsumedKeys;
    /// Makes the control `id` one Tab reaches only while it is the group's stop.
    fn rove(&self, id: FocusId);
    /// Moves focus from the item `at` to the one `key`, pressed with `modifiers` held, asks for and chooses it, reporting whether it is a press the group walks with: one of its keys pressed plain.
    fn key(&self, at: MemberId, key: &Key, modifiers: ModifiersState) -> bool;
}

impl<T: Clone + 'static> RovingGroup<T> {
    /// A group walked by the arrows of `axis`, whose items are those drawn inside the box `group` reads, `None` while it has none built.
    pub fn new(axis: RovingAxis, group: impl Fn() -> Option<NodeId> + 'static) -> Self {
        Self::build(axis, false, group)
    }

    /// A group walked by the arrows of `axis` whose items each stay a stop in the tab order, the arrows only moving focus among them: the headers of an accordion, each a control a reader tabs to, choosing nothing as focus reaches it.
    pub fn each_a_stop(axis: RovingAxis, group: impl Fn() -> Option<NodeId> + 'static) -> Self {
        Self::build(axis, true, group)
    }

    fn build(
        axis: RovingAxis,
        each_a_stop: bool,
        group: impl Fn() -> Option<NodeId> + 'static,
    ) -> Self {
        Self(Rc::new(Group {
            axis,
            each_a_stop,
            items: Members::new(group),
        }))
    }

    /// Makes the item being built one of the group's, holding `value`, its control the one whose focus id is written into `focus_id`: `chosen` reads whether it is the item chosen now, where Tab lands, and `choose` is what reaching it with the keys does besides giving it focus, such as selecting a tab or checking a radio. The item leaves when the owner it was claimed under is cleaned up.
    pub fn claim(
        &self,
        focus_id: RwSignal<Option<FocusId>>,
        chosen: impl Fn() -> bool + 'static,
        choose: impl Fn() + 'static,
        value: T,
    ) -> MemberId {
        self.0.items.claim(
            focus_id,
            Item {
                focus_id,
                chosen: Rc::new(chosen),
                choose: Rc::new(choose),
                value,
            },
        )
    }

    /// The items drawn now inside the group's box, in the order a reader meets them, read reactively.
    pub fn drawn(&self) -> Vec<MemberId> {
        self.0.items.drawn()
    }

    /// What the item `member` holds, `None` once it has been given up.
    pub fn get(&self, member: MemberId) -> Option<T> {
        self.0.items.get(member).map(|item| item.value)
    }
}

impl<T: Clone + 'static> Roving for RovingGroup<T> {
    fn rove(&self, id: FocusId) {
        if self.0.each_a_stop {
            return;
        }
        // Weak: the group's closures own what the items are built from, and the focus registry outlives any one group.
        let group = Rc::downgrade(&self.0);
        focus::rove(id, move || {
            Weak::upgrade(&group).is_some_and(|group| group.stop() == Some(id))
        });
    }

    fn keys(&self) -> ConsumedKeys {
        self.0.axis.keys()
    }

    fn key(&self, at: MemberId, key: &Key, modifiers: ModifiersState) -> bool {
        let Some(movement) = self.0.movement(at, key, modifiers) else {
            return false;
        };
        let reachable = self.0.reachable();
        if reachable.is_empty() {
            return false;
        }
        let from = reachable.iter().position(|&item| item == at).unwrap_or(0);
        let target = reachable[key_nav_apply(from, reachable.len(), movement)];
        let Some(item) = self.0.items.get(target) else {
            return false;
        };
        (item.choose)();
        // Read after choosing, which may have built the item again under a new id.
        if let Some(id) = item.focus_id.get() {
            focus::request(id);
        }
        true
    }
}

impl<T: Clone + 'static> Group<T> {
    /// The control of `item`, while it is built.
    fn control(&self, item: MemberId) -> Option<FocusId> {
        self.items.get(item)?.focus_id.get()
    }

    /// The item Tab stops at: the one holding focus, else the one chosen while it is in reach, else the first in reach.
    fn stop(&self) -> Option<FocusId> {
        let reachable = self.reachable();
        let controls: Vec<FocusId> = reachable
            .iter()
            .filter_map(|&item| self.control(item))
            .collect();
        if let Some(held) = focus::current()
            && controls.contains(&held)
        {
            return Some(held);
        }
        reachable
            .iter()
            .copied()
            .find(|&item| self.items.get(item).is_some_and(|item| (item.chosen)()))
            .or_else(|| reachable.first().copied())
            .and_then(|item| self.control(item))
    }

    /// The items the keys can reach now, in the order they are drawn, so an item built after the others and drawn between them is walked where it is drawn.
    fn reachable(&self) -> Vec<MemberId> {
        self.items
            .drawn()
            .into_iter()
            .filter(|&item| self.control(item).is_some_and(focus::in_reach))
            .collect()
    }

    fn movement(&self, at: MemberId, key: &Key, modifiers: ModifiersState) -> Option<KeyNavMove> {
        let along = |nav: KeyNav| {
            nav.interpret(key, modifiers).filter(|movement| {
                matches!(
                    movement,
                    KeyNavMove::Next | KeyNavMove::Previous | KeyNavMove::First | KeyNavMove::Last
                )
            })
        };
        let direction = || {
            self.control(at)
                .and_then(focus::node_of)
                .map_or_else(current_direction, direction_at)
        };
        let across = || along(KeyNav::default().horizontal().reading(direction()));
        let down = || along(KeyNav::default());
        match self.axis {
            RovingAxis::Horizontal => across(),
            RovingAxis::Vertical => down(),
            RovingAxis::Both => across().or_else(down),
        }
    }
}

#[cfg(test)]
#[path = "roving.test.rs"]
mod tests;
