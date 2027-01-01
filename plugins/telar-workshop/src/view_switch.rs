//! The views the area beside the sidebar can show, and what stands for each in the top bar's switch.

use telar::{IconName, icon};

use crate::keymap::Action;
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{VIEW_CANVAS, VIEW_DOCS, VIEW_MATRIX};

/// The views offered, in the order the tabs and Alt+1, Alt+2 and Alt+3 give them, each with its [`crate::strings`] key.
pub(crate) const VIEWS: [(ViewMode, &str); 3] = [
    (ViewMode::Canvas, VIEW_CANVAS),
    (ViewMode::Matrix, VIEW_MATRIX),
    (ViewMode::Docs, VIEW_DOCS),
];

/// What `view` is called, as a [`crate::strings`] key.
pub(crate) fn view_key(view: ViewMode) -> &'static str {
    VIEWS
        .into_iter()
        .find(|(listed, _)| *listed == view)
        .map_or(VIEW_CANVAS, |(_, key)| key)
}

pub(crate) fn view_icon(view: ViewMode) -> IconName {
    match view {
        ViewMode::Canvas => icon!("lucide:square-dashed"),
        ViewMode::Matrix => icon!("lucide:layout-grid"),
        ViewMode::Docs => icon!("lucide:book-open"),
    }
}

pub(crate) fn shown_by(view: ViewMode) -> Action {
    match view {
        ViewMode::Canvas => Action::ShowCanvas,
        ViewMode::Matrix => Action::ShowMatrix,
        ViewMode::Docs => Action::ShowDocs,
    }
}

#[cfg(test)]
#[path = "view_switch.test.rs"]
mod tests;
