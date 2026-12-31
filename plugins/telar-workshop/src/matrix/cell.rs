//! One cell of the matrix: its coordinates, what its play, its accessibility checks and its last snapshot came to, and the preview, mounted the first time the cell scrolls into view on a canvas of its own in the cell's environment, with its play run there.

use std::cell::RefCell;
use std::num::NonZeroU16;
use std::rc::Rc;

use telar::preview::a11y::Severity;
use telar::preview::snapshot::SnapshotStatus;
use telar::preview::{Globals, MatrixCell, Play, PreviewEntry};

use super::Edited;
use telar::__markup::{MarkupCall, markup};
use telar::{
    Accessible, AlignItems, Border, BorderRadius, Children, Color, ColorScheme, Container,
    Direction, LayoutError, LayoutItem, LayoutStyle, Lazy, LocaleTag, Memo, ModeId, Reactive,
    ReactiveList, RectStyle, Region, RelayoutHook, Role, RwSignal, ShapeStyle, Size,
    StyledContainer, SurfaceFrame, Text, ViewRange, box_item, children, effect, memo, on_cleanup,
    scroll_progress_signal, signal, use_theme_tokens,
};
use telar_components::{
    ContextMenuProps, ItemProps, NoKey, Rows, TagProps, TooltipProps, context_menu, item, tag,
    tooltip,
};
use telar_devtools::{
    CanvasPanels, InspectionMarksProps, WORKBENCH_GRID, WORKBENCH_RADIUS, inspection_marks,
    use_workbench_tokens, workbench_mono, workbench_muted,
};

use super::open_cell;
use super::plan::cell_label;
use crate::canvas::inspected::PreviewOnly;
use crate::guarded::guarded;
use crate::settings::CanvasSettings;
use crate::settle::run_when_sized;
use crate::state::WorkshopState;
use crate::strings::{
    self, A11Y_ERRORS, A11Y_PASSED, A11Y_WARNINGS, BUILD_FAILED, FOCUS_CELL, OPEN_IN_CANVAS,
    PLAY_FAILED, PLAY_PASSED, PLAY_SKIPPED, SNAPSHOT_DRIFTED, SNAPSHOT_MATCHES,
};

pub(super) const CELL_WIDTH: f32 = 480.0;
const CELL_MAX_HEIGHT: f32 = 360.0;
const PAD: f32 = WORKBENCH_GRID;
const FOCUSED_RING: f32 = 2.0;
/// The outer width of a cell, which every column heading takes too so the headings line up over the cells.
pub(super) const CELL_OUTER_WIDTH: f32 = CELL_WIDTH + 2.0 * PAD;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    BuildFailed(String),
    PlayPassed,
    PlayFailed(String),
    /// Not run: the cell changes args the play was written against.
    PlaySkipped,
    Accessible,
    A11yWarnings(usize),
    A11yErrors(usize),
    SnapshotMatches,
    SnapshotDrifted,
}

#[derive(Clone, Copy)]
enum Tone {
    Good,
    Fair,
    Bad,
    Quiet,
}

impl Status {
    fn text(&self) -> String {
        match self {
            Self::BuildFailed(_) => strings::text(BUILD_FAILED),
            Self::PlayPassed => strings::text(PLAY_PASSED),
            Self::PlayFailed(_) => strings::text(PLAY_FAILED),
            Self::PlaySkipped => strings::text(PLAY_SKIPPED),
            Self::Accessible => strings::text(A11Y_PASSED),
            Self::A11yWarnings(count) => strings::text_with(A11Y_WARNINGS, &count.to_string()),
            Self::A11yErrors(count) => strings::text_with(A11Y_ERRORS, &count.to_string()),
            Self::SnapshotMatches => strings::text(SNAPSHOT_MATCHES),
            Self::SnapshotDrifted => strings::text(SNAPSHOT_DRIFTED),
        }
    }

    fn tone(&self) -> Tone {
        match self {
            Self::PlayPassed | Self::Accessible | Self::SnapshotMatches => Tone::Good,
            Self::A11yWarnings(_) => Tone::Fair,
            Self::PlaySkipped => Tone::Quiet,
            Self::BuildFailed(_)
            | Self::PlayFailed(_)
            | Self::A11yErrors(_)
            | Self::SnapshotDrifted => Tone::Bad,
        }
    }

    fn detail(&self) -> Option<&str> {
        match self {
            Self::BuildFailed(message) | Self::PlayFailed(message) => Some(message),
            _ => None,
        }
    }

