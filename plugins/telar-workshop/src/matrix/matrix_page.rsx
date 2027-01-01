[logic]
use telar::preview::{MatrixCell, PreviewEntry};
use telar::{Clip, untrack};
use telar_components::{
    ButtonProps, EmptyStateProps, ItemProps, ItemToggle, MenuProps, SeparatorProps, button,
    empty_state, item, menu, separator,
};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::canvas::HEADER_HEIGHT;
use crate::matrix::cell::CELL_OUTER_WIDTH;
use crate::matrix::matrix_cell::{MatrixCellProps, matrix_cell};
use crate::matrix::plan::{Plan, grids};
use crate::matrix::{AxisRow, MatrixAxes, Planned, axis_switches, keep_focus_on, open_cell};
use crate::state::WorkshopState;
use crate::strings::{self, MATRIX_AXES_MENU, MATRIX_CELLS, OPEN_IN_CANVAS, RESET_AXES};

const ROW_HEADING_WIDTH: f32 = WORKBENCH_GRID * 20.0;
const GAP: f32 = WORKBENCH_GRID * 2.0;

/// The matrix of one preview: its cells side by side under headings for the axes, a row of them for each combination of the outer ones, or why there are none.
///
/// Its header is as tall as the canvas header, so switching views leaves the header where it was: the preview's name, the button opening the focused cell in the canvas, and the axes behind a menu. The menu has a switch for each axis the matrix can vary, with the values it takes beside it: those of the preview's own matrix are on while it is shown, and turning any changes it into a matrix of the axes picked, which a last row, there while it is, resets.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub entry: PreviewEntry,
}

let (state, entry) = (props.state, props.entry);
state.learn_args(&entry);
let name = format!("{} / {}", entry.title, entry.name);
let axes = state.matrix_axes();
let is_custom =
    move || entry.matrix.is_some() && !axes.with(|axes| axes.is_declared_for(&entry));
let planned = {
    let state = state.clone();
    memo(move || Planned::new(&state, &entry))
};
effect({
    let state = state.clone();
    move || planned.with(|planned| keep_focus_on(&state, planned.cells()))
});
let plays = {
    let state = state.clone();
    move |plan: &Plan, cell: &MatrixCell| {
        untrack(|| plan.plays_in(cell, &state.args(&entry).states()))
    }
};
let focus = state.matrix_focus();
let focused = memo(move || {
    let focused = focus.get()?;
    planned.with(|planned| {
        planned
            .cells()
            .iter()
            .find(|cell| cell.id == focused)
            .cloned()
    })
});

[view]
col grow:1 min_width:0 min_height:0
    row align:center shrink:0 height:HEADER_HEIGHT pad_x:(WORKBENCH_GRID * 1.5) gap:WORKBENCH_GRID fill:(use_workbench_tokens().panel_background)
        col grow:1 min_width:0
            text "{name}" min_width:0 font_weight:semibold text_wrap:nowrap clip:(Clip::both())
        row
            if let Some(cell) = $focused
                button icon:"lucide:square-arrow-out-up-right" label:(strings::text(OPEN_IN_CANVAS)) variant:ghost tone:ink on_press:(move |_| open_cell(&state, &entry, &cell.peek()))
        menu on_activate:(move |row: AxisRow| if row == AxisRow::Reset { axes.set(MatrixAxes::Declared) })
            button slot:"trigger" icon:"lucide:ellipsis" label:(strings::text(MATRIX_AXES_MENU)) variant:ghost tone:ink
            for switch in axis_switches(&state, entry)
                item key:(AxisRow::Axis(switch.axis.clone())) label:switch.label detail:switch.values toggle:ItemToggle::Switch selected:switch.on
            if is_custom()
                separator
                item key:AxisRow::Reset label:(strings::text(RESET_AXES))
    col grow:1 min_width:0 min_height:0
        match planned.get()
            planned
                view cells with:planned

[view "cells" with:(planned: Planned)]
match planned.plan.clone()
    Ok(plan)
        scroll grow:1 min_width:0 min_height:0 a11y_label:(strings::text(MATRIX_CELLS))
            col align:start gap:GAP pad:GAP
                if let Some(warning) = plan.warning()
                    row role:status
                        text "{warning}" color:$theme.warning
                for grid in grids(&plan.cells)
                    let is_headed = grid.rows.iter().any(|row| row.heading.is_some())
                    col gap:GAP role:section a11y_label:(strings::text(MATRIX_CELLS))
                        row align:start gap:GAP
                            if is_headed
                                view heading with:(None, ROW_HEADING_WIDTH)
                            for column in grid.columns
                                view heading with:(Some(column), CELL_OUTER_WIDTH)
                        for row in grid.rows
                            row align:start gap:GAP
                                if is_headed
                                    view heading with:(row.heading, ROW_HEADING_WIDTH)
                                for cell in row.cells
                                    let runs = plays(&plan, &cell)
                                    matrix_cell state:(state.clone()) entry:entry cell:cell toolbar:(planned.toolbar.clone()) edited:(planned.edited.clone()) plays:runs
    Err(problem)
        col grow:1 min_width:0 min_height:0 align:center justify:center
            empty_state title:(problem.text()) announced

[view "heading" with:(heading: Option<String>, width: f32)]
col shrink:0 width:width pad_x:WORKBENCH_GRID
    if let Some(heading) = heading
        text "{heading}" min_width:0 font_weight:semibold color:(use_workbench_tokens().text_muted)
