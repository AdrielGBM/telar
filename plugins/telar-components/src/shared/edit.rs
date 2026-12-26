//! What a control writes its value through, so that a gesture on it is one change.

use telar::{Handler, OwnerCell, Transaction};

/// Puts `next` in what `transaction` edits: previewed into it while it is open, by a drag or a popover, and otherwise as a change of its own, committed at once. Written straight through while another transaction holds the signal.
pub(crate) fn write_through<T: Clone + PartialEq + 'static>(transaction: Transaction<T>, next: T) {
    if transaction.target().peek() == next {
        return;
    }
    edit_through(transaction, |value| *value = next);
}

/// [`write_through`] for a change made in place, such as one field of what the transaction holds.
pub(crate) fn edit_through<T: Clone + PartialEq + 'static>(
    transaction: Transaction<T>,
    edit: impl FnOnce(&mut T),
) {
    if transaction.is_open() {
        let _ = transaction.preview(edit);
        return;
    }
    if transaction.begin().is_ok() {
        let _ = transaction.preview(edit);
        let _ = transaction.commit();
        return;
    }
    let target = transaction.target();
    let mut value = target.peek();
    edit(&mut value);
    target.set(value);
}

/// The edits a person makes on a control: each goes through its transaction and is told to its `on_change`, as is the value a gesture given up puts back.
pub(crate) struct Edits<T: 'static> {
    transaction: Transaction<T>,
    on_change: Option<Handler<fn(T)>>,
    told: OwnerCell<Told<T>>,
}

struct Told<T> {
    times: u64,
    last: Option<T>,
}

impl<T: 'static> Clone for Edits<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Edits<T> {}

impl<T: Clone + PartialEq + 'static> Edits<T> {
    pub(crate) fn new(transaction: Transaction<T>, on_change: Option<Handler<fn(T)>>) -> Self {
        let edits = Self {
            transaction,
            on_change,
            told: OwnerCell::new(Told {
                times: 0,
                last: None,
            }),
        };
        transaction.restore_with(move || {
            let times = edits.told.with(|told| told.times);
            move |before: &T| {
                let undone = edits
                    .told
                    .with(|told| told.times != times && told.last.as_ref() != Some(before));
                if undone {
                    edits.tell();
                }
            }
        });
        edits
    }

    pub(crate) fn transaction(self) -> Transaction<T> {
        self.transaction
    }

    /// Writes `next`, answering whether it changed the value.
    pub(crate) fn set(self, next: T) -> bool {
        let before = self.transaction.target().peek();
        write_through(self.transaction, next);
        let changed = self.transaction.target().peek() != before;
        if changed {
            self.tell();
        }
        changed
    }

    /// Tells `on_change` the value now, for a change made through a part of the transaction.
    pub(crate) fn tell(self) {
        let now = self.transaction.target().peek();
        self.told.update(|told| {
            told.times += 1;
            told.last = Some(now.clone());
        });
        if let Some(on_change) = self.on_change {
            on_change.run(now);
        }
    }
}
