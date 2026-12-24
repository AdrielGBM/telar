//! The arena [`crate::OwnerCell`] points into: values an owner keeps and frees, with nothing subscribed to them.

use std::any::Any;
use std::rc::Rc;

use super::{CellId, RUNTIME};

pub(crate) fn insert_cell(value: Rc<dyn Any>) -> CellId {
    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let id = rt.cells.insert(value);
        super::owner::attach_cell(&mut rt, id);
        id
    })
}

/// The value `id` names, held on its own so the runtime is free while it is read, or `None` once its owner is gone.
pub(crate) fn stored_cell<V: 'static>(id: CellId) -> Option<Rc<V>> {
    RUNTIME
        .with(|rt| rt.borrow().cells.get(id).map(Rc::clone))
        .map(|value| value.downcast::<V>().expect("cell type mismatch"))
}

/// Takes `ids` out of the arena, for the caller to drop once the runtime is released, since a value may reach it as it drops.
pub(super) fn take_cells(ids: Vec<CellId>) -> Vec<Rc<dyn Any>> {
    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        ids.into_iter()
            .filter_map(|id| rt.cells.remove(id))
            .collect()
    })
}

pub(crate) fn is_tearing_down() -> bool {
    RUNTIME.with(|rt| rt.borrow().disposing > 0)
}

/// How many [`crate::OwnerCell`] values the runtime is holding. See [`crate::live_signal_count`].
pub fn live_cell_count() -> usize {
    RUNTIME.with(|rt| rt.borrow().cells.len())
}
