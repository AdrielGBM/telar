//! The Matrix view: the selected preview once per cell of its matrix, or of one built from the axes picked, side by side under headings for the axes.
//!
//! Each cell mounts the first time it scrolls into view, on a canvas of its own in the cell's environment over the toolbar's, and runs the preview's play and accessibility checks there; its badges say how they came out, with the snapshot status the last `cargo telar test` recorded. Pressing a cell focuses it: the Layout and Accessibility panels and the measure and outline marks follow its canvas, the Snapshot panel reviews its snapshot, and "Open in canvas" opens the preview on the Canvas view in the cell's globals and args.

mod cell;
mod plan;

use std::rc::Rc;

use telar::__markup::{MarkupCall, markup};
use telar::preview::host::ArgState;
use telar::preview::{ArgValue, Axis, Matrices, Matrix, MatrixCell, PreviewEntry};
use telar::{
    Accessible, AlignItems, Clip, ClippedItem, ColorScheme, Container, JustifyContent, LayoutError,
    LayoutItem, LayoutScrollArea, LayoutStyle, Reactive, ReactiveList, RectStyle, Role, RwSignal,
    ShapeStyle, StyledContainer, Text, TextWrap, batch, box_item, children, signal,
    use_resolved_scheme, use_theme_tokens,
};
use telar_components::{
    ButtonProps, EmptyStateProps, ItemProps, ItemToggle, NoKey, Rows, SeparatorProps, empty_state,
    item, separator,
};
use telar_devtools::{WORKBENCH_GRID, workbench_fill, workbench_muted};
use telar_icons::icon;

pub(crate) use plan::{CustomAxis, MatrixAxes, PickedAxis};

use self::cell::CELL_OUTER_WIDTH;
use self::plan::{
    GLOBAL_AXES, Grid, MATRIX_WARN_AT, Plan, Problem, declared_axes, grids, varied_args,
};
use crate::canvas::{HEADER_HEIGHT, states};
use crate::more_menu::more_button;
use crate::settings::{CanvasSettings, CanvasSize, ModeChoice};
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{
    self, MATRIX_AXES_MENU, MATRIX_CAPPED, MATRIX_CELLS, MATRIX_EMPTY, MATRIX_INVALID,
    MATRIX_LARGE, MATRIX_NONE, MATRIX_PICK, OPEN_IN_CANVAS, RESET_AXES,
};
use crate::tool_button::tool_button;

