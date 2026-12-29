//! [`RovingGroup`]: items that are one Tab stop between them and are walked with the arrows, each holding focus itself as the arrows reach it; or, [made](RovingGroup::each_a_stop) for items that each stay a stop, walked with the arrows as well as with Tab; or laid out as a [grid](RovingGroup::grid) whose steps the caller works out from what each item holds.
//!
//! A set of tabs or of radios is one control made of several. Tab enters it once, on the item chosen, and leaves it on the next press; the arrows move focus from item to item and choose the one they reach. Unlike a toolbar, which keeps focus while a cursor walks items that never hold it, every item here is a control of its own that takes focus, so a reader follows the arrows the way it follows Tab. Only the item that is the group's stop right now is in the tab order, and the stop moves with focus: whichever item holds focus is it.

use std::cell::OnceCell;
use std::rc::Rc;

use i18n_core::Direction;
use layout_core::NodeId;
use platform_core::{ConsumedKeys, Key, ModifiersState, NamedKey};
use reactive_core::{Memo, OwnerCell, RwSignal, current_owner, memo, with_owner};

use crate::context::peek_direction;
use crate::focus::{self, FocusId, GroupStop};
use crate::inherit::use_direction_at;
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

/// A step the keys take across a [grid](RovingGroup::grid), from the item holding focus: Left and Right are read along the writing direction, and Page Up and Page Down step a page, or with Shift held a page further, as a calendar steps a month and a year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridStep {
    /// The next item along its row: Right, or Left in a right-to-left surface.
    Forward,
    /// The item before it along its row.
    Backward,
    /// The item below it: Down.
    Down,
    /// The item above it: Up.
    Up,
    /// The first item of its row: Home.
    RowStart,
    /// The last item of its row: End.
    RowEnd,
    /// The item a page on: Page Down.
    PageForward,
    /// The item a page back: Page Up.
    PageBackward,
    /// The item a longer page on: Shift with Page Down.
    FarForward,
    /// The item a longer page back: Shift with Page Up.
    FarBackward,
}

impl GridStep {
    /// The step `key` takes with `modifiers` held in a surface written in `direction`, `None` for a key a grid does not walk with.
    fn of(key: &Key, modifiers: ModifiersState, direction: Direction) -> Option<Self> {
        let Key::Named(named) = key else {
            return None;
        };
        if !modifiers.is_plain() {
            return None;
        }
        let (forward, backward) = match direction.is_rtl() {
            true => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
            false => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
        };
        let far = modifiers.is_shift;
        Some(match named {
            key if *key == forward => Self::Forward,
            key if *key == backward => Self::Backward,
            NamedKey::ArrowDown => Self::Down,
            NamedKey::ArrowUp => Self::Up,
            NamedKey::Home => Self::RowStart,
            NamedKey::End => Self::RowEnd,
            NamedKey::PageDown if far => Self::FarForward,
            NamedKey::PageDown => Self::PageForward,
            NamedKey::PageUp if far => Self::FarBackward,
            NamedKey::PageUp => Self::PageBackward,
            _ => return None,
        })
    }
}

/// How the keys move focus across the group's items.
enum Walk<T: 'static> {
    /// Along the items in the order they are drawn, by the arrows of an axis.
    Along(RovingAxis),
    /// Across a grid, to the item holding what `step` answers for the item holding focus; one not drawn yet, as a day in a month a step brings into view, is reached once it is built.
    Grid {
        step: OwnerCell<Step<T>>,
        same: fn(&T, &T) -> bool,
        awaited: OwnerCell<Option<T>>,
    },
}

impl<T: 'static> Clone for Walk<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Walk<T> {}

/// What the item a step reaches from the one holding a value holds, `None` where there is none.
type Step<T> = Rc<dyn Fn(&T, GridStep) -> Option<T>>;

/// Items that are one stop in the tab order between them: Tab lands on the item chosen, or the first while none is, and the next Tab leaves the group; the arrows, Home and End, pressed alone or with Shift, move focus along the items in the order they are drawn, wrapping at either end, and choose the item they reach. Both pass over an item out of reach, disabled or hidden.
///
/// Each item joins as a member where it is built ([`claim`](Self::claim)), saying whether it is the one chosen and how to choose it, and its control is the item through [`StyledContainer::roving`](crate::StyledContainer::roving). A press or a reader moving to an item gives it focus directly, and the item holding focus is the group's stop, so Tab leaves from wherever focus is.
///
/// A `Copy` handle, which lives as long as the owner the group is made under.
pub struct RovingGroup<T: 'static = ()> {
    walk: Walk<T>,
    items: Members<Item<T>>,
    /// The item that is the group's stop, `None` where each item is one.
    stop: OwnerCell<Option<GroupStop>>,
}