    /// What the last test run found of the cell's snapshot: a match, or one that failed the run.
    pub(super) fn of_snapshot(status: SnapshotStatus) -> Self {
        match status.is_failure() {
            false => Self::SnapshotMatches,
            true => Self::SnapshotDrifted,
        }
    }
}

/// What the canvas toolbar sets of every cell of a preview's matrix, resolved for that preview, so a change of what no cell takes, or of a scheme the preview does not follow, leaves it equal.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Toolbar {
    mode: Option<ModeId>,
    locale: Option<LocaleTag>,
    direction: Option<Direction>,
    high_contrast: Option<bool>,
    background: Option<Color>,
}

impl Toolbar {
    /// What `settings` set over what `entry` asks for, the mode as the workshop's `scheme` resolves it.
    pub(crate) fn over(
        settings: &CanvasSettings,
        entry: &PreviewEntry,
        scheme: ColorScheme,
    ) -> Self {
        Self {
            mode: settings.mode.mode(entry.env.mode, scheme),
            locale: settings.locale.clone(),
            direction: settings.direction,
            high_contrast: settings.high_contrast,
            background: settings.background.color(entry.env.background),
        }
    }
}

/// Gives `globals`, already holding what the preview asks for, the `toolbar`'s settings over it, and then the cell's own; a canvas left with no direction reads in its locale's.
pub(crate) fn seed(globals: &Globals, toolbar: &Toolbar, cell: &MatrixCell) {
    if let Some(mode) = &toolbar.mode {
        globals.mode().set(Some(mode.clone()));
    }
    if let Some(locale) = &toolbar.locale {
        globals.locale().set(Some(locale.clone()));
    }
    if let Some(direction) = toolbar.direction {
        globals.direction().set(Some(direction));
    }
    if let Some(high) = toolbar.high_contrast {
        globals.high_contrast().set(Some(high));
    }
    globals.background().set(toolbar.background);
    cell.seed(globals);
    if globals.direction().peek().is_none()
        && let Some(locale) = globals.locale().peek()
    {
        globals
            .direction()
            .set(Some(Direction::for_locale(&locale)));
    }
}

/// The canvas a cell mounts on, and how far it is shrunk for display; where nothing declares a size it is the size `cargo telar test` runs a preview at, so a live result is the one the report holds.
pub(super) fn sizing(entry: &PreviewEntry, cell: &MatrixCell) -> (Size, f32) {
    let viewport = cell
        .globals
        .viewport
        .or(entry.canvas_env().viewport)
        .unwrap_or(Play::DEFAULT_VIEWPORT);
    let scale = (CELL_WIDTH / viewport.width)
        .min(CELL_MAX_HEIGHT / viewport.height)
        .min(1.0);
    (viewport, scale)
}

pub(super) fn cell(
    state: &WorkshopState,
    entry: PreviewEntry,
    cell: MatrixCell,
    (toolbar, edited): (Rc<Toolbar>, Edited),
    plays: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let label = cell_label(&cell);
    let rows = cell_rows(state, entry, cell.clone());
    let focus = state.matrix_focus();
    let id = cell.id.clone();
    let focused = memo(move || focus.with(|focused| focused.as_deref() == Some(id.as_str())));
    let focus_this = {
        let id = cell.id.clone();
        move || {
            focus.set_if_changed(Some(id.clone()));
        }
    };
    let checks = signal(Vec::new());
    let review = state.snapshots().clone();
    let snapshot_id = cell.id.clone();
    let statuses = memo(move || {
        let snapshot = review.status(&snapshot_id).map(Status::of_snapshot);
        checks.get().into_iter().chain(snapshot).collect::<Vec<_>>()
    });
    let (viewport, scale) = sizing(&entry, &cell);
    let seen = signal(false);
    let mounting = state.clone();
    let deferred = Lazy::new(
        LayoutStyle::column(),
        move || seen.get(),
        move || {
            Ok(vec![mounted(
                &mounting,
                &entry,
                &cell,
                &toolbar,
                Mount {
                    checks,
                    focused,
                    viewport,
                    scale,
                    plays,
                    edited: Rc::clone(&edited),
                },
            )?])
        },
    )?;
    let slot = Container::new(
        LayoutStyle::column()
            .shrink(0.0)
            .width(CELL_WIDTH)
            .height(viewport.height * scale),
        children![deferred],
    )?;
    let progress = scroll_progress_signal(slot.layout_node(), ViewRange::Cover);
    effect(move || {
        if progress.get() > 0.0 {
            seen.set_if_changed(true);
        }
    });
    let card = StyledContainer::new(
        LayoutStyle::column()
            .shrink(0.0)
            .width(CELL_OUTER_WIDTH)
            .gap(WORKBENCH_GRID / 2.0)
            .pad(PAD),
        move |_| {
            let tokens = use_workbench_tokens();
            let border = match focused.get() {
                true => Border::uniform(use_theme_tokens().primary(), FOCUSED_RING),
                false => Border::uniform(tokens.border_subtle, 1.0),
            };
            RectStyle::default()
                .with_fill(tokens.panel_background)
                .with_border(border)
                .with_radius(BorderRadius::all(WORKBENCH_RADIUS))
        },
        vec![
            focus_toggle(label.clone(), focused, focus_this.clone())?,
            badges(statuses)?,
            details(statuses)?,
            box_item(slot),
        ],
    )?
    .role(Role::Article)
    .a11y_label(move || label.clone())
    .on_press({
        let focus_this = focus_this.clone();
        move |_| focus_this()
    });
    let card = std::cell::Cell::new(Some(box_item(card)));
    let menu = context_menu(
        ContextMenuProps::props()
            .on_open(focus_this)
            .target(Children::one(move || {
                Ok(card.take().expect("the card is placed once"))
            }))
            .children(rows)
            .build(),
    )?;
    let column = Container::new(LayoutStyle::column().shrink(0.0), vec![menu])?;
    Ok(box_item(column))
}