/// The args edited in the Controls panel and the values they hold, which every cell of the matrix takes under its own.
pub(crate) type Edited = Rc<[(&'static str, ArgValue)]>;

const ROW_HEADING_WIDTH: f32 = WORKBENCH_GRID * 20.0;
const GAP: f32 = WORKBENCH_GRID * 2.0;

pub(crate) fn matrix(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    if state.entries().is_empty() {
        return states::empty();
    }
    let selected = state.clone();
    let building = state.clone();
    let page = ReactiveList::with_style(
        workbench_fill(),
        move || selected.selected().into_iter().collect(),
        |entry: &PreviewEntry| entry.id,
        move |entry| page(&building, entry),
    )?;
    Ok(box_item(page))
}

fn page(state: &WorkshopState, entry: PreviewEntry) -> Result<Box<dyn LayoutItem>, LayoutError> {
    state.learn_args(&entry);
    let shown: RwSignal<Rc<[MatrixCell]>> = signal(Rc::from([]));
    let column = Container::new(
        workbench_fill(),
        vec![header(state, entry, shown)?, cells(state, entry, shown)?],
    )?;
    Ok(box_item(column))
}

/// As tall as the canvas header, so switching views leaves the header where it was: the preview's name, the button opening the focused cell in the canvas, and the axes behind a menu.
fn header(
    state: &WorkshopState,
    entry: PreviewEntry,
    shown: RwSignal<Rc<[MatrixCell]>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let name = format!("{} / {}", entry.title, entry.name);
    let title = Text::declaring(
        move || name.clone(),
        LayoutStyle::new().min_width(0.0),
        |text| text.with_font_weight(600).with_text_wrap(TextWrap::NoWrap),
    )?;
    let title = Container::new(
        LayoutStyle::new().flex_grow(1.0).min_width(0.0),
        children![ClippedItem::new(box_item(title), Clip::both())],
    )?;
    let mut items = children![title];
    items.push(open_in_canvas(state, entry, shown)?);
    items.push(more_button(MATRIX_AXES_MENU, axis_rows(state, entry))?);
    let header = StyledContainer::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .flex_shrink(0.0)
            .height(HEADER_HEIGHT)
            .padding_horizontal(WORKBENCH_GRID * 1.5)
            .gap(WORKBENCH_GRID),
        |_| {
            let tokens = telar_devtools::use_workbench_tokens();
            RectStyle::default().with_fill(tokens.panel_background)
        },
        items,
    )?;
    Ok(box_item(header))
}

/// A switch for each axis the matrix can vary, with the values it takes beside it: those of the preview's own matrix are on while it is shown, and turning any changes it into a matrix of the axes picked, which a last row, there while it is, resets.
fn axis_rows(state: &WorkshopState, entry: PreviewEntry) -> Rows<NoKey> {
    let state = state.clone();
    markup(move |rows| {
        let args = state.args(&entry).states();
        let matrices = Matrices::installed();
        for (axis, label) in pickable(&entry, &args, &matrices) {
            MarkupCall::call(rows, axis_row(&state, entry, axis, label), item)?;
        }
        let axes = state.matrix_axes();
        if entry.matrix.is_some() && !axes.with(|axes| axes.is_declared_for(&entry)) {
            MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
            let reset = ItemProps::props()
                .label(strings::reactive(RESET_AXES))
                .on_press(move |_| axes.set(MatrixAxes::Declared))
                .build();
            MarkupCall::call(rows, reset, item)?;
        }
        Ok(())
    })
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

fn axis_row(
    state: &WorkshopState,
    entry: PreviewEntry,
    axis: CustomAxis,
    label: Reactive<String>,
) -> ItemProps {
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
    ItemProps::props()
        .label(label)
        .selected(on)
        .toggle(ItemToggle::Switch)
        .detail(values)
        .build()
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

/// Opens the preview on the Canvas view as the focused cell shows it, offered while a cell shown is focused.
fn open_in_canvas(
    state: &WorkshopState,
    entry: PreviewEntry,
    shown: RwSignal<Rc<[MatrixCell]>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let focus = state.matrix_focus();
    let opening = state.clone();
    let offered = ReactiveList::with_style(
        LayoutStyle::row(),
        move || {
            let focused = focus.get();
            shown.with(|cells| {
                cells
                    .iter()
                    .find(|cell| Some(&cell.id) == focused.as_ref())
                    .cloned()
                    .into_iter()
                    .collect()
            })
        },
        |cell: &MatrixCell| cell.id.clone(),
        move |cell| {
            let state = opening.clone();
            tool_button(
                ButtonProps::props()
                    .icon(icon!("lucide:square-arrow-out-up-right"))
                    .label(strings::reactive(OPEN_IN_CANVAS))
                    .on_press(move |_| open_cell(&state, &entry, &cell))
                    .build(),
            )
        },
    )?;
    Ok(box_item(offered))
}

/// Shows `entry` on the Canvas view with the toolbar set to `cell`'s globals and its args to the cell's.
pub(super) fn open_cell(state: &WorkshopState, entry: &PreviewEntry, cell: &MatrixCell) {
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

/// What the cells are built from: a change to any of it mounts every cell afresh, so each runs its play again in what it now shows.
#[derive(Clone)]
struct Asked {
    axes: MatrixAxes,
    settings: Rc<CanvasSettings>,
    scheme: ColorScheme,
    remounts: u64,
    /// The args edited in the Controls panel, which every cell takes under its own values.
    edited: Edited,
}

impl Asked {
    /// Keyed on the mode the cells resolve for a preview asking for `asked`, so a change of scheme remounts them only where it changes what they show.
    fn key(&self, asked: Option<&str>) -> impl std::hash::Hash + use<> {
        let settings = &self.settings;
        (
            self.axes.clone(),
            settings.mode.mode(asked, self.scheme),
            settings.locale.clone(),
            settings.direction,
            settings.high_contrast,
            settings.background,
            self.remounts,
            self.edited
                .iter()
                .map(|(name, value)| (*name, value.to_string()))
                .collect::<Vec<_>>(),
        )
    }
}

fn cells(
    state: &WorkshopState,
    entry: PreviewEntry,
    shown: RwSignal<Rc<[MatrixCell]>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let asking = state.clone();
    let building = state.clone();
    let cells = ReactiveList::with_style(
        workbench_fill(),
        move || {
            vec![Asked {
                axes: asking.matrix_axes().get(),
                settings: Rc::new(asking.canvas_settings().get()),
                scheme: use_resolved_scheme(),
                remounts: asking.remounts(),
                edited: edited_args(&asking.args(&entry).states()),
            }]
        },
        move |asked: &Asked| asked.key(entry.env.mode),
        move |asked| {
            let args = building.args(&entry).states();
            let planned = plan::plan(&entry, &asked.axes, &args, &Matrices::installed());
            match planned {
                Ok(plan) => {
                    shown.set(Rc::from(plan.cells.as_slice()));
                    keep_focus_on(&building, &plan.cells);
                    planned_cells(
                        &building,
                        entry,
                        &plan,
                        (asked.settings, asked.scheme),
                        Rc::clone(&asked.edited),
                    )
                }
                Err(problem) => {
                    shown.set(Rc::from([]));
                    notice(problem)
                }
            }
        },
    )?;
    Ok(box_item(cells))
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

fn planned_cells(
    state: &WorkshopState,
    entry: PreviewEntry,
    plan: &Plan,
    (settings, scheme): (Rc<CanvasSettings>, ColorScheme),
    edited: Edited,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let mut items = Vec::new();
    if let Some(warning) = warning(plan) {
        items.push(warning);
    }
    let args = state.args(&entry).states();
    let plays = |cell: &MatrixCell| plan.plays_in(cell, &args);
    for grid in grids(&plan.cells) {
        items.push(table(
            state,
            entry,
            &grid,
            (&settings, scheme, &edited),
            &plays,
        )?);
    }
    let column = Container::new(
        LayoutStyle::column()
            .align_items(AlignItems::FLEX_START)
            .gap(GAP)
            .padding_all(GAP),
        items,
    )?;
    let scroll = LayoutScrollArea::new(workbench_fill(), box_item(column))?
        .stop_label(|| strings::text(MATRIX_CELLS));
    Ok(box_item(scroll))
}

fn warning(plan: &Plan) -> Option<Box<dyn LayoutItem>> {
    let (shown, total) = (plan.cells.len(), plan.total);
    let text: Box<dyn Fn() -> String> = if plan.capped() {
        Box::new(move || {
            strings::text_with_values(
                MATRIX_CAPPED,
                &[("shown", &shown.to_string()), ("total", &total.to_string())],
            )
        })
    } else if total > MATRIX_WARN_AT {
        Box::new(move || strings::text_with(MATRIX_LARGE, &total.to_string()))
    } else {
        return None;
    };
    let text = Text::declaring(text, LayoutStyle::new(), |text| {
        text.with_color(use_theme_tokens().warning())
    })
    .ok()?;
    let status = Container::new(LayoutStyle::row(), children![text])
        .ok()?
        .role(Role::Status);
    Some(box_item(status))
}

/// The column headings over a row of cells for each combination of the outer axes, each row under its heading.
fn table(
    state: &WorkshopState,
    entry: PreviewEntry,
    grid: &Grid,
    (settings, scheme, edited): (&Rc<CanvasSettings>, ColorScheme, &Edited),
    plays: &dyn Fn(&MatrixCell) -> bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let headed = grid.rows.iter().any(|row| row.heading.is_some());
    let mut lines = Vec::new();
    let mut headings = Vec::new();
    if headed {
        headings.push(heading(None, ROW_HEADING_WIDTH)?);
    }
    for column in &grid.columns {
        headings.push(heading(Some(column.clone()), CELL_OUTER_WIDTH)?);
    }
    lines.push(line(headings)?);
    for row in &grid.rows {
        let mut items = Vec::new();
        if headed {
            items.push(heading(row.heading.clone(), ROW_HEADING_WIDTH)?);
        }
        for matrix_cell in &row.cells {
            items.push(cell::cell(
                state,
                entry,
                matrix_cell.clone(),
                (Rc::clone(settings), scheme, Rc::clone(edited)),
                plays(matrix_cell),
            )?);
        }
        lines.push(line(items)?);
    }
    let table = Container::new(LayoutStyle::column().gap(GAP), lines)?
        .role(Role::Section)
        .a11y_label(|| strings::text(MATRIX_CELLS));
    Ok(box_item(table))
}

fn line(items: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let line = Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::FLEX_START)
            .gap(GAP),
        items,
    )?;
    Ok(box_item(line))
}

fn heading(text: Option<String>, width: f32) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let mut items = Vec::new();
    if let Some(text) = text {
        items.push(box_item(Text::declaring(
            move || text.clone(),
            LayoutStyle::new().min_width(0.0),
            |text| workbench_muted(text.with_font_weight(600)),
        )?));
    }
    let heading = Container::new(
        LayoutStyle::column()
            .flex_shrink(0.0)
            .width(width)
            .padding_horizontal(WORKBENCH_GRID),
        items,
    )?;
    Ok(box_item(heading))
}

/// What the matrix shows in place of its cells while `problem` leaves it none: an empty state titled by what is missing, heard as it appears.
fn notice(problem: Problem) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let title = Reactive::of(move || match &problem {
        Problem::NoMatrix => strings::text(MATRIX_NONE),
        Problem::NoAxes => strings::text(MATRIX_PICK),
        Problem::Invalid(error) => strings::text_with(MATRIX_INVALID, error),
        Problem::Empty => strings::text(MATRIX_EMPTY),
    });
    let state = empty_state(
        EmptyStateProps::props()
            .title(title)
            .announced(true)
            .build(),
    )?;
    let centered = Container::new(
        workbench_fill()
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER),
        vec![state],
    )?;
    Ok(box_item(centered))
}

#[cfg(test)]
#[path = "matrix.test.rs"]
mod tests;
