//! Play functions: scripted interactions against a mounted preview, each step logged with the frame it left behind.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use reactive_core::{OwnerId, dispose_owner, owner_scope};
use ui_core::Reveal;

use crate::{
    AccessNode, AccessOrigin, BuildFailure, Color, Direction, Event, EventResult, IntoDestination,
    Key, LayoutError, LayoutItem, LayoutStyle, ModifiersState, NamedKey, NestedCanvas, PressCount,
    Size, Text, TextStyle, Toggled, Value, focus, motion, testing,
};

use super::a11y::{self, Severity};
use super::actions::written_address;
use super::host::{Args, mount_preview};
use super::{ActionLog, Frame, PreviewContext, PreviewEntry, Query};

/// A mounted preview a play drives: what [`PreviewEntry::play`] is handed, and what a host or a test mounts to run it.
///
/// The preview is mounted the way a workshop canvas mounts it — on a surface of its own, inside an error boundary, on its page — so its focus, overlays and environment are its own and a play sees what a person would. Each action finds its target in the accessibility snapshot, as a reader would, dispatches what a person's input would, and [settles](Self::settle) before it returns. One made with the pointer or a finger reaches its target as a hand would: it scrolls it into view first, in every scroll it sits in, aims at the middle of what of it is shown, and fails where nothing scrolls it onto the canvas or something else lies over it. Background work started on the canvas is held until the play [finishes it](Self::finish_tasks), so a play sees the state the work leaves while it runs, then the state it leaves once done, at the same steps on every target. Each action and assertion is logged as a [`PlayStep`] with the [`Frame`] it left behind.
///
/// ```ignore
/// preview!(button: ButtonProps, "Counting presses", |p| counting_button(p))
///     .play(|canvas| {
///         canvas.click(by_role(Role::Button).named("Pressed 0 times"))?;
///         canvas.expect_text("Pressed 1 times")?;
///         canvas.expect_action("on_press", 1)
///     })
/// ```
pub struct Play {
    entry: PreviewEntry,
    ctx: PreviewContext,
    canvas: Option<Rc<NestedCanvas>>,
    failures: CaughtFailures,
    steps: Vec<PlayStep>,
    owner: Option<OwnerId>,
    replaying: Option<usize>,
}

/// What the error boundary of a canvas a [`Play`] drives caught, so the play fails the step that broke the build. A host that mounts the preview its own way records each failure its boundary reports here, and hands the same handle to [`Play::attach`].
#[derive(Clone, Debug, Default)]
pub struct CaughtFailures(Rc<RefCell<Vec<String>>>);

impl CaughtFailures {
    /// Remembers `failure`, to fail the step that is running when the play next reads what was caught.
    pub fn record(&self, failure: &BuildFailure) {
        self.0.borrow_mut().push(failure.to_string());
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.borrow_mut())
    }
}

/// One thing a play did or asserted, how it went, and the canvas as it left it.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct PlayStep {
    /// What was done, as a panel lists it: `click button "Save"`.
    pub action: String,
    /// Whether the step succeeded, or why it failed.
    pub outcome: PlayResult,
    /// The canvas as the step left it.
    pub frame: Frame,
}

/// Why a play function stopped.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayError {
    /// What went wrong.
    pub message: String,
}

impl PlayError {
    /// An error that says `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for PlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PlayError {}

/// How a play, or one step of it, ended.
pub type PlayResult = Result<(), PlayError>;

/// A preview's play: the fn that scripts interactions against it.
pub type PlayFn = fn(&mut Play) -> PlayResult;

/// The most passes [`Play::settle`] takes for the animations a step started to reach their ends: one finishing can start the next.
const SETTLE_ROUNDS: usize = 32;

/// The most rounds [`Play::finish_tasks`] runs a canvas's background work for, each round running what the round before handed back: work that keeps starting more never finishes.
pub const TASK_ROUNDS: usize = 32;

/// How far a value read may stray from the one a play expects: values a widget keeps in `f32` reach a reader widened to `f64`.
const VALUE_TOLERANCE: f64 = 1e-4;

/// What [`Play::expect_value`] expects a control to read: a number, as a slider or a spin button holds, or text, as a select says the choice it holds.
#[derive(Clone, Debug, PartialEq)]
pub enum ExpectedValue {
    /// A number, read within a hair of it.
    Number(f64),
    /// Text, read exactly.
    Text(String),
}

impl From<f64> for ExpectedValue {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl From<&str> for ExpectedValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_string())
    }
}

impl fmt::Display for ExpectedValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(f, "{number}"),
            Self::Text(text) => write!(f, "{text:?}"),
        }
    }
}

/// The fewest moves [`Play::drag`] and [`Play::fling`] make on their way: enough that a widget tracking the pointer sees it travel past a drag threshold rather than jump.
const DRAG_STEPS: u32 = 8;

/// How fast [`Play::drag`] moves the pointer, in logical px a second: a hand placing something, slower than any theme's speed for throwing a panel on.
pub const DRAG_SPEED: f32 = 250.0;

/// How fast [`Play::fling`] moves the pointer, in logical px a second: a hand throwing something, faster than any theme's speed for throwing a panel on.
pub const FLING_SPEED: f32 = 2500.0;

/// The longest a stroke waits between two moves: a frame, as a pointer reports a moving hand.
const STROKE_FRAME: Duration = Duration::from_millis(16);

impl Play {
    /// The canvas size a preview that declares none, by a viewport or a surface, is mounted at.
    pub const DEFAULT_VIEWPORT: Size = Size::new(800.0, 600.0);

    /// Mounts `entry` with its args at their defaults, held in memory only, so a play starts from the same canvas whatever ran before it; at the size its [`canvas_env`](PreviewEntry::canvas_env) declares, or [`DEFAULT_VIEWPORT`](Self::DEFAULT_VIEWPORT).
    pub fn mount(entry: &PreviewEntry) -> Result<Self, PlayError> {
        Self::mount_in_owner(entry, Self::DEFAULT_VIEWPORT, || {
            PreviewContext::for_entry_with(entry, Args::in_memory_for(entry))
                .map_err(|error| PlayError::new(error.to_string()))
        })
    }

    /// Mounts `entry` against `ctx`, sharing its args, action log and globals with whoever made it — a workshop running a play on the canvas its controls set. `viewport` is the size while the globals name none.
    pub fn mount_with(
        entry: &PreviewEntry,
        ctx: PreviewContext,
        viewport: Size,
    ) -> Result<Self, PlayError> {
        Self::mount_in_owner(entry, viewport, || Ok(ctx))
    }

