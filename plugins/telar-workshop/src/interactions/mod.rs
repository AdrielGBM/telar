//! The interactions panel: the steps the selected preview's play took on the canvas, in order, each with how it went and the frame it left behind. The step picked is shown read-only in place of the live canvas until the panel goes back to live; a replay mounts the canvas afresh and runs the play again, and the play runs as each canvas mounts unless that is turned off.
//!
//! The play drives the canvas the workshop shows, through [`Play::attach`], so the canvas ends where the play left it and the actions panel lists what the preview's callbacks received on the way. It runs on the turn of the loop after the canvas first has a size, once every write before it has settled, so each step sees what the one before it changed.

telar::rsx_modules!();

mod frame;
mod run;

use std::cell::Cell;
use std::rc::Rc;

use telar::preview::{CaughtFailures, Frame, Play, PreviewContext, PreviewEntry};
use telar::{Color, NestedCanvas, RwSignal, Size, batch, on_cleanup, signal, use_theme_tokens};
use telar_components::Mark;
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

pub(crate) use run::{Run, Step, StepStatus, Verdict};

use crate::settle::run_when_sized;
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{
    self, PLAY_FAILED_AT, PLAY_NOT_RUN, PLAY_STEPS_PASSED, SHOWING_STEP, STEP, STEP_FAILED,
    STEP_PASSED, STEP_PENDING,
};

const THUMBNAIL_MAX_WIDTH: f32 = WORKBENCH_GRID * 30.0;

/// The play of the canvas the workshop shows: whether it runs as the canvas mounts, the steps of its last run, and the step the canvas shows in place of the live preview.
///
/// A cheap handle: clones share one state.
#[derive(Clone)]
pub(crate) struct Interactions {
    auto_run: RwSignal<bool>,
    run: RwSignal<Option<Run>>,
    picked: RwSignal<Option<usize>>,
    mounted: RwSignal<Option<&'static str>>,
    replaying: Rc<Cell<bool>>,
    mounts: Rc<Cell<u64>>,
}

/// The step the canvas shows in place of the live preview, and what the bar over it says.
#[derive(Clone)]
pub(crate) struct Shown {
    pub(crate) index: usize,
    pub(crate) total: usize,
    pub(crate) step: Step,
    pub(crate) frame: Frame,
}

impl Interactions {
    /// `auto_run` is whether a play runs as its canvas mounts: kept by the caller, since it outlives a run of the workshop.
    pub(crate) fn new(auto_run: RwSignal<bool>) -> Self {
        Self {
            auto_run,
            run: signal(None),
            picked: signal(None),
            mounted: signal(None),
            replaying: Rc::default(),
            mounts: Rc::default(),
        }
    }

    pub(crate) fn auto_run(&self) -> RwSignal<bool> {
        self.auto_run
    }

    /// The last run of the play of the preview the canvas shows, or its steps waiting to run again on a canvas mounted since. `None` before the preview's play first runs.
    pub(crate) fn run(&self) -> Option<Run> {
        self.run.get()
    }

    /// The preview the canvas shows, by id, while one is mounted there.
    pub(crate) fn mounted(&self) -> Option<&'static str> {
        self.mounted.get()
    }

    /// The step, by index, whose frame the canvas shows in place of the live preview.
    pub(crate) fn picked(&self) -> Option<usize> {
        self.picked.get()
    }

    /// Shows the frame step `index` left in place of the live preview; a step with no frame, or no step, goes back to live.
    pub(crate) fn pick(&self, index: Option<usize>) {
        let framed = index.filter(|&index| {
            self.run.with(|run| {
                run.as_ref()
                    .and_then(|run| run.steps.get(index))
                    .is_some_and(|step| step.frame.is_some())
            })
        });
        self.picked.set_if_changed(framed);
    }

    pub(crate) fn back_to_live(&self) {
        self.picked.set_if_changed(None);
    }

    /// The picked step, while the canvas shows its frame.
    pub(crate) fn shown(&self) -> Option<Shown> {
        let index = self.picked.get()?;
        self.run.with(|run| {
            let run = run.as_ref()?;
            let step = run.steps.get(index)?;
            Some(Shown {
                index,
                total: run.steps.len(),
                frame: step.frame.clone()?,
                step: step.clone(),
            })
        })
    }

    /// Which step the canvas shows, as a key that changes when the step or its run does.
    pub(crate) fn shown_key(&self) -> Option<(u64, usize)> {
        let index = self.picked.get()?;
        self.run
            .with(|run| run.as_ref().map(|run| (run.mount, index)))
    }

    /// Notes a canvas mounted for `entry`, and answers which mount it is: the steps of its play's last run wait to run again, and no step is picked.
    fn mounted_now(&self, entry: &'static str) -> u64 {
        let mount = self.mounts.get().wrapping_add(1);
        self.mounts.set(mount);
        batch(|| {
            self.mounted.set(Some(entry));
            self.picked.set_if_changed(None);
            self.run.update(|run| {
                *run = run
                    .take()
                    .filter(|run| run.entry == entry)
                    .map(|run| run.pending(mount));
            });
        });
        mount
    }

    fn unmounted(&self, mount: u64) {
        if self.mounts.get() == mount {
            batch(|| {
                self.mounted.set(None);
                self.picked.set_if_changed(None);
            });
        }
    }

    /// Keeps what `play` came to, unless its canvas has been replaced since.
    fn record(&self, mount: u64, mut play: Play) {
        if self.mounts.get() != mount {
            return;
        }
        let run = Run::of(mount, &mut play);
        batch(|| {
            self.picked.set_if_changed(None);
            self.run.set(Some(run));
        });
    }
}