/// The rows of the menu a secondary press or a long press on the cell opens: the preview on the Canvas view as the cell shows it.
fn cell_rows(state: &WorkshopState, entry: PreviewEntry, cell: MatrixCell) -> Rows<NoKey> {
    let state = state.clone();
    markup(move |rows| {
        let (state, cell) = (state.clone(), cell.clone());
        let open = ItemProps::props()
            .label(strings::reactive(OPEN_IN_CANVAS))
            .on_press(move |_| open_cell(&state, &entry, &cell))
            .build();
        MarkupCall::call(rows, open, item)
    })
}

/// Names the cell, and focuses it when pressed: the keyboard's way to what a press anywhere on the cell does.
fn focus_toggle(
    label: String,
    focused: Memo<bool>,
    focus: impl Fn() + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let shown = label.clone();
    let text = Text::declaring(
        move || shown.clone(),
        LayoutStyle::new().min_width(0.0),
        |text| workbench_mono(text).with_font_weight(600),
    )?;
    let toggle = StyledContainer::new(
        LayoutStyle::row()
            .align(AlignItems::CENTER)
            .min_height(WORKBENCH_GRID * 3.0)
            .pad_x(WORKBENCH_GRID / 2.0),
        |_| RectStyle::default().with_radius(BorderRadius::all(WORKBENCH_RADIUS)),
        children![text],
    )?
    .stop(Role::Button)
    .toggled(move || focused.get())
    .a11y_label(move || strings::text_with(FOCUS_CELL, &label))
    .on_press(move |_| focus());
    Ok(box_item(toggle))
}

fn badges(statuses: Memo<Vec<Status>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let row = ReactiveList::new(
        LayoutStyle::row().wrap().gap(WORKBENCH_GRID / 2.0),
        move || statuses.get(),
        |status: &Status| format!("{status:?}"),
        |status| {
            tag(TagProps::props()
                .label(Reactive::of(move || status.get().text()))
                .tone(Reactive::of(move || {
                    telar::Tone::from(tone_color(status.get().tone()))
                }))
                .build())
        },
    )?;
    Ok(box_item(row))
}

/// Why a cell failed, under its badges: one line ending in an ellipsis at the cell's edge, so a failed cell stands as tall as its neighbors, with the whole of it in a tooltip and in the panels once the cell is focused.
fn details(statuses: Memo<Vec<Status>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let lines = ReactiveList::new(
        LayoutStyle::column(),
        move || {
            statuses.with(|statuses| {
                statuses
                    .iter()
                    .filter_map(|status| status.detail().map(str::to_string))
                    .collect::<Vec<_>>()
            })
        },
        |detail: &String| detail.clone(),
        |detail| {
            tooltip(
                TooltipProps::props()
                    .text(detail)
                    .children(Children::new(move || {
                        let text = Text::declaring(
                            move || detail.get(),
                            LayoutStyle::new().max_width(CELL_WIDTH),
                            |text| {
                                workbench_muted(workbench_mono(text))
                                    .with_clamp(NonZeroU16::MIN, true)
                            },
                        )?;
                        Ok(vec![box_item(text)])
                    }))
                    .build(),
            )
        },
    )?;
    Ok(box_item(lines))
}