    /// Drives `canvas`, on which a host already mounted `entry` against `ctx` its own way — a workshop canvas, with its own card for a build that fails — rather than mounting one; the host's failure handler records into `failures`.
    ///
    /// The canvas is left as it is, neither resized nor settled, so a host runs the play once the canvas has the size it shows it at. A failure recorded before [`run`](Self::run) fails the run.
    pub fn attach(
        entry: &PreviewEntry,
        ctx: PreviewContext,
        canvas: Rc<NestedCanvas>,
        failures: CaughtFailures,
    ) -> Self {
        reactive_core::hold_tasks(canvas.surface().handle());
        Self {
            entry: *entry,
            ctx,
            canvas: Some(canvas),
            failures,
            steps: Vec::new(),
            owner: None,
            replaying: None,
        }
    }

    fn mount_in_owner(
        entry: &PreviewEntry,
        viewport: Size,
        ctx: impl FnOnce() -> Result<PreviewContext, PlayError>,
    ) -> Result<Self, PlayError> {
        crate::backend::init_default_text_metrics();
        let scope = owner_scope();
        let owner = scope.id();
        let ctx = match ctx() {
            Ok(ctx) => ctx,
            Err(error) => {
                drop(scope);
                dispose_owner(owner);
                return Err(error);
            }
        };
        let failures = CaughtFailures::default();
        let canvas = canvas(entry, &ctx, viewport, &failures);
        drop(scope);
        let mut play = Self {
            entry: *entry,
            ctx,
            canvas: None,
            failures,
            steps: Vec::new(),
            owner: Some(owner),
            replaying: None,
        };
        play.canvas = Some(canvas?);
        play.settle_now();
        play.built()?;
        Ok(play)
    }

    /// Runs the entry's play function, if it has one, against this canvas.
    ///
    /// An error the function returns without a step having failed — a check of its own — is logged as a last step, so the log always ends on why the play stopped.
    pub fn run(&mut self) -> PlayResult {
        let Some(play) = self.entry.play else {
            return Ok(());
        };
        let args = self.ctx.args().clone();
        let outcome = args.driven(|| self.built().and_then(|()| play(self)));
        if let Err(error) = &outcome
            && self
                .steps
                .last()
                .is_none_or(|step| step.outcome.as_ref().err() != Some(error))
        {
            let frame = self.frame();
            self.steps.push(PlayStep {
                action: String::from("play"),
                outcome: outcome.clone(),
                frame,
            });
        }
        outcome
    }

    /// The preview being played.
    pub fn entry(&self) -> &PreviewEntry {
        &self.entry
    }

    /// The canvas's args, action log and globals.
    pub fn ctx(&self) -> &PreviewContext {
        &self.ctx
    }

    /// The log the preview's callbacks record their calls in.
    pub fn actions(&self) -> ActionLog {
        self.ctx.actions()
    }

    /// The surface the preview is mounted on, for a host that shows or inspects it.
    pub fn canvas(&self) -> &Rc<NestedCanvas> {
        self.canvas
            .as_ref()
            .expect("a play holds its canvas until it drops")
    }

    /// What `read` returns on the canvas, with its locale, direction and theme in force rather than the host's: how a play names a component's own words in the language the cell shows them, `canvas.within(|| strings::text(strings::CLOSE))`.
    pub fn within<R>(&self, read: impl FnOnce() -> R) -> R {
        self.canvas().with_entered(read)
    }

    /// The way the canvas reads: the direction the preview asked for, or the one its host shows it in. What a play reads to press, drag or expect along a line as a reader of either direction meets it.
    pub fn direction(&self) -> Direction {
        self.within(crate::peek_direction)
    }

    /// The arrow keys that move along a line of the canvas toward its end and back toward its start, as the canvas reads: Right and Left, the other way round right to left. What a play presses to walk tabs, a slider, a submenu or a tree as a reader does, whichever way the canvas is shown.
    pub fn line_arrows(&self) -> (NamedKey, NamedKey) {
        match self.direction().is_rtl() {
            false => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
            true => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        }
    }

    /// Every step so far, oldest first.
    pub fn steps(&self) -> &[PlayStep] {
        &self.steps
    }

    /// Every step so far, handed over.
    pub fn into_steps(mut self) -> Vec<PlayStep> {
        std::mem::take(&mut self.steps)
    }

    /// The canvas as it is now.
    pub fn frame(&self) -> Frame {
        Frame::capture(self.canvas())
    }

    /// What a reader is told about the canvas now, in reading order.
    pub fn snapshot(&self) -> Vec<AccessNode> {
        self.canvas().access_snapshot()
    }

    /// The node `query` matches, or why there is not exactly one.
    pub fn find(&self, query: &Query) -> Result<AccessNode, PlayError> {
        let snapshot = self.snapshot();
        match query.find_all(&snapshot).as_slice() {
            [node] => Ok((*node).clone()),
            [] => Err(none_found(query, &snapshot)),
            many => Err(PlayError::new(format!(
                "{query} matches {} nodes; narrow it with `named`, `containing` or `nth`",
                many.len()
            ))),
        }
    }

    /// Every node `query` matches, in reading order.
    pub fn find_all(&self, query: &Query) -> Vec<AccessNode> {
        let snapshot = self.snapshot();
        query.find_all(&snapshot).into_iter().cloned().collect()
    }

    /// The [`a11y::check`] findings for the canvas now, and the [`a11y::check_focus`] findings as the keyboard reaches each of its stops, without the rules the entry ignores.
    ///
    /// The stops are walked on a copy of the preview mounted with the same args, environment and size, and its play run again if this one has taken steps, so a handler that runs as focus arrives (a cursor seeded on focus) leaves this canvas as it was. The replay stops where this canvas stands: a check the play makes inside it audits nothing, and the one that asked for the copy ends it, so a play that checks itself does not recurse.
    ///
    /// # Panics
    ///
    /// When the copy cannot be mounted, which a preview that built once builds again.
    pub fn check_a11y(&self) -> a11y::Report {
        if self.replaying.is_some() {
            return a11y::Report::default();
        }
        let frame = self.frame();
        let snapshot = frame
            .access
            .as_ref()
            .map(|access| access.snapshot.as_slice())
            .unwrap_or_default();
        a11y::check(&frame, snapshot)
            .and(self.throwaway_copy().check_focus())
            .ignoring(self.entry.a11y_ignore)
    }

    fn throwaway_copy(&self) -> Play {
        let mut copy = Self::mount_in_owner(&self.entry, self.canvas().size(), || {
            self.ctx
                .detached(&self.entry)
                .map_err(|error| PlayError::new(error.to_string()))
        })
        .unwrap_or_else(|error| panic!("the preview did not mount again to be checked: {error}"));
        if !self.steps.is_empty() {
            copy.replaying = Some(self.steps.len());
            let _ = copy.run();
        }
        copy
    }