/// Mounts the selected preview afresh on the canvas and runs its play there, whether or not plays run as their canvas mounts.
pub(crate) fn replay(state: &WorkshopState) {
    state.interactions().replaying.set(true);
    batch(|| {
        state.view().set_if_changed(ViewMode::Canvas);
        state.remount();
    });
}

/// Hands the canvas just mounted for `entry` against `ctx` to its play, which runs there once the canvas has a size if plays run as their canvas mounts or a replay asked for it. `failures` is what the canvas's error boundary records into.
pub(crate) fn drive(
    state: &WorkshopState,
    entry: &PreviewEntry,
    ctx: PreviewContext,
    canvas: &Rc<NestedCanvas>,
    failures: CaughtFailures,
) {
    let interactions = state.interactions().clone();
    let mount = interactions.mounted_now(entry.id);
    let replaying = interactions.replaying.replace(false);
    let ending = interactions.clone();
    on_cleanup(move || ending.unmounted(mount));
    if entry.play.is_none() || !(replaying || interactions.auto_run.peek()) {
        return;
    }
    let play = Play::attach(entry, ctx, Rc::clone(canvas), failures);
    run_when_sized(play, move |play| interactions.record(mount, play));
}

/// What the panel shows for the selected preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Panel {
    NothingSelected,
    NoPlay,
    NeedsCanvas,
    NotRun,
    /// The steps of the run on the canvas mounted as this.
    Steps(u64),
}

fn panel(state: &WorkshopState) -> Panel {
    let Some(entry) = state.selected() else {
        return Panel::NothingSelected;
    };
    if entry.play.is_none() {
        return Panel::NoPlay;
    }
    let interactions = state.interactions();
    if interactions.mounted() != Some(entry.id) {
        return Panel::NeedsCanvas;
    }
    match interactions.run().filter(|run| run.entry == entry.id) {
        Some(run) => Panel::Steps(run.mount),
        None => Panel::NotRun,
    }
}

/// How the play of the selected preview went on the canvas, for the panel's tab: how many steps it took and its verdict; `None` until it has run there.
pub(crate) fn outcome(state: &WorkshopState) -> Option<(usize, Verdict)> {
    let Panel::Steps(_) = panel(state) else {
        return None;
    };
    let run = state.interactions().run().filter(|run| run.ran)?;
    Some((run.steps.len(), run.verdict()))
}

fn verdict_text(run: &Run) -> String {
    match run.verdict() {
        Verdict::NotRun => strings::text(PLAY_NOT_RUN),
        Verdict::Passed => strings::text_with(PLAY_STEPS_PASSED, &run.steps.len().to_string()),
        Verdict::Failed(index) => strings::text_with_values(
            PLAY_FAILED_AT,
            &[
                ("step", &(index + 1).to_string()),
                ("total", &run.steps.len().to_string()),
            ],
        ),
    }
}

pub(crate) fn verdict_color(verdict: Verdict) -> Color {
    let tokens = use_theme_tokens();
    match verdict {
        Verdict::NotRun => use_workbench_tokens().text_muted,
        Verdict::Passed => tokens.success(),
        Verdict::Failed(_) => tokens.error(),
    }
}

fn mark_of(status: &StepStatus) -> Mark {
    match status {
        StepStatus::Pending => Mark::Ring,
        StepStatus::Passed => Mark::Check,
        StepStatus::Failed(_) => Mark::Close,
    }
}

fn status_color(status: &StepStatus) -> Color {
    let tokens = use_theme_tokens();
    match status {
        StepStatus::Pending => use_workbench_tokens().text_muted,
        StepStatus::Passed => tokens.success(),
        StepStatus::Failed(_) => tokens.error(),
    }
}

/// What a reader is told of step `index`: its number, what it did and how that went.
fn step_label(index: usize, step: &Step) -> impl Fn() -> String + Clone + 'static {
    let (action, status) = (step.action.clone(), step.status.clone());
    move || {
        let status = match &status {
            StepStatus::Pending => strings::text(STEP_PENDING),
            StepStatus::Passed => strings::text(STEP_PASSED),
            StepStatus::Failed(_) => strings::text(STEP_FAILED),
        };
        strings::text_with_values(
            STEP,
            &[
                ("step", &(index + 1).to_string()),
                ("action", &action),
                ("status", &status),
            ],
        )
    }
}

/// What the bar over a step's frame says: which step of how many, and what it did.
fn showing_step(shown: &Shown) -> String {
    strings::text_with_values(
        SHOWING_STEP,
        &[
            ("step", &(shown.index + 1).to_string()),
            ("total", &shown.total.to_string()),
            ("action", &shown.step.action),
        ],
    )
}

/// How wide a frame `size` large stands `height` tall: no wider than its own proportions ask for, and no wider than a thumbnail is let be.
fn thumbnail_width(size: Size, height: f32) -> f32 {
    match size.height > 0.0 {
        true => (height * size.width / size.height).min(THUMBNAIL_MAX_WIDTH),
        false => height,
    }
}

#[cfg(test)]
#[path = "interactions.test.rs"]
mod tests;
