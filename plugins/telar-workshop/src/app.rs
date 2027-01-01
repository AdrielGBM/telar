//! [`WorkshopApp`]: the workshop as the application a preview build runs.

use std::path::PathBuf;
use std::rc::Rc;

use telar::preview::PreviewEntry;
use telar::preview::host::{PreviewRequest, duplicate_ids, requested_preview, test_report_path};
use telar::{App, Color, LayoutItem, reset_layout_runtime, use_resolved_scheme};
use telar_devtools::{WorkbenchTheme, workbench_scope};

use crate::canvas::env::follow_reduced_motion;
use crate::state::WorkshopState;
use crate::workshop::{WorkshopProps, workshop};
use crate::{address, store};

/// The component workshop: a sidebar listing `entries`, a canvas rendering the selected one, and panels to edit its args.
///
/// It opens where the location it was started at points (`--location`, a link the workshop copied, a page's address), else on the preview [`requested_preview`] names by id, else where it was when it last closed, else on the first preview; the component the request names narrows the sidebar. After a hot reload it stays where it was. A `goto:` line on the hot-reload channel moves it while it runs.
///
/// Under `cargo telar preview` it keeps the selection, the view, the sidebar groups left open, the pane sizes and the canvas toolbar's settings between runs in `<workspace>/.telar/workshop/state`, or in the page's `localStorage` in a browser. Edited args last the run and travel in its address, which also carries the Matrix view's axes and focused cell, so a page reloaded comes back where it was. Its Snapshot panel reviews the `report.json` the workspace's last `cargo telar test` wrote.
pub struct WorkshopApp {
    entries: Rc<[PreviewEntry]>,
    requested: PreviewRequest,
    project_name: Option<String>,
    report: Option<PathBuf>,
}

impl WorkshopApp {
    /// The workshop for `entries`, in the order they are listed. A debug build panics when two of them share an id, naming where each is written.
    pub fn new(entries: Vec<PreviewEntry>) -> Self {
        if cfg!(debug_assertions)
            && let Some(duplicates) = duplicate_ids(&entries)
        {
            panic!("{duplicates}");
        }
        Self {
            entries: entries.into(),
            requested: requested_preview(),
            project_name: None,
            report: test_report_path(),
        }
    }

    /// Opens on the preview `id` names, whatever the environment asked for. An id no preview has is ignored.
    pub fn select(mut self, id: impl Into<String>) -> Self {
        self.requested.id = Some(id.into());
        self
    }

    /// The name the command menu's trigger in the top bar shows; until one is set it shows the workshop's own. `telar::app!` sets the package's own, read as it is compiled.
    pub fn project_name(mut self, name: impl Into<String>) -> Self {
        self.project_name = Some(name.into());
        self
    }

    /// Reviews the test report at `path` in place of the workspace's.
    #[cfg(test)]
    pub(crate) fn test_report(mut self, path: impl Into<PathBuf>) -> Self {
        self.report = Some(path.into());
        self
    }
}

impl App for WorkshopApp {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        store::install();
        let state = WorkshopState::resume(
            Rc::clone(&self.entries),
            &self.requested,
            self.report.clone(),
        );
        follow_reduced_motion(&state);
        address::follow(&state);
        let props = WorkshopProps::props()
            .state(state)
            .project_name(self.project_name.clone())
            .build();
        let chrome =
            workbench_scope(|| workshop(props)).expect("the workshop's chrome failed to build");
        Box::new(chrome)
    }

    fn clear_color(&self) -> Option<Color> {
        Some(WorkbenchTheme::for_scheme(use_resolved_scheme()).surface)
    }
}

#[cfg(test)]
#[path = "app.test.rs"]
mod tests;