fn tone_color(tone: Tone) -> Color {
    let tokens = use_theme_tokens();
    match tone {
        Tone::Good => tokens.success(),
        Tone::Fair => tokens.warning(),
        Tone::Bad => tokens.error(),
        Tone::Quiet => tokens.muted(),
    }
}

struct Mount {
    checks: RwSignal<Vec<Status>>,
    focused: Memo<bool>,
    viewport: Size,
    scale: f32,
    /// Whether the cell runs the preview's play: see [`Plan::plays_in`](super::plan::Plan::plays_in).
    plays: bool,
    /// The args edited in the Controls panel, set under the cell's own.
    edited: Edited,
}

/// The preview mounted for `cell` as `cargo telar test` mounts it, under the toolbar's settings, its play run and its accessibility checked on the canvas the play leaves, shown through a frame the inspection panels follow while the cell is focused.
fn mounted(
    state: &WorkshopState,
    entry: &PreviewEntry,
    cell: &MatrixCell,
    toolbar: &Toolbar,
    mount: Mount,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let Mount {
        checks,
        focused,
        viewport,
        scale,
        plays,
        edited,
    } = mount;
    let failed = |message: String| {
        checks.update(|checks| checks.insert(0, Status::BuildFailed(message)));
        empty()
    };
    let ctx = match cell.ctx(entry, &edited) {
        Ok(ctx) => ctx,
        Err(error) => return failed(error.to_string()),
    };
    seed(&ctx.globals(), toolbar, cell);
    let play = match Play::mount_with(entry, ctx, viewport) {
        Ok(play) => play,
        Err(error) => return failed(error.message),
    };
    let canvas = Rc::clone(play.canvas());
    canvas.set_scale(scale);
    let held: Rc<RefCell<Option<Play>>> = Rc::default();
    let keeper = Rc::clone(&held);
    run_when_sized(play, move |mut play| {
        checks.set(run_checks(&mut play, plays));
        held.replace(Some(play));
    });
    on_cleanup(move || drop(keeper.take()));
    let frame = SurfaceFrame::sized(Rc::clone(&canvas), LayoutStyle::new().shrink(0.0))?;
    follow_while_focused(state, focused, canvas);
    let inspection = state.inspection();
    let marks = Region::when(
        LayoutStyle::new().absolute_fill(),
        move || focused.get().then_some(()),
        move |()| inspection_marks(InspectionMarksProps::props().inspection(inspection).build()),
    )?;
    let marks =
        Container::new(LayoutStyle::new().absolute_fill(), children![marks])?.input_transparent();
    let stack = Container::column(children![frame, marks])?;
    Ok(box_item(stack))
}

fn run_checks(play: &mut Play, plays: bool) -> Vec<Status> {
    let mut found = Vec::new();
    if play.entry().play.is_some() {
        found.push(match plays.then(|| guarded(|| play.run())) {
            None => Status::PlaySkipped,
            Some(outcome) => match outcome {
                Ok(Ok(())) => Status::PlayPassed,
                Ok(Err(error)) => Status::PlayFailed(error.message),
                Err(panic) => Status::PlayFailed(panic),
            },
        });
    }
    if let Ok(report) = guarded(|| play.check_a11y()) {
        let errors = report.at_least(Severity::Error).count();
        let all = report.violations.len();
        found.push(match (errors, all) {
            (0, 0) => Status::Accessible,
            (0, warnings) => Status::A11yWarnings(warnings),
            (errors, _) => Status::A11yErrors(errors),
        });
    }
    found
}

fn follow_while_focused(
    state: &WorkshopState,
    focused: Memo<bool>,
    canvas: Rc<telar::NestedCanvas>,
) {
    let (inspection, panels) = (state.inspection(), state.panels());
    let following: Rc<RefCell<Option<[RelayoutHook; 2]>>> = Rc::default();
    let held = Rc::clone(&following);
    effect(move || {
        let hooks = focused.get().then(|| {
            [
                inspection.follow(PreviewOnly(Rc::clone(&canvas))),
                panels.follow(CanvasPanels::of(&canvas)),
            ]
        });
        held.replace(hooks);
    });
    on_cleanup(move || drop(following.take()));
}

fn empty() -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
}
