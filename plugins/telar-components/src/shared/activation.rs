//! [`Activation`]: what a long list, a tree or a table tells its caller of a row acted on, rather than chosen.
//!
//! The rule every one of them keeps: a row is activated by Enter while the keyboard's cursor is on it, or by a double press on it, when each of its two presses chooses it alone. Enter presses the row through its control first, as a tap and a reader do, and activates it when that press chose it alone. A row that cannot be chosen, being disabled or a branch of a tree that does not choose branches, is never activated: Enter or a press on such a branch opens or shuts it instead, which the tree's open set reports. Space and every press with Ctrl, Command or Shift held in a selection of many only choose.

use std::cell::RefCell;

use telar::Handler;

use crate::shared::rows::RowKey;

/// The caller's `on_activate`, and the rows the last two presses chose alone, which a double press activates when they are the row it lands on.
pub(crate) struct Activation<K: RowKey> {
    on_activate: Option<Handler<fn(K)>>,
    chosen_alone: RefCell<[Option<K>; 2]>,
}

impl<K: RowKey> Activation<K> {
    pub(crate) fn new(on_activate: Option<Handler<fn(K)>>) -> Self {
        Self {
            on_activate,
            chosen_alone: RefCell::default(),
        }
    }

    /// Tells the caller the row `key` was acted on.
    pub(crate) fn activate(&self, key: &K) {
        if let Some(on_activate) = &self.on_activate {
            on_activate.run(key.clone());
        }
    }

    /// Hears a press on a row, which chose the row `alone` names alone, or none.
    pub(crate) fn press(&self, alone: Option<&K>) {
        let mut chosen = self.chosen_alone.borrow_mut();
        chosen[0] = chosen[1].take();
        chosen[1] = alone.cloned();
    }

    /// Activates the row the press last heard chose alone, if it chose one: what Enter does once it has pressed the row under the cursor.
    pub(crate) fn activate_pressed(&self) {
        let pressed = self.chosen_alone.borrow()[1].clone();
        if let Some(key) = pressed {
            self.activate(&key);
        }
    }

    /// Hears that the press last heard completed a double press of the row `key`, and activates the row when both presses of the pair chose it alone.
    pub(crate) fn double_press(&self, key: &K) {
        let both = self
            .chosen_alone
            .borrow()
            .iter()
            .all(|chosen| chosen.as_ref() == Some(key));
        if both {
            self.activate(key);
        }
    }
}
