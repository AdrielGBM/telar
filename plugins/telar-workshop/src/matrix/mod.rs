//! The Matrix view: the selected preview once per cell of its matrix, or of one built from the axes picked, side by side under headings for the axes.
//!
//! Each cell mounts the first time it scrolls into view, on a canvas of its own in the cell's environment over the toolbar's, and runs the preview's play and accessibility checks there; its badges say how they came out, with the snapshot status the last `cargo telar test` recorded. Pressing a cell focuses it: the Layout and Accessibility panels and the measure and outline marks follow its canvas, the Snapshot panel reviews its snapshot, and "Open in canvas" opens the preview on the Canvas view in the cell's globals and args.

telar::rsx_modules!();

mod cell;
mod plan;

use std::rc::Rc;

use telar::preview::host::ArgState;
use telar::preview::{ArgValue, Axis, Matrices, Matrix, MatrixCell, PreviewEntry};
use telar::{Binding, Reactive, batch, use_resolved_scheme};

pub(crate) use plan::{CustomAxis, MatrixAxes, PickedAxis};

use self::cell::Toolbar;
use self::plan::{GLOBAL_AXES, Plan, Problem, declared_axes, varied_args};
use crate::settings::{CanvasSize, ModeChoice};
use crate::state::{ViewMode, WorkshopState};
use crate::strings;

