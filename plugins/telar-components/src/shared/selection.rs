//! [`Selection`], what a long list, a tree or a table binds the rows chosen to, and what one walked with a cursor keeps of them: one row, or any number of them and the row a Shift range runs from.

use std::collections::HashSet;
use std::marker::PhantomData;

use telar::{
    Binding, ConsumedKeys, Handler, Memo, ModifiersState, PressedBy, RwSignal, memo, signal,
};

use crate::shared::rows::RowKey;

/// The rows of a [`list`](crate::list), a [`tree_view`](crate::tree_view), a [`table`](crate::table) or a [`combobox`](crate::combobox), or the items of a [`toggle_group`](crate::toggle_group), that are chosen, by the caller's own key, and where they are kept: a signal, or a part of a value one holds ([`RwSignal::bind`]). Which variant is bound decides how many can be chosen at once.
///
/// Set from the signal itself, `selection:chosen`: an `RwSignal<Option<K>>` (or a [`Binding`] of one) chooses one, an `RwSignal<Vec<K>>` (or a [`Binding`] of one) any number, with no active row bound.
pub enum Selection<K: 'static> {
    /// One row, or none: a press, Enter or Space chooses the row in place of the one chosen before.
    One(Binding<Option<K>>),
    /// Any number of rows. A press or Enter chooses the row alone, but for a press by a finger or a pen, or a reader pressing the row, which adds the row or takes it away; Ctrl with a press (Command on a Mac) or Space adds the row or takes it away; Shift with a press, an arrow, Home, End, Page Up, Page Down or Space chooses every row from the active one; Ctrl+A (Command+A) chooses every row, or none once all are.
    Many {
        /// The rows chosen, each once, in the order they were chosen.
        rows: Binding<Vec<K>>,
        /// The row active among them, which a Shift range runs from: the one last pressed, toggled or walked to without Shift, written each time it moves, and read again before each range, so the application may move it too. `None` keeps it inside the component.
        active: Option<Binding<Option<K>>>,
    },
}

impl<K: 'static> Clone for Selection<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: 'static> Copy for Selection<K> {}

impl<K: 'static> From<Binding<Option<K>>> for Selection<K> {
    fn from(one: Binding<Option<K>>) -> Self {
        Self::One(one)
    }
}

impl<K: 'static> From<RwSignal<Option<K>>> for Selection<K> {
    fn from(one: RwSignal<Option<K>>) -> Self {
        Self::One(one.into())
    }
}

impl<K: 'static> From<Binding<Vec<K>>> for Selection<K> {
    fn from(rows: Binding<Vec<K>>) -> Self {
        Self::Many { rows, active: None }
    }
}

impl<K: 'static> From<RwSignal<Vec<K>>> for Selection<K> {
    fn from(rows: RwSignal<Vec<K>>) -> Self {
        Self::Many {
            rows: rows.into(),
            active: None,
        }
    }
}

impl<K: Clone + 'static> Selection<K> {
    /// One row, or none, kept in a signal of its own: what a component chooses with where its caller bound no selection.
    pub(crate) fn own() -> Self {
        signal(None).into()
    }

    /// The rows chosen, in the order chosen, one at most in a [`Selection::One`], read as they change.
    pub(crate) fn chosen(&self) -> Vec<K> {
        match self {
            Self::One(one) => one.get().into_iter().collect(),
            Self::Many { rows, .. } => rows.get(),
        }
    }

    /// `bound`, or [`own`](Self::own) where the caller bound none, running `on_change`, where there is one, with the rows chosen after each change written through it, in the order chosen and one at most in a [`Selection::One`]: the person's changes, since the application writes to what it bound and never through this.
    pub(crate) fn heard(bound: Option<Self>, on_change: Option<Handler<fn(Vec<K>)>>) -> Self {
        let bound = bound.unwrap_or_else(Self::own);
        let Some(on_change) = on_change else {
            return bound;
        };
        match bound {
            Self::One(one) => {
                Self::One(one.on_set(move |one| on_change.run(one.into_iter().collect())))
            }
            Self::Many { rows, active } => Self::Many {
                rows: rows.on_set(move |rows| on_change.run(rows)),
                active,
            },
        }
    }
}

