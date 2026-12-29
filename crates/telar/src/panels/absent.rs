//! What stands in for the registry in a build that keeps no panels: it runs nothing it is handed.

use ui_tree::PanelTone;

use super::{Entry, Panel};

#[derive(Clone, Copy)]
pub(super) struct PanelId;

#[derive(Clone, Copy)]
pub(super) struct EntryId;

pub(super) fn register<P: Panel>(_make: impl FnOnce() -> P) -> PanelId {
    PanelId
}

pub(super) fn record(_panel: PanelId, _entry: impl FnOnce() -> Entry) {}

pub(super) fn begin(_panel: PanelId, _entry: impl FnOnce() -> Entry) -> EntryId {
    EntryId
}

pub(super) fn end(_entry: EntryId, _tone: PanelTone) {}