    /// Walks the stops one at a time, each read where the keyboard brings it into view, beside the same view with nothing focused. What a reader is told about the canvas is read once, before the walk: each stop then reads only where its own box and its cursor's stand now, so a canvas of thousands of stops costs each its own frames rather than a snapshot of the whole canvas.
    fn check_focus(&self) -> a11y::Report {
        let canvas = self.canvas();
        // The walk is the reader's keyboard, whose first key ends an arrival at an anchor as a real one does; left running, the arrival would pull each stop the walk brings into view back out of it.
        canvas.with_entered(ui_core::reader_moved);
        let order = canvas.with_entered(focus::tab_order);
        canvas.with_entered(focus::clear);
        self.settle_now();
        let snapshot = self.snapshot();
        let told: HashMap<platform_core::AccessId, usize> = snapshot
            .iter()
            .enumerate()
            .filter_map(|(at, node)| Some((node.id?, at)))
            .collect();
        let at = |id: focus::FocusId| told.get(&platform_core::AccessId::own(id)).copied();
        let placed = |id: focus::FocusId| {
            let mut node = snapshot[at(id)?].clone();
            let (rect, drawn_as) = canvas
                .with_entered(|| (ui_core::accessibility::control_rect(id), focus::node_of(id)));
            node.rect = rect?;
            Some(a11y::DrawnNode {
                node,
                drawn_as: drawn_as?,
            })
        };
        let among = |item: focus::FocusId, stop: focus::FocusId| {
            let stop = at(stop);
            std::iter::successors(at(item), |&node| snapshot[node].parent)
                .any(|node| Some(node) == stop)
        };
        let mut report = a11y::Report::default();
        for stop in order {
            canvas.with_entered(|| focus::request(stop.id));
            self.settle_now();
            let focused = Frame::drawn(canvas);
            let (holder, rests_on) = canvas.with_entered(|| {
                let holder = focus::current();
                (holder, holder.and_then(focus::active_descendant_state))
            });
            let node = holder.and_then(placed);
            // A control pointing into a list beside it, as a field over its suggestions, wears the ring itself, so only a cursor among the stop's own items is where the keyboard shows.
            let cursor = rests_on
                .filter(|&item| holder.is_some_and(|holder| among(item, holder)))
                .and_then(placed);
            canvas.with_entered(focus::clear);
            self.settle_now();
            let Some(mut held) = node else {
                continue;
            };
            held.node.focused = true;
            held.node.active_descendant = rests_on.and_then(at).and_then(|item| snapshot[item].id);
            let stop = a11y::FocusedStop {
                stop: held,
                cursor,
                focused,
                unfocused: Frame::drawn(canvas),
            };
            report = report.and(a11y::check_focus(&stop));
        }
        report
    }

    /// Moves the pointer onto the node `query` matches, presses and releases it there.
    pub fn click(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim_enabled(&query).map(|at| {
            self.press_at(at, PressCount::ONE);
            self.settle_now();
        });
        self.step(format!("click {query}"), outcome)
    }

    /// Clicks the node `query` matches twice, the second press counted as the second of a run, as a double click is: what activates a row or maximizes a window. Every press a play makes carries its own count, so the second makes a double press however long the play takes between them, and a [`click`](Self::click) after a click is never one.
    pub fn double_click(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim_enabled(&query).map(|at| {
            self.press_at(at, PressCount::ONE);
            self.settle_now();
            self.press_at(at, PressCount::TWO);
            self.settle_now();
        });
        self.step(format!("double click {query}"), outcome)
    }

    /// Moves the pointer onto the node `query` matches, presses and releases the secondary button there: what asks for a context menu.
    pub fn secondary_click(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim(&query, testing::moved).map(|(x, y)| {
            for event in testing::secondary_click(x, y) {
                self.dispatch(&event);
            }
            self.settle_now();
        });
        self.step(format!("secondary click {query}"), outcome)
    }

    /// Lands a finger on the node `query` matches, holds it still for the canvas theme's `motion_long_press` on the canvas's clock, and lifts it: what asks for a context menu on touch. What the long press opens is open when the step returns, and the lift activates nothing under the finger.
    pub fn long_press(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim(&query, testing::finger_moved).map(|(x, y)| {
            let canvas = self.canvas();
            let held = canvas.with_entered(|| crate::use_theme_tokens().motion_long_press());
            self.dispatch(&testing::finger_press(x, y));
            self.settle_now();
            reactive_core::advance_surface_clock(canvas.surface().handle(), held);
            reactive_core::fire_timers();
            self.settle_now();
            self.dispatch(&testing::finger_release(x, y));
            self.settle_now();
        });
        self.step(format!("long press {query}"), outcome)
    }

    /// Presses and releases the pointer on the canvas beside the node `query` matches, in the widest room left around it, as a person taps outside a panel to put it away. What lies there is not looked for: behind a modal layer a reader finds nothing.
    pub fn click_outside(&mut self, query: Query) -> PlayResult {
        let size = self.canvas().size();
        let outcome = self
            .in_view(&query)
            .and_then(|shown| {
                room_outside(shown, size).ok_or_else(|| {
                    PlayError::new(format!("{query} leaves no room outside it on the canvas"))
                })
            })
            .map(|room| {
                self.press_at(testing::center(room), PressCount::ONE);
                self.settle_now();
            });
        self.step(format!("click outside {query}"), outcome)
    }

    /// Moves the pointer onto the node `query` matches.
    pub fn hover(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim(&query, testing::moved).map(|_| self.settle_now());
        self.step(format!("hover {query}"), outcome)
    }

    /// Moves the pointer from the middle of the node `from` matches in a straight line toward the middle of the one `toward` matches, at [`DRAG_SPEED`], and stops on the one `on` matches, midway along the stretch of the line over it: a hand heading from a menu's row into its submenu, crossing the rows between, so whatever reads where the pointer is heading sees it on its way. `on` is `toward` itself for a pointer that arrives. The canvas's clock moves with the hand, as in a [`drag`](Self::drag); a wait the move brings due runs at the next [`advance`](Self::advance). Fails where the line never crosses `on`.
    pub fn hover_toward(&mut self, from: Query, toward: Query, on: Query) -> PlayResult {
        let outcome = self.heading(&from, &toward, &on).map(|(start, stop)| {
            self.glide(start, stop, DRAG_SPEED);
            self.settle_now();
        });
        self.step(
            format!("hover from {from} toward {toward}, stopping on {on}"),
            outcome,
        )
    }