impl<T> Clone for RovingGroup<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for RovingGroup<T> {}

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
    /// Makes the control `id`, the item `member`, one Tab reaches only while it is the group's stop, giving it focus when it is the item the keys were stepping to as it was built.
    fn rove(&self, id: FocusId, member: MemberId);
    /// Moves focus from the item `at` to the one `key`, pressed with `modifiers` held, asks for and chooses it, reporting whether it is a press the group walks with: one of its keys pressed plain.
    fn key(&self, at: MemberId, key: &Key, modifiers: ModifiersState) -> bool;
}

impl<T: Clone + 'static> RovingGroup<T> {
    /// A group walked by the arrows of `axis`, whose items are those drawn inside the box `group` reads, `None` while it has none built.
    pub fn new(axis: RovingAxis, group: impl Fn() -> Option<NodeId> + 'static) -> Self {
        Self::build(Walk::Along(axis), false, group)
    }

    /// A group walked by the arrows of `axis` whose items each stay a stop in the tab order, the arrows only moving focus among them: the headers of an accordion, each a control a reader tabs to, choosing nothing as focus reaches it.
    pub fn each_a_stop(axis: RovingAxis, group: impl Fn() -> Option<NodeId> + 'static) -> Self {
        Self::build(Walk::Along(axis), true, group)
    }

    fn build(
        walk: Walk<T>,
        each_a_stop: bool,
        group: impl Fn() -> Option<NodeId> + 'static,
    ) -> Self {
        let items: Members<Item<T>> = Members::new(group);
        // The focus registry outlives any one group, so both ask first whether the group is still there.
        let stop = (!each_a_stop).then(|| GroupStop {
            now: Rc::new(move || items.is_alive().then(|| items.stop())?),
            followed: {
                let owner = current_owner();
                // Made as it is first followed, which only a host told of each control does.
                let stop: OnceCell<Memo<Option<FocusId>>> = OnceCell::new();
                Rc::new(move || {
                    if !items.is_alive() {
                        return None;
                    }
                    let stop =
                        stop.get_or_init(|| with_owner(owner, || memo(move || items.stop())));
                    stop.try_get()?
                })
            },
        });
        Self {
            walk,
            items,
            stop: OwnerCell::new(stop),
        }
    }

    /// Makes the item being built one of the group's, holding `value`, its control the one whose focus id is written into `focus_id`: `chosen` reads whether it is the item chosen now, where Tab lands, and `choose` is what reaching it with the keys does besides giving it focus, such as selecting a tab or checking a radio. The item leaves when the owner it was claimed under is cleaned up.
    pub fn claim(
        &self,
        focus_id: RwSignal<Option<FocusId>>,
        chosen: impl Fn() -> bool + 'static,
        choose: impl Fn() + 'static,
        value: T,
    ) -> MemberId {
        self.items.claim(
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
        self.items.drawn()
    }

    /// What the item `member` holds, `None` once it has been given up.
    pub fn get(&self, member: MemberId) -> Option<T> {
        self.items.get(member).map(|item| item.value)
    }
}

impl<T: Clone + PartialEq + 'static> RovingGroup<T> {
    /// A group laid out as a grid, whose items are those drawn inside the box `group` reads: the arrows, Home, End, Page Up and Page Down each take a [`GridStep`] from the item holding focus, and `step` answers what the item it reaches holds, or `None` where there is none, as past the last day a calendar offers. The item holding that is chosen and given focus; one not drawn yet, because the step itself brings it into view as a calendar turns to the next month, is chosen and given focus as soon as it is built.
    pub fn grid(
        step: impl Fn(&T, GridStep) -> Option<T> + 'static,
        group: impl Fn() -> Option<NodeId> + 'static,
    ) -> Self {
        let walk = Walk::Grid {
            step: OwnerCell::new(Rc::new(step)),
            same: T::eq,
            awaited: OwnerCell::new(None),
        };
        Self::build(walk, false, group)
    }

    /// Chooses the item of a [grid](Self::grid) holding `value` and gives it focus, at once where it is drawn, else as soon as it is built, as a calendar hands focus to a day of the month just picked from a list of months. A group walked along an axis holds no item it is waiting for, and gives focus only to one drawn.
    pub fn reach(&self, value: T) {
        match self.walk {
            Walk::Grid { same, awaited, .. } => self.reach_holding(value, same, awaited),
            Walk::Along(_) => {
                if let Some(item) = self.holding(&value, T::eq) {
                    self.reach_item(item);
                }
            }
        }
    }
}