impl<K: Clone + PartialEq + 'static> Selection<K> {
    /// Whether `id` is chosen, as a state that can be written: writing `true` chooses it, in place of the one chosen before in a [`Selection::One`] and after the others in a [`Selection::Many`], and writing `false` takes it away.
    pub(crate) fn holds(self, id: K) -> Binding<bool> {
        let held = id.clone();
        match self {
            Self::One(one) => one.bind(
                move |one| one.as_ref() == Some(&held),
                move |one, on| *one = on.then(|| id.clone()),
            ),
            Self::Many { rows, .. } => rows.holds(id),
        }
    }
}

/// A with the primary modifier alone held, which chooses every row of a host choosing several (`multiple`); nothing for a host choosing one.
pub(crate) fn every_key(multiple: bool) -> ConsumedKeys {
    match multiple {
        true => ConsumedKeys::character('a').chord(telar::keyboard_convention().primary_chord()),
        false => ConsumedKeys::EMPTY,
    }
}

/// What a press asks of the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gesture {
    /// The row alone.
    Only,
    /// The row in or out, the others kept.
    Toggle,
    /// Every row from the anchor to this one: in place of the rows chosen, or beside them when `keep`.
    Range { keep: bool },
}

impl Gesture {
    /// What Space asks for in a [`Selection::Many`]: the row in or out, or with `shift` every row from the anchor.
    pub(crate) fn of_space(shift: bool) -> Self {
        match shift {
            true => Self::Range { keep: false },
            false => Self::Toggle,
        }
    }
}

/// What names a row to a selection the caller bound by keys `B`: the row's key itself, or the caller's key a host of declared rows names it by inside its own, which a row named by its place has none of.
pub(crate) trait Binds<B>: RowKey {
    /// The caller's key for the row, where it has one.
    fn bound(&self) -> Option<&B>;
}

impl<K: RowKey> Binds<K> for K {
    fn bound(&self) -> Option<&K> {
        Some(self)
    }
}

/// The rows chosen, named by `K`, as the caller bound them by its own keys `B`, and the row a Shift range runs from.
pub(crate) struct RowSelection<K: Binds<B>, B: RowKey = K> {
    bound: Selection<B>,
    /// The rows chosen as a set, worked out once each time they change, so asking of every row whether it is chosen does not walk them all.
    index: Memo<HashSet<B>>,
    anchor: Binding<Option<B>>,
    named: PhantomData<K>,
}

impl<K: Binds<B>, B: RowKey> Clone for RowSelection<K, B> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Binds<B>, B: RowKey> Copy for RowSelection<K, B> {}

impl<K: Binds<B>, B: RowKey> RowSelection<K, B> {
    /// The selection `bound` names. The anchor is kept in the `active` signal bound beside many rows, where there is one.
    pub(crate) fn new(bound: Selection<B>) -> Self {
        let anchor = match &bound {
            Selection::Many {
                active: Some(active),
                ..
            } => *active,
            Selection::One(_) | Selection::Many { active: None, .. } => signal(None).into(),
        };
        let index = match bound {
            Selection::One(one) => memo(move || one.with(|one| one.iter().cloned().collect())),
            Selection::Many { rows, .. } => {
                memo(move || rows.with(|rows| rows.iter().cloned().collect()))
            }
        };
        Self {
            bound,
            index,
            anchor,
            named: PhantomData,
        }
    }

    pub(crate) fn is_multiple(&self) -> bool {
        matches!(self.bound, Selection::Many { .. })
    }

    /// What a press `by` something with `modifiers` held asks for: always the row alone in a [`Selection::One`]. Among many, a finger and a reader hold no modifier to say so, so each press of theirs puts the row in or takes it out.
    pub(crate) fn gesture(&self, by: PressedBy, modifiers: ModifiersState) -> Gesture {
        if !self.is_multiple() {
            return Gesture::Only;
        }
        match (
            modifiers.is_shift,
            modifiers.is_primary(telar::keyboard_convention()),
        ) {
            (true, keep) => Gesture::Range { keep },
            (false, true) => Gesture::Toggle,
            (false, false) => match by {
                PressedBy::Touch | PressedBy::Reader => Gesture::Toggle,
                PressedBy::Mouse | PressedBy::Key | PressedBy::App => Gesture::Only,
            },
        }
    }

    /// Whether the row `id` is chosen, subscribing the caller to the selection.
    pub(crate) fn is_selected(&self, id: &K) -> bool {
        id.bound().is_some_and(|id| self.holds(id))
    }

    fn holds(&self, id: &B) -> bool {
        self.index.with(|index| index.contains(id))
    }