    /// Where [`hover_toward`](Self::hover_toward) starts and stops, with the pointer moved to where it starts.
    fn heading(
        &self,
        from: &Query,
        toward: &Query,
        on: &Query,
    ) -> Result<((f64, f64), (f64, f64)), PlayError> {
        for query in [toward, on] {
            self.in_view(query)?;
        }
        let start = self.aim(from, testing::moved)?;
        let end = testing::center(self.in_view(toward)?);
        let along = crossed(start, end, self.in_view(on)?).ok_or_else(|| {
            PlayError::new(format!(
                "the line from {from} toward {toward} never crosses {on}"
            ))
        })?;
        let stop = (
            start.0 + (end.0 - start.0) * along,
            start.1 + (end.1 - start.1) * along,
        );
        Ok((start, stop))
    }

    /// Takes the play's pointer off the canvas, as a hand moving away would, so whatever it left hovered settles back. Not a step: a canvas a person goes on to use after the play shows no hover but theirs, while a snapshot keeps the canvas as the play left it and never calls this.
    pub fn let_go(&mut self) {
        self.dispatch(&Event::CursorLeft);
        self.settle_now();
    }

    /// Presses on the node `query` matches, moves the pointer `dx`, `dy` logical px away in even steps at [`DRAG_SPEED`], and releases it there, as a person drags a thumb, a divider or a row: deliberately, so what is dragged lands where it was let go rather than being thrown on. The canvas's clock moves with the hand, so what times a gesture reads that pace; a wait it brings due runs at the next [`advance`](Self::advance).
    pub fn drag(&mut self, query: Query, dx: f32, dy: f32) -> PlayResult {
        let outcome = self
            .aim_enabled(&query)
            .map(|at| self.stroke(at, (dx, dy), DRAG_SPEED));
        self.step(format!("drag {query} by ({dx}, {dy})"), outcome)
    }

    /// [`drag`](Self::drag) at [`FLING_SPEED`], as a person throws a panel or a list: what is thrown carries on past where it was let go.
    pub fn fling(&mut self, query: Query, dx: f32, dy: f32) -> PlayResult {
        let outcome = self
            .aim_enabled(&query)
            .map(|at| self.stroke(at, (dx, dy), FLING_SPEED));
        self.step(format!("fling {query} by ({dx}, {dy})"), outcome)
    }

    /// A press where the pointer is, at `(x, y)`, a move `by` away at `speed` logical px a second, a frame of the canvas's clock or less between moves, and a release there.
    fn stroke(&self, (x, y): (f64, f64), by: (f32, f32), speed: f32) {
        let (dx, dy) = (f64::from(by.0), f64::from(by.1));
        self.dispatch(&testing::counted_press(x, y, PressCount::ONE));
        self.glide((x, y), (x + dx, y + dy), speed);
        self.dispatch(&testing::release(x + dx, y + dy));
        self.settle_now();
    }

