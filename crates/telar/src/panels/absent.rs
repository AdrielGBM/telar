//! What stands in for the registry in a build that keeps no panels: it runs nothing it is handed.

use ui_tree::{PanelAnswer, PanelAsk, PanelTone};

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

#[derive(Default)]
pub(crate) struct PanelActions(());

impl PanelActions {
    pub(crate) fn run(&self, _action: u32) -> bool {
        false
    }
}

pub(crate) struct PanelRead {
    pub(crate) answer: PanelAnswer,
    pub(crate) actions: PanelActions,
}

pub(crate) fn read_panels(_ask: &PanelAsk) -> PanelRead {
    PanelRead {
        answer: PanelAnswer::default(),
        actions: PanelActions::default(),
    }
}
