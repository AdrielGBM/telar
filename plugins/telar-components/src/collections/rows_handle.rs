//! [`RowsHandle`]: what an application goes to a row of a list, a table or a tree with, by the key it names that row by.

use telar::{RowAlign, RwSignal, signal};

/// What an application brings a row of a [`list`](crate::list), a [`table`](crate::table) or a [`tree_view`](crate::tree_view) into view with, by the row's own key: made by the application (`let files = RowsHandle::new();`), handed to one of them as its `handle:`, and asked from any handler.
///
/// The row need not be built, nor the component be on screen yet: a row asked for before then is where its view opens. The focus stays with whoever has it and nothing is chosen: a selection written by the application does not move the view, and a view moved here does not touch the selection.
///
/// One handle goes to the rows of one component, whose application makes it where it keeps the rows. Every copy is the same handle.
pub struct RowsHandle<K: 'static>(RwSignal<Option<Wanted<K>>>);

/// A row asked for and where in the view it goes.
#[derive(Clone)]
pub(crate) struct Wanted<K> {
    pub(crate) row: K,
    pub(crate) align: RowAlign,
    pub(crate) margin: f32,
}

impl<K: 'static> Clone for RowsHandle<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: 'static> Copy for RowsHandle<K> {}

impl<K: Clone + 'static> Default for RowsHandle<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Clone + 'static> RowsHandle<K> {
    /// A handle no component has been given yet.
    pub fn new() -> Self {
        Self(signal(None))
    }

    /// Scrolls to the row `key` names, built or not, so it stands where `align` says with `margin` px left between it and the edge it is brought to, then brings the component itself into view in every scroll around it.
    ///
    /// It is held there while the rows around it are built and measured, until the person or the application scrolls, another row is gone to, the keyboard's cursor included, or the row goes. A key put among the rows by the same handler is found; one the component does not have is let go of.
    ///
    /// In a [`tree_view`](crate::tree_view) a node under shut branches opens them, telling its `on_expanded_change`; one in a branch whose nodes are still loading is waited for, and let go of when that load fails or ends without it.
    pub fn go_to(&self, key: &K, align: RowAlign, margin: f32) {
        self.0.set(Some(Wanted {
            row: key.clone(),
            align,
            margin,
        }));
    }

    /// The row asked for since the last time, read reactively, which no one is handed again.
    pub(crate) fn take(&self) -> Option<Wanted<K>> {
        let wanted = self.0.get();
        if wanted.is_some() {
            self.0.set(None);
        }
        wanted
    }
}

#[cfg(test)]
#[path = "rows_handle.test.rs"]
mod tests;