/// The args edited in the Controls panel and the values they hold, which every cell of the matrix takes under its own.
pub(crate) type Edited = Rc<[(&'static str, ArgValue)]>;

/// What a row of the axes menu stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum AxisRow {
    Axis(CustomAxis),
    Reset,
}

/// An axis the matrix can vary: whether it does, and the values it takes.
#[derive(Clone)]
struct AxisSwitch {
    axis: CustomAxis,
    label: Reactive<String>,
    values: Reactive<String>,
    on: Binding<bool>,
}

fn axis_switches(state: &WorkshopState, entry: PreviewEntry) -> Vec<AxisSwitch> {
    let args = state.args(&entry).states();
    pickable(&entry, &args, &Matrices::installed())
        .into_iter()
        .map(|(axis, label)| axis_switch(state, entry, axis, label))
        .collect()
}

/// The axes `entry`'s matrix can vary, each with its label: the globals that take more than one value and the args with a fixed set of values, and whatever the preview's own matrix varies besides.
fn pickable(
    entry: &PreviewEntry,
    args: &[ArgState],
    matrices: &Matrices,
) -> Vec<(CustomAxis, Reactive<String>)> {
    let declared = declared_axes(entry, matrices);
    let declares = |axis: &CustomAxis| {
        declared
            .iter()
            .any(|own| CustomAxis::of(own).as_ref() == Some(axis))
    };
    let varies = |axis: &CustomAxis| {
        axis.axis(args, matrices)
            .is_some_and(|axis| Matrix::count(&[axis], entry, matrices) > 1)
    };
    let mut pickable: Vec<(CustomAxis, Reactive<String>)> = GLOBAL_AXES
        .into_iter()
        .filter(|(axis, _)| varies(axis) || declares(axis))
        .map(|(axis, key)| (axis, strings::reactive(key)))
        .collect();
    let mut names = varied_args(args);
    for axis in &declared {
        if let Axis::Arg(name, _) | Axis::ArgValues(name) = axis
            && !names.contains(name)
        {
            names.push(name);
        }
    }
    for name in names {
        pickable.push((
            CustomAxis::Arg(name.to_string()),
            Reactive::of(move || name.to_string()),
        ));
    }
    pickable
}

fn axis_switch(
    state: &WorkshopState,
    entry: PreviewEntry,
    axis: CustomAxis,
    label: Reactive<String>,
) -> AxisSwitch {
    let axes = state.matrix_axes();
    let picked_now = move |axis: &CustomAxis| {
        axes.with(|axes| {
            axes.picked(&entry, &Matrices::installed())
                .into_iter()
                .find(|picked| picked.axis == *axis)
        })
    };
    let (watched, flipped) = (axis.clone(), axis.clone());
    let on = axes.bind(
        move |axes| {
            axes.picked(&entry, &Matrices::installed())
                .iter()
                .any(|picked| picked.axis == watched)
        },
        move |axes, on| *axes = axes.toggled(&entry, &Matrices::installed(), &flipped, on),
    );
    let shown = axis.clone();
    let args = state.args(&entry).states();
    let values = Reactive::of(move || {
        let matrices = Matrices::installed();
        let picked = PickedAxis {
            declared: picked_now(&shown).is_some_and(|picked| picked.declared),
            axis: shown.clone(),
        };
        picked
            .axis_in(&declared_axes(&entry, &matrices), &args, &matrices)
            .map(|axis| axis_values(axis, &entry, &matrices))
            .unwrap_or_default()
    });
    AxisSwitch {
        axis,
        label,
        values,
        on,
    }
}

/// The values `axis` takes, as the cells' headings name them.
fn axis_values(axis: Axis, entry: &PreviewEntry, matrices: &Matrices) -> String {
    Matrix::expand(&[axis], entry, matrices)
        .unwrap_or_default()
        .iter()
        .filter_map(|cell| {
            let place = cell.coordinates.first()?;
            let values: Vec<&str> = place.iter().map(|(_, value)| value.as_str()).collect();
            Some(values.join(" "))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Shows `entry` on the Canvas view with the toolbar set to `cell`'s globals and its args to the cell's.
fn open_cell(state: &WorkshopState, entry: &PreviewEntry, cell: &MatrixCell) {
    batch(|| {
        let globals = &cell.globals;
        // Read before the update: telling a mode for a scheme reads the theme's signals, which the settings' borrow would already hold.
        let mode = globals.mode.as_ref().map(ModeChoice::for_mode);
        state.canvas_settings().update(|settings| {
            if let Some(mode) = mode {
                settings.mode = mode;
            }
            if let Some(locale) = &globals.locale {
                settings.locale = Some(locale.clone());
            }
            if let Some(direction) = globals.direction {
                settings.direction = Some(direction);
            }
            if let Some(viewport) = globals.viewport {
                settings.size = CanvasSize::Custom {
                    width: viewport.width,
                    height: viewport.height,
                };
                settings.rotated = false;
            }
        });
        let args = state.args(entry);
        for (name, value) in &cell.args {
            let _ = args.set(name, value.clone());
        }
        state.view().set(ViewMode::Canvas);
    });
}

/// What the cells are built from, and the cells that come of it: a change to any of it mounts every cell afresh, so each runs its play again in what it now shows.
#[derive(Clone, PartialEq)]
struct Planned {
    axes: MatrixAxes,
    toolbar: Rc<Toolbar>,
    remounts: u64,
    edited: Edited,
    plan: Result<Plan, Problem>,
}

impl Planned {
    fn new(state: &WorkshopState, entry: &PreviewEntry) -> Self {
        let axes = state.matrix_axes().get();
        let args = state.args(entry).states();
        Self {
            toolbar: Rc::new(
                state
                    .canvas_settings()
                    .with(|settings| Toolbar::over(settings, entry, use_resolved_scheme())),
            ),
            remounts: state.remounts(),
            edited: edited_args(&args),
            plan: plan::plan(entry, &axes, &args, &Matrices::installed()),
            axes,
        }
    }

    fn cells(&self) -> &[MatrixCell] {
        match &self.plan {
            Ok(plan) => &plan.cells,
            Err(_) => &[],
        }
    }
}

/// Focuses the first of `cells` unless one of them already is, so the inspection panels always have a cell to follow.
fn keep_focus_on(state: &WorkshopState, cells: &[MatrixCell]) {
    let focus = state.matrix_focus();
    let held = focus.peek_with(|focused| {
        focused
            .as_deref()
            .is_some_and(|id| cells.iter().any(|cell| cell.id == id))
    });
    if !held {
        focus.set(cells.first().map(|cell| cell.id.clone()));
    }
}

/// The args edited in the Controls panel and the values they hold.
fn edited_args(args: &[ArgState]) -> Edited {
    args.iter()
        .filter(|arg| arg.edited)
        .filter_map(|arg| Some((arg.name, arg.value.clone()?)))
        .collect()
}

#[cfg(test)]
#[path = "matrix.test.rs"]
mod tests;
