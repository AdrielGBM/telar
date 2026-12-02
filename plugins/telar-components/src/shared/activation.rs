//! [`Activation`]: what a long list, a tree or a table tells its caller of a row acted on, rather than chosen.
//!
//! The rule every one of them keeps: a row is activated by Enter while the keyboard's cursor is on it, or by a second press on it within [`DOUBLE_CLICK`] of the first, when each press chooses it alone. Enter chooses the row alone first, as a press does. A row that cannot be chosen, being disabled or a branch of a tree that does not choose branches, is never activated: Enter or a press on such a branch opens or shuts it instead, which the tree's open set reports. Space and every press with Ctrl, Command or Shift held in a selection of many only choose.

use std::cell::RefCell;

use telar::Handler;
use web_time::Instant;

use crate::shared::DOUBLE_CLICK;
use crate::shared::rows::RowKey;

/// The caller's `on_activate`, and the last press that could be the first of a double press.
pub(crate) struct Activation<K> {
    on_activate: Option<Handler<fn(K)>>,
    last_press: RefCell<Option<(K, Instant)>>,
}

impl<K: RowKey> Activation<K> {
    pub(crate) fn new(on_activate: Option<Handler<fn(K)>>) -> Self {
        Self {
            on_activate,
            last_press: RefCell::default(),
        }
    }

    /// Tells the caller the row `key` was acted on.
    pub(crate) fn activate(&self, key: &K) {
        if let Some(on_activate) = &self.on_activate {
            on_activate.run(key.clone());
        }
    }

    /// Hears a press on the row `key`, which `alone` says chose it alone, and activates the row when it is the second such press on it in a row within [`DOUBLE_CLICK`]. Any other press starts the count again.
    pub(crate) fn press(&self, key: &K, alone: bool) {
        let now = Instant::now();
        let first = self.last_press.borrow_mut().take();
        if !alone {
            return;
        }
        match first {
            Some((pressed, then))
                if pressed == *key && now.duration_since(then) <= DOUBLE_CLICK =>
            {
                self.activate(key)
            }
            _ => *self.last_press.borrow_mut() = Some((key.clone(), now)),
        }
    }

    /// Forgets the last press, as a press on something other than a row does.
    pub(crate) fn forget(&self) {
        self.last_press.borrow_mut().take();
    }
}
