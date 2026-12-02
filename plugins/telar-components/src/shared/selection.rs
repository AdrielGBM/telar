//! [`Selection`], what a long list, a tree or a table binds the rows chosen to, and what one walked with a cursor keeps of them: one row, or any number of them and the row a Shift range runs from.

use std::collections::HashSet;
use std::marker::PhantomData;

use telar::{ModifiersState, RwSignal, signal};

use crate::shared::rows::RowKey;

/// The rows of a [`list`](crate::list), a [`tree_view`](crate::tree_view) or a [`data_table`](crate::data_table) that are chosen, by the caller's own key, and the signals they are kept in. Which variant is bound decides how many rows can be chosen at once.
pub enum Selection<K: 'static> {
    /// One row, or none: a press, Enter or Space chooses the row in place of the one chosen before.
    One(RwSignal<Option<K>>),
    /// Any number of rows. A press or Enter chooses the row alone; Ctrl with a press (Command on a Mac) or Space adds the row or takes it away; Shift with a press, an arrow, Home, End, Page Up, Page Down or Space chooses every row from the active one; Ctrl+A (Command+A) chooses every row, or none once all are.
    Many {
        /// The rows chosen.
        rows: RwSignal<HashSet<K>>,
        /// The row active among them, which a Shift range runs from: the one last pressed, toggled or walked to without Shift, written each time it moves, and read again before each range, so the application may move it too. `None` keeps it inside the component.
        active: Option<RwSignal<Option<K>>>,
    },
}

impl<K: 'static> Clone for Selection<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: 'static> Copy for Selection<K> {}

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
    anchor: RwSignal<Option<B>>,
    named: PhantomData<K>,
}

impl<K: Binds<B>, B: RowKey> RowSelection<K, B> {
    /// The selection `bound` names, or one row kept in a signal of its own where the caller bound none. The anchor is kept in the `active` signal bound beside many rows, where there is one.
    pub(crate) fn new(bound: Option<Selection<B>>) -> Self {
        let bound = bound.unwrap_or_else(|| Selection::One(signal(None)));
        let anchor = match bound {
            Selection::Many {
                active: Some(active),
                ..
            } => active,
            Selection::One(_) | Selection::Many { active: None, .. } => signal(None),
        };
        Self {
            bound,
            anchor,
            named: PhantomData,
        }
    }

    pub(crate) fn is_multiple(&self) -> bool {
        matches!(self.bound, Selection::Many { .. })
    }

    /// What a press with `modifiers` held asks for: always the row alone in a [`Selection::One`].
    pub(crate) fn gesture(&self, modifiers: ModifiersState) -> Gesture {
        if !self.is_multiple() {
            return Gesture::Only;
        }
        match (
            modifiers.is_shift,
            modifiers.is_primary(telar::keyboard_convention()),
        ) {
            (true, keep) => Gesture::Range { keep },
            (false, true) => Gesture::Toggle,
            (false, false) => Gesture::Only,
        }
    }

    /// Whether the row `id` is chosen, subscribing the caller to the selection.
    pub(crate) fn is_selected(&self, id: &K) -> bool {
        id.bound().is_some_and(|id| self.holds(id))
    }

    fn holds(&self, id: &B) -> bool {
        match self.bound {
            Selection::One(one) => one.with(|one| one.as_ref() == Some(id)),
            Selection::Many { rows, .. } => rows.with(|rows| rows.contains(id)),
        }
    }

    /// The first of `ids` that is chosen, read without subscribing: where a cursor arriving at the rows starts.
    pub(crate) fn first_of<'a>(&self, mut ids: impl Iterator<Item = &'a K>) -> Option<K> {
        let chosen = |id: &&K, held: &dyn Fn(&B) -> bool| Binds::<B>::bound(*id).is_some_and(held);
        match self.bound {
            Selection::One(one) => {
                let one = one.peek()?;
                ids.find(|id| chosen(id, &|id| *id == one)).cloned()
            }
            Selection::Many { rows, .. } => {
                rows.peek_with(|rows| ids.find(|id| chosen(id, &|id| rows.contains(id))).cloned())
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
        match self.bound {
            Selection::One(one) => {
                one.set_if_changed(Some(id.clone()));
            }
            Selection::Many { rows, .. } => self.change(rows, |rows| {
                rows.clear();
                rows.insert(id.clone());
            }),
        }
    }

    fn toggle(&self, id: &B) {
        let Selection::Many { rows, .. } = self.bound else {
            return self.only(id);
        };
        self.anchor_bound(id);
        self.change(rows, |rows| {
            if !rows.remove(id) {
                rows.insert(id.clone());
            }
        });
    }

    fn range(&self, id: &B, order: &[B], keep: bool, from: Option<&B>) {
        let Selection::Many { rows, .. } = self.bound else {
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
            rows.extend(run.iter().cloned());
        });
    }

    /// Chooses every row of `order`, or none of them once all are chosen. Nothing in a [`Selection::One`].
    pub(crate) fn all(&self, order: &[K]) {
        let Selection::Many { rows, .. } = self.bound else {
            return;
        };
        let order = bound_all(order);
        self.change(rows, |rows| {
            if order.iter().all(|id| rows.contains(id)) {
                for id in &order {
                    rows.remove(id);
                }
            } else {
                rows.extend(order.iter().cloned());
            }
        });
    }

    fn change(&self, rows: RwSignal<HashSet<B>>, edit: impl FnOnce(&mut HashSet<B>)) {
        let mut next = rows.peek();
        edit(&mut next);
        rows.set_if_changed(next);
    }
}

/// The caller's keys of `ids`, in order, leaving out the rows named by their place.
fn bound_all<K: Binds<B>, B: RowKey>(ids: &[K]) -> Vec<B> {
    ids.iter().filter_map(Binds::bound).cloned().collect()
}

#[cfg(test)]
#[path = "selection.test.rs"]
mod tests;