    /// The first of `ids` that is chosen, read without subscribing: where a cursor arriving at the rows starts.
    pub(crate) fn first_of<'a>(&self, mut ids: impl Iterator<Item = &'a K>) -> Option<K> {
        let chosen = |id: &&K, held: &dyn Fn(&B) -> bool| Binds::<B>::bound(*id).is_some_and(held);
        match &self.bound {
            Selection::One(one) => {
                let one = one.peek()?;
                ids.find(|id| chosen(id, &|id| *id == one)).cloned()
            }
            Selection::Many { rows, .. } => {
                let rows: HashSet<B> = rows.peek_with(|rows| rows.iter().cloned().collect());
                ids.find(|id| chosen(id, &|id| rows.contains(id))).cloned()
            }
        }
    }

    /// Makes `id` the row a Shift range runs from.
    pub(crate) fn anchor_at(&self, id: &K) {
        if let Some(id) = id.bound() {
            self.anchor_bound(id);
        }
    }

    fn anchor_bound(&self, id: &B) {
        self.anchor.set_if_changed(Some(id.clone()));
    }

    /// Does what `gesture` asks of the row `id`, among the rows of `order` that can be chosen, in the order shown. A range with no anchor among them runs from `from`, the row the cursor was on.
    pub(crate) fn apply(
        &self,
        gesture: Gesture,
        id: &K,
        order: impl FnOnce() -> Vec<K>,
        from: Option<&K>,
    ) {
        let Some(id) = id.bound() else {
            return;
        };
        match gesture {
            Gesture::Only => self.only(id),
            Gesture::Toggle => self.toggle(id),
            Gesture::Range { keep } => {
                let order = bound_all(&order());
                self.range(id, &order, keep, from.and_then(Binds::bound));
            }
        }
    }

    fn only(&self, id: &B) {
        self.anchor_bound(id);
        match &self.bound {
            Selection::One(one) => {
                one.set_if_changed(Some(id.clone()));
            }
            Selection::Many { rows, .. } => self.change(rows, |rows| {
                rows.clear();
                rows.push(id.clone());
            }),
        }
    }

    fn toggle(&self, id: &B) {
        let Selection::Many { rows, .. } = &self.bound else {
            return self.only(id);
        };
        self.anchor_bound(id);
        self.change(rows, |rows| match rows.iter().position(|row| row == id) {
            Some(at) => {
                rows.remove(at);
            }
            None => rows.push(id.clone()),
        });
    }

    fn range(&self, id: &B, order: &[B], keep: bool, from: Option<&B>) {
        let Selection::Many { rows, .. } = &self.bound else {
            return self.only(id);
        };
        let at = |id: &B| order.iter().position(|row| row == id);
        let Some(end) = at(id) else {
            return;
        };
        let anchored = self.anchor.peek().as_ref().and_then(at);
        let start = anchored.or_else(|| from.and_then(at)).unwrap_or(end);
        if anchored.is_none() {
            self.anchor_bound(&order[start]);
        }
        let run = &order[start.min(end)..=start.max(end)];
        self.change(rows, |rows| {
            if !keep {
                rows.clear();
            }
            add_missing(rows, run);
        });
    }

    /// Chooses every row of `order`, or none of them once all are chosen. Nothing in a [`Selection::One`].
    pub(crate) fn all(&self, order: &[K]) {
        let Selection::Many { rows, .. } = &self.bound else {
            return;
        };
        let order = bound_all(order);
        self.change(rows, |rows| {
            if order.iter().all(|id| rows.contains(id)) {
                let order: HashSet<&B> = order.iter().collect();
                rows.retain(|row| !order.contains(row));
            } else {
                add_missing(rows, &order);
            }
        });
    }

    fn change(&self, rows: &Binding<Vec<B>>, edit: impl FnOnce(&mut Vec<B>)) {
        let mut next = rows.peek();
        edit(&mut next);
        rows.set_if_changed(next);
    }
}

/// Puts after `rows` each of `run` it does not hold yet, in `run`'s order.
fn add_missing<B: RowKey>(rows: &mut Vec<B>, run: &[B]) {
    let held: HashSet<B> = rows.iter().cloned().collect();
    rows.extend(run.iter().filter(|id| !held.contains(*id)).cloned());
}

/// The caller's keys of `ids`, in order, leaving out the rows named by their place.
fn bound_all<K: Binds<B>, B: RowKey>(ids: &[K]) -> Vec<B> {
    ids.iter().filter_map(Binds::bound).cloned().collect()
}

#[cfg(test)]
#[path = "selection.test.rs"]
mod tests;
