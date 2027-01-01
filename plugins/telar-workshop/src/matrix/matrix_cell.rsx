[logic]
use std::rc::Rc;

use telar::preview::{MatrixCell, PreviewEntry};
use telar_components::{
    ContextMenuProps, ItemProps, TagProps, TooltipProps, context_menu, item, tag, tooltip,
};
use telar_devtools::{WORKBENCH_GRID, WORKBENCH_RADIUS, use_workbench_tokens};

use crate::matrix::cell::{
    CELL_OUTER_WIDTH, CELL_WIDTH, FOCUSED_RING, PAD, Status, Toolbar, sizing,
};
use crate::matrix::cell_canvas::{CellCanvasProps, cell_canvas};
use crate::matrix::plan::cell_label;
use crate::matrix::{Edited, open_cell};
use crate::state::WorkshopState;
use crate::strings::{self, FOCUS_CELL, OPEN_IN_CANVAS};

/// One cell of the matrix as a card: its coordinates, which focus it when pressed as a press anywhere on it does, what its play, its accessibility checks and its last snapshot came to, and the preview, mounted the first time the cell scrolls into view. A secondary press or a long press offers the preview on the Canvas view as the cell shows it.
///
/// Why a cell failed stands on one line ending in an ellipsis at its edge, so a failed cell is as tall as its neighbors, with the whole of it in a tooltip and in the panels once the cell is focused.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub entry: PreviewEntry,
    pub cell: MatrixCell,
    pub toolbar: Rc<Toolbar>,
    /// The args edited in the Controls panel, set under the cell's own.
    pub edited: Edited,
    /// Whether the cell runs the preview's play.
    pub plays: bool,
}

let (state, entry, cell) = (props.state, props.entry, props.cell);
let (toolbar, edited, plays) = (props.toolbar, props.edited, props.plays);
let label = cell_label(&cell);
let focus = state.matrix_focus();
let focused = {
    let id = cell.id.clone();
    memo(move || focus.with(|focused| focused.as_deref() == Some(id.as_str())))
};
let focus_this = {
    let id = cell.id.clone();
    move || {
        focus.set_if_changed(Some(id.clone()));
    }
};
let checks = signal(Vec::<Status>::new());
let statuses = {
    let (review, id) = (state.snapshots().clone(), cell.id.clone());
    memo(move || {
        let snapshot = review.status(&id).map(Status::of_snapshot);
        checks.get().into_iter().chain(snapshot).collect::<Vec<_>>()
    })
};
let details = memo(move || {
    statuses.with(|statuses| {
        statuses
            .iter()
            .filter_map(|status| status.detail().map(str::to_string))
            .collect::<Vec<_>>()
    })
});
let (viewport, scale) = sizing(&entry, &cell);
let progress = signal(0.0_f32);
let seen = memo(move || progress.get() > 0.0);

[style]
use crate::styles::mono;

[view]
col shrink:0
    context_menu on_open:(focus_this.clone())
        col slot:"target" shrink:0 width:CELL_OUTER_WIDTH gap:(WORKBENCH_GRID / 2.0) pad:PAD fill:(use_workbench_tokens().panel_background) radius:WORKBENCH_RADIUS
                stroke:(if $focused { $theme.primary } else { use_workbench_tokens().border_subtle }) stroke_width:(if $focused { FOCUSED_RING } else { 1.0 })
                role:article a11y_label:(label.clone()) on_press:(move |_| focus_this())
            row align:center min_height:(WORKBENCH_GRID * 3.0) pad_x:(WORKBENCH_GRID / 2.0) radius:WORKBENCH_RADIUS role:button toggled:$focused
                    a11y_label:(strings::text_with(FOCUS_CELL, &label)) on_press:(move |_| focus_this())
                text @mono "{label}" min_width:0 font_weight:semibold
            row wrap gap:(WORKBENCH_GRID / 2.0)
                for status in $statuses key format!("{status:?}")
                    tag label:($status.text()) tone:($status.tone())
            col
                for detail in $details key detail.clone()
                    tooltip text:detail
                        text @mono "{$detail}" max_width:CELL_WIDTH color:(use_workbench_tokens().text_muted) max_lines:1 ellipsis
            col shrink:0 width:CELL_WIDTH height:(viewport.height * scale) track_view_progress:progress
                lazy when:$seen
                    cell_canvas state:(state.clone()) entry:entry cell:(cell.clone()) toolbar:(toolbar.clone()) edited:(edited.clone()) plays:plays checks:checks focused:focused
        item label:(strings::text(OPEN_IN_CANVAS)) on_press:(move |_| open_cell(&state, &entry, &cell))