    /// Moves the pointer from `from` to `to` in even steps at `speed` logical px a second, a frame of the canvas's clock or less between moves.
    fn glide(&self, from: (f64, f64), to: (f64, f64), speed: f32) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let (length, speed) = (dx.hypot(dy), f64::from(speed));
        let steps = ((length / (speed * STROKE_FRAME.as_secs_f64())).ceil() as u32).max(DRAG_STEPS);
        let each = Duration::from_secs_f64(length / speed / f64::from(steps));
        let surface = self.canvas().surface().handle();
        for step in 1..=steps {
            reactive_core::advance_surface_clock(surface, each);
            let along = f64::from(step) / f64::from(steps);
            self.dispatch(&testing::moved(from.0 + dx * along, from.1 + dy * along));
        }
    }

    /// Clicks the node `query` matches, then types `text` into it a key at a time.
    pub fn type_text(&mut self, query: Query, text: &str) -> PlayResult {
        let outcome = self.aim_enabled(&query).map(|at| {
            self.press_at(at, PressCount::ONE);
            for c in text.chars() {
                self.key(Key::Char(c), ModifiersState::default());
            }
            self.settle_now();
        });
        self.step(format!("type {text:?} into {query}"), outcome)
    }

    /// Presses and releases `key` wherever the keyboard is.
    pub fn press(&mut self, key: Key) -> PlayResult {
        self.key(key.clone(), ModifiersState::default());
        self.settle_now();
        self.step(format!("press {}", key_name(&key)), Ok(()))
    }

    /// Presses and releases `key` wherever the keyboard is, with the modifiers `held` names held through it, as a [`Chord`](crate::Chord) writes them and in the convention in force: `"Shift"` with an arrow extends a selection, `"Mod"` with a letter is Ctrl or Command with it.
    pub fn press_with(&mut self, key: Key, held: &str) -> PlayResult {
        let outcome = self.modifiers(held).map(|modifiers| {
            self.holding(modifiers, || self.key(key.clone(), modifiers));
            self.settle_now();
        });
        self.step(format!("press {held}+{}", key_name(&key)), outcome)
    }

    /// [`click`](Self::click) with the modifiers `held` names held through the press, as [`press_with`](Self::press_with) reads them: `"Mod"` adds a row to a selection, `"Shift"` chooses the run of rows up to it.
    pub fn click_with(&mut self, query: Query, held: &str) -> PlayResult {
        let outcome = self.modifiers(held).and_then(|modifiers| {
            let at = self.aim_enabled(&query)?;
            self.holding(modifiers, || self.press_at(at, PressCount::ONE));
            self.settle_now();
            Ok(())
        });
        self.step(format!("click {query} holding {held}"), outcome)
    }

    /// Moves focus forward a stop, as Tab does.
    ///
    /// Fails where it steps past the canvas's last focusable: what Tab reaches then is the host's, the workshop's chrome or nothing at all, so a play that went on from there would pass in one host and fail in another.
    pub fn tab(&mut self) -> PlayResult {
        let outcome = match self.tab_toward(false) {
            true => Err(left_the_canvas("tab", "last", "`tab_back`")),
            false => Ok(()),
        };
        self.step(String::from("tab"), outcome)
    }

    /// Moves focus back a stop, as Shift+Tab does.
    ///
    /// Fails where it steps back past the canvas's first focusable, as [`tab`](Self::tab) does past the last.
    pub fn tab_back(&mut self) -> PlayResult {
        let outcome = match self.tab_toward(true) {
            true => Err(left_the_canvas("shift+tab", "first", "`tab`")),
            false => Ok(()),
        };
        self.step(String::from("shift+tab"), outcome)
    }

    /// Runs what the last input left pending — animations, layout — to its end. Every action settles before it returns; this is for what a play changes by other means, such as an arg. Background work is [`finish_tasks`](Self::finish_tasks)'s.
    pub fn settle(&mut self) -> PlayResult {
        self.settle_now();
        self.step(String::from("settle"), Ok(()))
    }

    /// Lets `by` pass on the canvas's clock, runs every [`run_after`](crate::run_after) that came due — a notice that puts itself away, a tooltip that opens once the pointer rests — and settles what they changed, without the play waiting it out. Nothing else a play does fires a timer, so one fires where the play says. Only the waits scheduled on this canvas move, so a copy a check replays the play on leaves this one's where they were.
    pub fn advance(&mut self, by: Duration) -> PlayResult {
        reactive_core::advance_surface_clock(self.canvas().surface().handle(), by);
        reactive_core::fire_timers();
        self.settle_now();
        self.step(format!("advance {by:?}"), Ok(()))
    }

    /// Runs the background work this canvas started, [`spawn_task`](crate::spawn_task), [`spawn_stream`](crate::spawn_stream) and [`spawn_future`](crate::spawn_future), to its end, here and in the order it was started, then what it hands back, and settles what that changes: the rows a request fills, the children a tree loads as a branch opens. Work what comes back starts in turn is run as well. A canvas a play drives holds its work until this, on every target, so the step is the same on the desktop and on the web. It fails where the work keeps starting more for [`TASK_ROUNDS`] rounds; a stream's work runs to its end here, so a stream that never ends never lets the step return. A future gets as far as it can without the clock: one that waits for a time goes on at the next of these after an [`advance`](Self::advance).
    pub fn finish_tasks(&mut self) -> PlayResult {
        let surface = self.canvas().surface().handle();
        let mut rounds = 0;
        let outcome = loop {
            let ran = reactive_core::run_held_tasks(surface);
            reactive_core::drain_tasks();
            self.settle_now();
            if !ran {
                break Ok(());
            }
            rounds += 1;
            if rounds == TASK_ROUNDS {
                break Err(PlayError::new(format!(
                    "the canvas's background work kept starting more after {TASK_ROUNDS} rounds"
                )));
            }
        };
        self.step(String::from("finish tasks"), outcome)
    }

    /// That `query` matches something.
    pub fn expect(&mut self, query: Query) -> PlayResult {
        let outcome = self.find_some(&query);
        self.step(format!("expect {query}"), outcome)
    }

    /// That `query` matches nothing.
    pub fn expect_absent(&mut self, query: Query) -> PlayResult {
        let found = self.find_all(&query).len();
        let outcome = match found {
            0 => Ok(()),
            n => Err(PlayError::new(format!("expected no {query}, found {n}"))),
        };
        self.step(format!("expect no {query}"), outcome)
    }

    /// That the canvas draws `text`, as a part of one string it draws.
    pub fn expect_text(&mut self, text: &str) -> PlayResult {
        let frame = self.frame();
        let outcome = if frame.texts().any(|drawn| drawn.contains(text)) {
            Ok(())
        } else {
            Err(PlayError::new(format!(
                "expected the text {text:?}; the canvas draws {:?}",
                frame.texts().collect::<Vec<_>>()
            )))
        };
        self.step(format!("expect text {text:?}"), outcome)
    }

    /// That the canvas draws `text` nowhere.
    pub fn expect_no_text(&mut self, text: &str) -> PlayResult {
        let frame = self.frame();
        let outcome = match frame.texts().find(|drawn| drawn.contains(text)) {
            None => Ok(()),
            Some(drawn) => Err(PlayError::new(format!(
                "expected no text {text:?}, but the canvas draws {drawn:?}"
            ))),
        };
        self.step(format!("expect no text {text:?}"), outcome)
    }

    /// That the node `query` matches holds focus.
    pub fn expect_focused(&mut self, query: Query) -> PlayResult {
        let outcome = self.find(&query).and_then(|node| {
            if node.focused {
                return Ok(());
            }
            let holder = self.snapshot().into_iter().find(|node| node.focused);
            Err(PlayError::new(match holder {
                Some(holder) => {
                    format!("expected {query} to hold focus; {} does", describe(&holder))
                }
                None => format!("expected {query} to hold focus; nothing does"),
            }))
        });
        self.step(format!("expect focus on {query}"), outcome)
    }

    /// That the keyboard's cursor rests on the node `query` matches: the row the control holding focus points a reader at while the keyboard stays on it, as a menu's list or the field over a list of suggestions does.
    pub fn expect_cursor(&mut self, query: Query) -> PlayResult {
        let outcome = self.find(&query).and_then(|node| {
            let snapshot = self.snapshot();
            let holder = snapshot.iter().find(|node| node.focused).ok_or_else(|| {
                PlayError::new(format!(
                    "expected the cursor on {query}; nothing holds focus"
                ))
            })?;
            let pointed = holder
                .active_descendant
                .and_then(|id| snapshot.iter().find(|node| node.id == Some(id)));
            match pointed {
                Some(pointed) if pointed.id.is_some() && pointed.id == node.id => Ok(()),
                Some(pointed) => Err(PlayError::new(format!(
                    "expected the cursor on {query}; {} points at {}",
                    describe(holder),
                    describe(pointed)
                ))),
                None => Err(PlayError::new(format!(
                    "expected the cursor on {query}; {} points at nothing",
                    describe(holder)
                ))),
            }
        });
        self.step(format!("expect cursor on {query}"), outcome)
    }

    /// That the node `query` matches sits inside a node `around` matches, at any depth, as a reader steps into that one to reach it: an option inside the group its heading names.
    pub fn expect_inside(&mut self, query: Query, around: Query) -> PlayResult {
        let outcome = self.find(&query).and_then(|node| {
            let snapshot = self.snapshot();
            let mut parent = snapshot
                .iter()
                .position(|other| *other == node)
                .and_then(|at| snapshot[at].parent);
            let mut holders = Vec::new();
            while let Some(at) = parent {
                let holder = &snapshot[at];
                if around.matches(holder) {
                    return Ok(());
                }
                holders.push(describe(holder));
                parent = holder.parent;
            }
            Err(PlayError::new(match holders.is_empty() {
                true => format!("expected {query} inside {around}; nothing holds it"),
                false => format!(
                    "expected {query} inside {around}; it sits inside {}",
                    holders.join(", inside ")
                ),
            }))
        });
        self.step(format!("expect {query} inside {around}"), outcome)
    }

    /// That the node `query` matches is in `expected` — on, off or mixed, where on is checked, pressed, selected or expanded as its role says. A `bool` says on or off.
    pub fn expect_toggled(&mut self, query: Query, expected: impl Into<Toggled>) -> PlayResult {
        let expected = expected.into();
        let outcome = self.find(&query).and_then(|node| match node.toggled {
            Some(state) if state == expected => Ok(()),
            Some(state) => Err(PlayError::new(format!(
                "expected {query} to be {}, but it is {}",
                toggle_word(expected),
                toggle_word(state)
            ))),
            None => Err(PlayError::new(format!(
                "expected {query} to be {}, but it has no on/off state",
                toggle_word(expected)
            ))),
        });
        self.step(format!("expect {query} {}", toggle_word(expected)), outcome)
    }

    /// That the node `query` matches is expanded — its popup open, its branch shown — or collapsed.
    pub fn expect_expanded(&mut self, query: Query, expanded: bool) -> PlayResult {
        let word = |expanded| if expanded { "expanded" } else { "collapsed" };
        let outcome = self.find(&query).and_then(|node| match node.is_expanded() {
            Some(state) if state == expanded => Ok(()),
            Some(state) => Err(PlayError::new(format!(
                "expected {query} to be {}, but it is {}",
                word(expanded),
                word(state)
            ))),
            None => Err(PlayError::new(format!(
                "expected {query} to be {}, but it neither expands nor collapses",
                word(expanded)
            ))),
        });
        self.step(format!("expect {query} {}", word(expanded)), outcome)
    }

    /// That the node `query` matches is checked, not checked or partially checked, however its role carries the check: a checkbox's own state, or the check a tree row carries beside being selected. A `bool` says checked or not checked.
    pub fn expect_checked(&mut self, query: Query, expected: impl Into<Toggled>) -> PlayResult {
        let expected = expected.into();
        let outcome = self.find(&query).and_then(|node| match node.is_checked() {
            Some(state) if state == expected => Ok(()),
            Some(state) => Err(PlayError::new(format!(
                "expected {query} to be {}, but it is {}",
                check_word(expected),
                check_word(state)
            ))),
            None => Err(PlayError::new(format!(
                "expected {query} to be {}, but it carries no check",
                check_word(expected)
            ))),
        });
        self.step(format!("expect {query} {}", check_word(expected)), outcome)
    }

    /// That a reader is told `description` after the name, role and state of the node `query` matches: the hint and the error a field describes its control with, or a group's. `None` is a node described by nothing.
    pub fn expect_described<'a>(
        &mut self,
        query: Query,
        description: impl Into<Option<&'a str>>,
    ) -> PlayResult {
        let expected = description.into();
        let words = |said: Option<&str>| {
            said.map_or_else(|| String::from("nothing"), |said| format!("{said:?}"))
        };
        let outcome = self.find(&query).and_then(|node| {
            let said = node.description.as_deref();
            match said == expected {
                true => Ok(()),
                false => Err(PlayError::new(format!(
                    "expected {query} to be described by {}, but it is described by {}",
                    words(expected),
                    words(said)
                ))),
            }
        });
        self.step(
            format!("expect {query} described by {}", words(expected)),
            outcome,
        )
    }

    /// That the node `query` matches is announced invalid, what it holds failing its checks, or not.
    pub fn expect_invalid(&mut self, query: Query, invalid: bool) -> PlayResult {
        self.expect_flag(query, "invalid", invalid, |node| node.invalid)
    }

    /// That the node `query` matches is announced required, to be filled in before what it belongs to is submitted, or not.
    pub fn expect_required(&mut self, query: Query, required: bool) -> PlayResult {
        self.expect_flag(query, "required", required, |node| node.required)
    }

    /// That the node `query` matches is announced unavailable, and takes no press, or is available.
    pub fn expect_disabled(&mut self, query: Query, disabled: bool) -> PlayResult {
        self.expect_flag(query, "disabled", disabled, |node| !node.enabled)
    }

    /// That the node `query` matches is announced busy, at work on what it was last asked, or not.
    pub fn expect_busy(&mut self, query: Query, busy: bool) -> PlayResult {
        self.expect_flag(query, "busy", busy, |node| node.busy)
    }

    /// That the node `query` matches is announced as the current one of its set, or not: the page a link goes to being shown, the chosen one of buttons that each open the same menu.
    pub fn expect_current(&mut self, query: Query, current: bool) -> PlayResult {
        self.expect_flag(query, "current", current, |node| node.current.is_some())
    }

    fn expect_flag(
        &mut self,
        query: Query,
        word: &str,
        expected: bool,
        read: impl Fn(&AccessNode) -> bool,
    ) -> PlayResult {
        let said = |on: bool| match on {
            true => word.to_string(),
            false => format!("not {word}"),
        };
        let outcome = self.find(&query).and_then(|node| match read(&node) {
            held if held == expected => Ok(()),
            held => Err(PlayError::new(format!(
                "expected {query} to be {}, but it is {}",
                said(expected),
                said(held)
            ))),
        });
        self.step(format!("expect {query} {}", said(expected)), outcome)
    }

    /// That the node `query` matches reads `value` now, as a slider or a spin button tells a reader its number, or a select the choice it holds. Text is matched against the words a reader hears: a choice's text, or the words a number is said in, as a slider's "45%".
    pub fn expect_value(&mut self, query: Query, value: impl Into<ExpectedValue>) -> PlayResult {
        let value = value.into();
        let outcome = self
            .find(&query)
            .and_then(|node| match (&value, &node.value) {
                (ExpectedValue::Number(expected), Some(Value::Number { reading, .. }))
                    if (reading.now() - expected).abs() <= VALUE_TOLERANCE =>
                {
                    Ok(())
                }
                (ExpectedValue::Text(expected), Some(said))
                    if said.text() == Some(expected.as_str()) =>
                {
                    Ok(())
                }
                (_, Some(Value::Number { reading, .. })) => Err(PlayError::new(format!(
                    "expected {query} to read {value}, but it reads {}",
                    reading.now()
                ))),
                (_, Some(Value::Text(text))) => Err(PlayError::new(format!(
                    "expected {query} to read {value}, but it reads the text {text:?}"
                ))),
                (_, None) => Err(PlayError::new(format!(
                    "expected {query} to read {value}, but it has no value"
                ))),
            });
        self.step(format!("expect {query} = {value}"), outcome)
    }

    /// That the preview's callback `name` was called `count` times, by the calls its [`ActionLog`] keeps.
    pub fn expect_action(&mut self, name: &str, count: usize) -> PlayResult {
        let actions = self.actions();
        let seen = actions.count_of(name);
        let outcome = if seen == count {
            Ok(())
        } else {
            let logged: Vec<&str> = actions.calls().iter().map(|call| call.name).collect();
            Err(PlayError::new(format!(
                "expected {count} call(s) to `{name}`, saw {seen}; the log holds {logged:?}"
            )))
        };
        self.step(format!("expect {count} × {name}"), outcome)
    }

    /// That the last link followed on the canvas went to `destination`: a route, a [`page_anchor`](crate::page_anchor), a [locale](crate::in_locale) or an [`external`](crate::external) address, in place or beside. A link followed on a preview's canvas goes nowhere but its [`ActionLog`], so this is where a play sees where a control went.
    pub fn expect_followed(&mut self, destination: impl IntoDestination) -> PlayResult {
        let Some(destination) = destination.into_destination() else {
            let outcome = Err(PlayError::new(
                "the destination expected goes nowhere: `None`, or an `external` address that is no URI",
            ));
            return self.step(String::from("expect followed"), outcome);
        };
        let expected = written_address(&destination);
        let outcome = match self.actions().followed().pop() {
            Some(link) if link.destination == destination => Ok(()),
            Some(link) => Err(PlayError::new(format!(
                "expected the last link followed to go to {expected}, but it went to {}",
                written_address(&link.destination)
            ))),
            None => Err(PlayError::new(format!(
                "expected a link followed to {expected}, but none was"
            ))),
        };
        self.step(format!("expect followed {expected}"), outcome)
    }

    /// That [`check_a11y`](Self::check_a11y) finds no [`Severity::Error`].
    pub fn expect_accessible(&mut self) -> PlayResult {
        if let Some(reproduced) = self.replaying {
            return if self.steps.len() >= reproduced {
                Err(PlayError::new(
                    "the replay reached the check it was made for",
                ))
            } else {
                self.step(String::from("expect accessible"), Ok(()))
            };
        }
        let report = self.check_a11y();
        let errors: Vec<String> = report
            .at_least(Severity::Error)
            .map(ToString::to_string)
            .collect();
        let outcome = if errors.is_empty() {
            Ok(())
        } else {
            Err(PlayError::new(format!(
                "the canvas is not accessible:\n{}",
                errors.join("\n")
            )))
        };
        self.step(String::from("expect accessible"), outcome)
    }

    fn step(&mut self, action: String, outcome: PlayResult) -> PlayResult {
        let outcome = outcome.and_then(|()| self.built());
        let frame = self.frame();
        self.steps.push(PlayStep {
            action,
            outcome: outcome.clone(),
            frame,
        });
        outcome
    }

    /// Fails with what the preview's boundary caught since this was last asked, so a build that fails mid-play fails the step that caused it.
    fn built(&self) -> PlayResult {
        match self.failures.take().first() {
            None => Ok(()),
            Some(failure) => Err(PlayError::new(format!("the preview failed: {failure}"))),
        }
    }

    fn find_some(&self, query: &Query) -> PlayResult {
        let snapshot = self.snapshot();
        if query.find_all(&snapshot).is_empty() {
            Err(none_found(query, &snapshot))
        } else {
            Ok(())
        }
    }

    /// [`aim`](Self::aim) with the pointer at a node that takes a press.
    fn aim_enabled(&self, query: &Query) -> Result<(f64, f64), PlayError> {
        if self.find(query)?.enabled {
            self.aim(query, testing::moved)
        } else {
            Err(PlayError::new(format!("{query} is disabled")))
        }
    }

    /// Where a hand meets the node `query` matches: the middle of what of it is shown once it is [in view](Self::in_view), with the move `arriving` makes already there. Where something lies over it, as a header does that stays put while rows scroll under it, it is scrolled to the middle of its view before it is refused.
    fn aim(&self, query: &Query, arriving: fn(f64, f64) -> Event) -> Result<(f64, f64), PlayError> {
        let mut at = testing::center(self.in_view(query)?);
        let mut covered = self.landed_past(query, arriving(at.0, at.1))?;
        if covered.is_some() {
            at = testing::center(self.revealed(query, Reveal::Centered)?);
            covered = self.landed_past(query, arriving(at.0, at.1))?;
        }
        match covered {
            None => Ok(at),
            Some(over) => Err(PlayError::new(format!(
                "{query} is covered by {over}, which takes the pointer there"
            ))),
        }
    }

    /// What of the node `query` matches is shown, scrolled into view first where too little of it is for a hand to land on.
    fn in_view(&self, query: &Query) -> Result<crate::Rect, PlayError> {
        let node = self.find(query)?;
        let enough = |shown: f32, whole: f32| shown >= whole.min(crate::MIN_TARGET);
        match self.canvas().shown(&node) {
            Some(shown)
                if enough(shown.width, node.rect.width)
                    && enough(shown.height, node.rect.height) =>
            {
                Ok(shown)
            }
            _ => self.revealed(query, Reveal::Nearest),
        }
    }

    /// What of the node `query` matches is shown once every scroll it sits in has moved as `reveal` says, or why nothing of it is.
    fn revealed(&self, query: &Query, reveal: Reveal) -> Result<crate::Rect, PlayError> {
        self.canvas().reveal(&self.find(query)?, reveal);
        self.settle_now();
        let size = self.canvas().size();
        self.canvas().shown(&self.find(query)?).ok_or_else(|| {
            PlayError::new(format!(
                "{query} is out of view, and no scroll brings it onto the {}×{} canvas; give the preview a `viewport` that holds it",
                size.width, size.height
            ))
        })
    }

    /// Hands the canvas `arrival`, a move onto the node `query` matches, and answers what a reader calls whatever else takes the pointer there, where something does. A box no reader is told of is part of what it stands in, as the cells drawn over a field for a code are part of the field.
    fn landed_past(&self, query: &Query, arrival: Event) -> Result<Option<String>, PlayError> {
        crate::backend::observe_pointer(&arrival);
        let landed = self.canvas().landing(&arrival);
        let on = |origin: &AccessOrigin| {
            landed
                .iter()
                .any(|box_| (box_.surface, box_.element) == (origin.surface, origin.element))
        };
        let target = self.find(query)?.origin;
        if on(&target) {
            return Ok(None);
        }
        let nodes = self.snapshot();
        let Some(over) = nodes.iter().rposition(|node| on(&node.origin)) else {
            return Ok(None);
        };
        let within = |node: usize, holder: &AccessOrigin| {
            std::iter::successors(Some(node), |&at| nodes[at].parent)
                .any(|at| nodes[at].origin == *holder)
        };
        let reached = within(over, &target)
            || nodes
                .iter()
                .position(|node| node.origin == target)
                .is_none_or(|at| within(at, &nodes[over].origin));
        Ok((!reached).then(|| describe(&nodes[over])))
    }

    fn dispatch(&self, event: &Event) -> EventResult {
        crate::backend::observe_pointer(event);
        self.canvas().dispatch_own(event)
    }

    /// A primary press and release at `(x, y)`, with the pointer moved there first, the press counted as press `count` of a run.
    fn press_at(&self, (x, y): (f64, f64), count: PressCount) {
        self.dispatch(&testing::moved(x, y));
        self.dispatch(&testing::counted_press(x, y, count));
        self.dispatch(&testing::release(x, y));
    }

    /// The modifiers `held` names, under the convention in force.
    fn modifiers(&self, held: &str) -> Result<ModifiersState, PlayError> {
        ModifiersState::parse(held, crate::keyboard_convention())
            .map_err(|error| PlayError::new(format!("`{held}` names no modifiers: {error}")))
    }

    /// Runs `act` with `modifiers` held, as everything asking the keyboard reads them, and lets them go after.
    fn holding(&self, modifiers: ModifiersState, act: impl FnOnce()) {
        crate::backend::observe_keyboard(&Event::ModifiersChanged { modifiers });
        act();
        crate::backend::observe_keyboard(&Event::ModifiersChanged {
            modifiers: ModifiersState::default(),
        });
    }

    fn key(&self, key: Key, modifiers: ModifiersState) {
        self.dispatch(&testing::key_with(key.clone(), modifiers));
        self.dispatch(&Event::KeyReleased { key, modifiers });
    }

    /// Tab as a canvas frame answers it: the focused control first, then the canvas's own order. Answers whether it stepped past the last focusable, or the first, which leaves the canvas.
    fn tab_toward(&self, backwards: bool) -> bool {
        let modifiers = ModifiersState {
            is_shift: backwards,
            ..ModifiersState::default()
        };
        let tab = testing::key_with(Key::Named(NamedKey::Tab), modifiers);
        let left = self.canvas().tab(&tab);
        self.dispatch(&Event::KeyReleased {
            key: Key::Named(NamedKey::Tab),
            modifiers,
        });
        self.settle_now();
        left
    }

    /// Runs every animation to its end, laying out what it changes, the way a runner settles a page before its first frame.
    fn settle_now(&self) {
        let canvas = self.canvas();
        let scale = motion::scale();
        motion::set_scale(0.0);
        for _ in 0..SETTLE_ROUNDS {
            canvas.with_entered(motion::tick);
            canvas.relayout_if_dirty();
            if !motion::has_active() {
                break;
            }
        }
        motion::set_scale(scale);
    }
}

