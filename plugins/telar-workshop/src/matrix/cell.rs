//! What a cell of the matrix is made of besides its card: how it came out, the settings it takes, how large it stands, and its preview mounted on a canvas of its own with its play run there.

use std::cell::RefCell;
use std::rc::Rc;

use telar::preview::a11y::Severity;
use telar::preview::snapshot::SnapshotStatus;
use telar::preview::{Globals, MatrixCell, Play, PreviewEntry};
use telar::{
    Color, ColorScheme, Direction, LocaleTag, Memo, ModeId, NestedCanvas, RelayoutHook, RwSignal,
    Size, Tone, effect, on_cleanup, use_theme_tokens,
};
use telar_devtools::{CanvasPanels, WORKBENCH_GRID};

use super::Edited;
use crate::canvas::inspected::PreviewOnly;
use crate::guarded::guarded;
use crate::settings::CanvasSettings;
use crate::settle::run_when_sized;
use crate::state::WorkshopState;
use crate::strings::{
    self, A11Y_ERRORS, A11Y_PASSED, A11Y_WARNINGS, BUILD_FAILED, PLAY_FAILED, PLAY_PASSED,
    PLAY_SKIPPED, SNAPSHOT_DRIFTED, SNAPSHOT_MATCHES,
};

pub(super) const CELL_WIDTH: f32 = 480.0;
const CELL_MAX_HEIGHT: f32 = 360.0;
pub(super) const PAD: f32 = WORKBENCH_GRID;
pub(super) const FOCUSED_RING: f32 = 2.0;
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

impl Status {
    pub(super) fn text(&self) -> String {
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

    pub(super) fn tone(&self) -> Tone {
        let tokens = use_theme_tokens();
        Tone::from(match self {
            Self::PlayPassed | Self::Accessible | Self::SnapshotMatches => tokens.success(),
            Self::A11yWarnings(_) => tokens.warning(),
            Self::PlaySkipped => tokens.muted(),
            Self::BuildFailed(_)
            | Self::PlayFailed(_)
            | Self::A11yErrors(_)
            | Self::SnapshotDrifted => tokens.error(),
        })
    }

    pub(super) fn detail(&self) -> Option<&str> {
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

/// The canvas of the preview mounted for `cell` as `cargo telar test` mounts it, under the `toolbar`'s settings and shrunk for display, its play run where `plays` and its accessibility checked on the canvas the play leaves, which `checks` takes; `None` once `checks` is told why it could not be mounted.
pub(super) fn mounted(
    entry: &PreviewEntry,
    cell: &MatrixCell,
    toolbar: &Toolbar,
    edited: &Edited,
    plays: bool,
    checks: RwSignal<Vec<Status>>,
) -> Option<Rc<NestedCanvas>> {
    let (viewport, scale) = sizing(entry, cell);
    let mounted = cell
        .ctx(entry, edited)
        .map_err(|error| error.to_string())
        .and_then(|ctx| {
            seed(&ctx.globals(), toolbar, cell);
            Play::mount_with(entry, ctx, viewport).map_err(|error| error.message)
        });
    let play = match mounted {
        Ok(play) => play,
        Err(message) => {
            checks.update(|checks| checks.insert(0, Status::BuildFailed(message)));
            return None;
        }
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
    Some(canvas)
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

/// Has the inspection and the panels follow `canvas` while its cell is focused.
pub(super) fn follow_while_focused(
    state: &WorkshopState,
    focused: Memo<bool>,
    canvas: Rc<NestedCanvas>,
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