impl<T: Clone + 'static> RovingGroup<T> {
    /// The item drawn and in reach holding what `same` takes for `value`.
    fn holding(&self, value: &T, same: fn(&T, &T) -> bool) -> Option<MemberId> {
        self.items.reachable().into_iter().find(|&item| {
            self.items
                .get(item)
                .is_some_and(|item| same(&item.value, value))
        })
    }

    /// Reaches the item holding `value` where one is drawn, or waits in `awaited` for one to be built.
    fn reach_holding(&self, value: T, same: fn(&T, &T) -> bool, awaited: OwnerCell<Option<T>>) {
        match self.holding(&value, same) {
            Some(item) => self.reach_item(item),
            None => awaited.update(|awaited| *awaited = Some(value)),
        }
    }
}

impl<T: Clone + 'static> Roving for RovingGroup<T> {
    fn rove(&self, id: FocusId, member: MemberId) {
        let Some(stop) = self.stop.get() else {
            return;
        };
        focus::stop_among(id, stop);
        if let Some(item) = self.awaited(member) {
            (item.choose)();
            focus::request(id);
        }
    }

    fn keys(&self) -> ConsumedKeys {
        match self.walk {
            Walk::Along(axis) => axis.keys(),
            Walk::Grid { .. } => ConsumedKeys::ARROWS
                .with(ConsumedKeys::EDGES)
                .with(ConsumedKeys::PAGING),
        }
    }

    fn key(&self, at: MemberId, key: &Key, modifiers: ModifiersState) -> bool {
        match self.walk {
            Walk::Along(axis) => self.key_along(axis, at, key, modifiers),
            Walk::Grid {
                step,
                same,
                awaited,
            } => {
                let Some(grid_step) = GridStep::of(key, modifiers, self.direction(at)) else {
                    return false;
                };
                let Some(from) = self.items.get(at) else {
                    return false;
                };
                let Some(to) = step.get()(&from.value, grid_step) else {
                    return true;
                };
                self.reach_holding(to, same, awaited);
                true
            }
        }
    }
}

impl<T: Clone + 'static> RovingGroup<T> {
    /// Chooses `item` and gives it focus.
    fn reach_item(&self, item: MemberId) {
        let Some(item) = self.items.get(item) else {
            return;
        };
        (item.choose)();
        // Read after choosing, which may have built the item again under a new id.
        if let Some(id) = item.focus_id.get() {
            focus::request(id);
        }
    }

    /// The item `member`, when it holds what a grid's keys stepped to before it was built, which is no longer waited for once found.
    fn awaited(&self, member: MemberId) -> Option<Item<T>> {
        let Walk::Grid { same, awaited, .. } = self.walk else {
            return None;
        };
        let item = self.items.get(member)?;
        let to = awaited.get()?;
        same(&item.value, &to).then(|| {
            awaited.update(|awaited| *awaited = None);
            item
        })
    }

    fn direction(&self, at: MemberId) -> Direction {
        self.items
            .control(at)
            .and_then(focus::node_of)
            .map_or_else(peek_direction, use_direction_at)
    }

    fn key_along(
        &self,
        axis: RovingAxis,
        at: MemberId,
        key: &Key,
        modifiers: ModifiersState,
    ) -> bool {
        let Some(movement) = self.movement(axis, at, key, modifiers) else {
            return false;
        };
        let reachable = self.items.reachable();
        if reachable.is_empty() {
            return false;
        }
        let from = reachable.iter().position(|&item| item == at).unwrap_or(0);
        self.reach_item(reachable[key_nav_apply(from, reachable.len(), movement)]);
        true
    }

    fn movement(
        &self,
        axis: RovingAxis,
        at: MemberId,
        key: &Key,
        modifiers: ModifiersState,
    ) -> Option<KeyNavMove> {
        let along = |nav: KeyNav| {
            nav.interpret(key, modifiers).filter(|movement| {
                matches!(
                    movement,
                    KeyNavMove::Next | KeyNavMove::Previous | KeyNavMove::First | KeyNavMove::Last
                )
            })
        };
        let across = || along(KeyNav::default().horizontal().reading(self.direction(at)));
        let down = || along(KeyNav::default());
        match axis {
            RovingAxis::Horizontal => across(),
            RovingAxis::Vertical => down(),
            RovingAxis::Both => across().or_else(down),
        }
    }
}

impl<T: Clone + 'static> Members<Item<T>> {
    /// The control of `item`, while it is built.
    fn control(&self, item: MemberId) -> Option<FocusId> {
        self.get(item)?.focus_id.get()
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
            .find(|&item| self.get(item).is_some_and(|item| (item.chosen)()))
            .or_else(|| reachable.first().copied())
            .and_then(|item| self.control(item))
    }

    /// The items the keys can reach now, in the order they are drawn, so an item built after the others and drawn between them is walked where it is drawn.
    fn reachable(&self) -> Vec<MemberId> {
        self.drawn()
            .into_iter()
            .filter(|&item| self.control(item).is_some_and(focus::in_reach))
            .collect()
    }
}

#[cfg(test)]
#[path = "roving.test.rs"]
mod tests;