impl Drop for Play {
    fn drop(&mut self) {
        if let Some(canvas) = self.canvas.take() {
            reactive_core::release_tasks(canvas.surface().handle());
        }
        if let Some(owner) = self.owner {
            dispose_owner(owner);
        }
    }
}

impl fmt::Debug for Play {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Play")
            .field("entry", &self.entry)
            .field("steps", &self.steps.len())
            .finish_non_exhaustive()
    }
}

fn canvas(
    entry: &PreviewEntry,
    ctx: &PreviewContext,
    viewport: Size,
    failures: &CaughtFailures,
) -> Result<Rc<NestedCanvas>, PlayError> {
    let built = ctx.clone();
    let record = failures.clone();
    let held = std::cell::Cell::new(false);
    let canvas = ctx
        .canvas(viewport, move || {
            // Held from the first build, so work a preview starts as it is built waits for the play too; a build after the play let go must not hold again.
            if let Some(surface) = reactive_core::current_surface().filter(|_| !held.replace(true))
            {
                reactive_core::hold_tasks(surface);
            }
            mount_preview(
                entry,
                built,
                move |failure| failed(&record, failure),
                None,
                None,
            )
        })
        .map_err(|error| PlayError::new(format!("the canvas did not build: {error:?}")))?;
    canvas.resize(ctx.globals().viewport().peek().unwrap_or(viewport));
    Ok(canvas)
}

