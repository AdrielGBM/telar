//! The view switch in the top bar: icon tabs choosing what the area beside the sidebar shows, each named by a tooltip with the shortcut that picks it.

use telar::{Children, DeclaredCommand, IconName, LayoutError, LayoutItem, icon};
use telar_components::{TabProps, TabsProps, tab, tabs};

use crate::keymap::Action;
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{self, VIEW, VIEW_CANVAS, VIEW_DOCS, VIEW_MATRIX};

/// The views offered, in the order the tabs and Alt+1, Alt+2 and Alt+3 give them, each with its [`crate::strings`] key.
pub(crate) const VIEWS: [(ViewMode, &str); 3] = [
    (ViewMode::Canvas, VIEW_CANVAS),
    (ViewMode::Matrix, VIEW_MATRIX),
    (ViewMode::Docs, VIEW_DOCS),
];

pub(crate) fn view_switch(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    tabs(
        TabsProps::props()
            .value(state.view())
            .label(strings::reactive(VIEW))
            .children(Children::new(|| {
                VIEWS
                    .into_iter()
                    .map(|(view, key)| {
                        tab(TabProps::props()
                            .value(view)
                            .label(strings::reactive(key))
                            .icon(view_icon(view))
                            .maybe_shortcut(shown_by(view).keys().into_iter().next())
                            .build())
                    })
                    .collect()
            }))
            .build(),
    )
}

/// What `view` is called, as a [`crate::strings`] key.
pub(crate) fn view_key(view: ViewMode) -> &'static str {
    VIEWS
        .into_iter()
        .find(|(listed, _)| *listed == view)
        .map_or(VIEW_CANVAS, |(_, key)| key)
}

fn view_icon(view: ViewMode) -> IconName {
    match view {
        ViewMode::Canvas => icon!("lucide:square-dashed"),
        ViewMode::Matrix => icon!("lucide:layout-grid"),
        ViewMode::Docs => icon!("lucide:book-open"),
    }
}

fn shown_by(view: ViewMode) -> Action {
    match view {
        ViewMode::Canvas => Action::ShowCanvas,
        ViewMode::Matrix => Action::ShowMatrix,
        ViewMode::Docs => Action::ShowDocs,
    }
}

#[cfg(test)]
#[path = "view_switch.test.rs"]
mod tests;