fn left_the_canvas(key: &str, end: &str, instead: &str) -> PlayError {
    PlayError::new(format!(
        "{key} left the canvas past its {end} control: what comes next is the host's, not the preview's; start from a control inside, or use {instead}"
    ))
}

fn failed(
    failures: &CaughtFailures,
    failure: BuildFailure,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    failures.record(&failure);
    let message = format!("Error: {failure}");
    Ok(Box::new(Text::new(
        move || message.clone(),
        LayoutStyle::new(),
        || TextStyle::new(12.0, Color::rgba(0.9, 0.2, 0.2, 1.0)),
    )?))
}

fn none_found(query: &Query, snapshot: &[AccessNode]) -> PlayError {
    let reads = match platform_core::accessibility::transcript(snapshot) {
        transcript if transcript.is_empty() => String::from("nothing"),
        transcript => transcript,
    };
    PlayError::new(format!("found no {query}; the canvas reads:\n{reads}"))
}

/// The widest strip of a canvas of `size` beside `rect`, left of it, right of it, above or below; `None` when `rect` leaves no whole pixel on any side.
/// How far along the line from `start` to `end`, 0 at `start` and 1 at `end`, lies the middle of its stretch inside `rect`, where it has one.
fn crossed(start: (f64, f64), end: (f64, f64), rect: crate::Rect) -> Option<f64> {
    let (mut enters, mut leaves) = (0.0_f64, 1.0_f64);
    let sides = [
        (
            start.0,
            end.0 - start.0,
            f64::from(rect.x),
            f64::from(rect.x + rect.width),
        ),
        (
            start.1,
            end.1 - start.1,
            f64::from(rect.y),
            f64::from(rect.y + rect.height),
        ),
    ];
    for (at, by, low, high) in sides {
        if by == 0.0 {
            if at < low || at > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - at) / by, (high - at) / by);
        enters = enters.max(a.min(b));
        leaves = leaves.min(a.max(b));
    }
    (enters <= leaves).then_some((enters + leaves) / 2.0)
}

fn room_outside(rect: crate::Rect, size: Size) -> Option<crate::Rect> {
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    [
        crate::Rect::new(0.0, 0.0, rect.x, size.height),
        crate::Rect::new(right, 0.0, size.width - right, size.height),
        crate::Rect::new(0.0, 0.0, size.width, rect.y),
        crate::Rect::new(0.0, bottom, size.width, size.height - bottom),
    ]
    .into_iter()
    .filter(|strip| strip.width >= 1.0 && strip.height >= 1.0)
    .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
}

fn describe(node: &AccessNode) -> String {
    format!("{} {:?}", node.role.as_str(), node.name)
}

fn toggle_word(state: Toggled) -> &'static str {
    match state {
        Toggled::Off => "off",
        Toggled::On => "on",
        Toggled::Mixed => "mixed",
    }
}

fn check_word(state: Toggled) -> &'static str {
    match state {
        Toggled::On => "checked",
        Toggled::Off => "not checked",
        Toggled::Mixed => "partially checked",
    }
}

fn key_name(key: &Key) -> String {
    match key {
        Key::Char(c) => format!("{c:?}"),
        Key::Named(named) => format!("{named:?}"),
    }
}

#[cfg(test)]
#[path = "play.test.rs"]
mod tests;
