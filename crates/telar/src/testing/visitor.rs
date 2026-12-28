//! [`Visitor`]: whoever uses the interface in a test, a preview's play or a run with no window. It finds a control the way a reader does, by its role and its name, does what a person does with a mouse, a finger or a keyboard, and says what it expects to see.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use platform_core::{AppAttention, Connection};
use platform_headless::{FingerStep, KeyStep, PointerStep, SeatStep, WindowStep};

use crate::{
    AccessNode, BuildFailure, Direction, Key, ModifiersState, NamedKey, NestedCanvas,
    PointerButton, PressCount, Size, Toggled, Value, testing,
};

use super::stage::{CanvasStage, Stage};
use super::target::Target;
use super::{Frame, Query};

/// Someone using a mounted interface: what an application's test, a preview's play and a run with no window drive it with, through the same calls.
///
/// Each action finds its target in the accessibility snapshot, as a reader would, does what a person would through a simulated mouse, finger or keyboard, and [settles](Self::settle) before it returns. One made with the mouse or a finger reaches its target as a hand would: it scrolls it into view first, in every scroll it sits in, aims at the middle of what of it shows, and fails where nothing scrolls it into view or something else lies over it. Background work the interface starts is held until the visitor [finishes it](Self::finish_tasks), so a test sees the state the work leaves while it runs, then the state it leaves once done, at the same steps on every machine. Time stands still until the visitor [lets it pass](Self::advance). Each action and assertion is logged as a [`PlayStep`] with the [`Frame`] it left behind.
///
/// With the `headless` feature, `Visitor::of` opens a whole application, on a window no one sees, and hands it what a window system would:
///
/// ```ignore
/// let mut visitor = Visitor::of(app::Root)?;
/// visitor.click(by_role(Role::Button).named("Save"))?;
/// visitor.finish_tasks()?;
/// visitor.expect_text("Saved")?;
/// ```
///
/// `V` is what a visitor knows of what it visits beside the surface: the preview, for a preview's play; nothing, for an application or a canvas.
pub struct Visitor<V = ()> {
    pub(super) stage: Box<dyn Stage>,
    failures: CaughtFailures,
    steps: Vec<PlayStep>,
    /// Whether the application had closed its window by the end of the last step, so there is nothing left to use.
    has_ended: bool,
    // Declared last so it drops last: what holds the tree goes once nothing drives it any more.
    #[cfg_attr(
        not(feature = "previews"),
        expect(dead_code, reason = "only a preview's play reads what it visits")
    )]
    pub(crate) visited: V,
}

/// What the error boundary around a preview caught, so a play fails the step that broke the build. A host that mounts the preview its own way records each failure its boundary reports here, and hands the same handle to the play it attaches.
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

/// One thing a visitor did or asserted, how it went, and the surface as it left it.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct PlayStep {
    /// What was done, as a panel lists it: `click button "Save"`.
    pub action: String,
    /// Whether the step succeeded, or why it failed.
    pub outcome: PlayResult,
    /// The surface as the step left it.
    pub frame: Frame,
}

/// Why a visitor stopped.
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

/// How a play, a test over a visitor, or one step of either, ended.
pub type PlayResult = Result<(), PlayError>;

/// The most passes [`Visitor::settle`] takes for the animations a step started to reach their ends: one finishing can start the next.
pub(super) const SETTLE_ROUNDS: usize = 32;

/// The most rounds [`Visitor::finish_tasks`] runs a surface's background work for, each round running what the round before handed back: work that keeps starting more never finishes.
pub const TASK_ROUNDS: usize = 32;

/// How far a value read may stray from the one expected: values a widget keeps in `f32` reach a reader widened to `f64`.
const VALUE_TOLERANCE: f64 = 1e-4;

/// What [`Visitor::expect_value`] expects a control to read: a number, as a slider or a spin button holds, or text, as a select says the choice it holds.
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

/// The fewest moves [`Visitor::drag`] and [`Visitor::fling`] make on their way: enough that a widget tracking the pointer sees it travel past a drag threshold rather than jump.
const DRAG_STEPS: u32 = 8;

/// How fast [`Visitor::drag`] moves the pointer, in logical px a second: a hand placing something, slower than any theme's speed for throwing a panel on.
pub const DRAG_SPEED: f32 = 250.0;

/// How fast [`hover_toward`](Visitor::hover_toward) moves the pointer, in logical px a second: a hand on its way to something, holding nothing.
pub const POINT_SPEED: f32 = 600.0;

/// How fast [`Visitor::fling`] moves the pointer, in logical px a second: a hand throwing something, faster than any theme's speed for throwing a panel on.
pub const FLING_SPEED: f32 = 2500.0;

/// The longest a stroke waits between two moves: a frame, as a pointer reports a moving hand.
const STROKE_FRAME: Duration = Duration::from_millis(16);

impl Visitor {
    /// A visitor of `canvas`, already mounted by whoever holds it, left as it is: neither resized nor settled. Background work the canvas starts from now on is held, and handed to the workers once the visitor goes.
    pub fn over(canvas: Rc<NestedCanvas>) -> Self {
        Self::on_canvas(canvas, CaughtFailures::default(), ())
    }
}

impl<V> Visitor<V> {
    /// A visitor of `canvas`, failing a step that leaves a failure in `failures`, which the boundary around what it shows records into.
    pub(crate) fn on_canvas(
        canvas: Rc<NestedCanvas>,
        failures: CaughtFailures,
        visited: V,
    ) -> Self {
        Self::on_stage(Box::new(CanvasStage::new(canvas)), failures, visited)
    }

    pub(super) fn on_stage(stage: Box<dyn Stage>, failures: CaughtFailures, visited: V) -> Self {
        Self {
            stage,
            failures,
            steps: Vec::new(),
            has_ended: false,
            visited,
        }
    }

    /// What `read` returns on the surface visited, with its locale, direction and theme in force rather than the caller's: how a component's own words are named in the language the surface shows them, `visitor.within(|| strings::text(strings::CLOSE))`.
    pub fn within<R>(&self, read: impl FnOnce() -> R) -> R {
        self.stage.within(read)
    }

    /// The way the surface reads. What is asked to press, drag or expect along a line as a reader of either direction meets it.
    pub fn direction(&self) -> Direction {
        self.within(crate::peek_direction)
    }

    /// The arrow keys that move along a line of the surface toward its end and back toward its start, as the surface reads: Right and Left, the other way round right to left. What is pressed to walk tabs, a slider, a submenu or a tree as a reader does, whichever way the surface is shown.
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
    pub fn into_steps(self) -> Vec<PlayStep> {
        self.steps
    }

    /// The surface as it is now, or, in an application's window, as its last frame drew it.
    pub fn frame(&self) -> Frame {
        self.stage.frame()
    }

    /// What a reader is told about the surface now, in reading order.
    pub fn snapshot(&self) -> Vec<AccessNode> {
        self.stage.snapshot()
    }

    /// The node `query` matches, or why there is not exactly one.
    pub fn find(&self, query: &Query) -> Result<AccessNode, PlayError> {
        let mut snapshot = self.snapshot();
        let at = self.only(query, &snapshot)?;
        Ok(snapshot.swap_remove(at))
    }

    /// Where in `snapshot` the one node `query` matches is, or why there is not exactly one.
    pub(super) fn only(&self, query: &Query, snapshot: &[AccessNode]) -> Result<usize, PlayError> {
        match query.find_all(snapshot).as_slice() {
            [node] => Ok(snapshot
                .iter()
                .position(|at| std::ptr::eq(at, *node))
                .expect("a query matches nodes of the snapshot it reads")),
            [] => Err(self.none_found(query, snapshot)),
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

    /// Moves the pointer onto the node `query` matches, presses and releases it there.
    ///
    /// Like everything a visitor does with a mouse or a finger, it scrolls the node into view where too little of it shows, goes to the middle of what shows, and fails where a person would press something else: where no scroll brings it into view, or where something drawn over it takes the press, which the error names.
    pub fn click(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim_enabled(&query).and_then(|target| {
            self.press_at(&target, PressCount::ONE)?;
            self.settle_now();
            Ok(())
        });
        self.step(format!("click {query}"), outcome)
    }

    /// Clicks the node `query` matches twice, the second press counted as the second of a run, as a double click is: what activates a row or maximizes a window. Every press a visitor makes carries its own count, so the second makes a double press however long it takes between them, and a [`click`](Self::click) after a click is never one.
    pub fn double_click(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim_enabled(&query).and_then(|first| {
            self.press_at(&first, PressCount::ONE)?;
            self.settle_now();
            // The first press may have built the node again, in boxes of its own; the hand has not moved either way.
            self.press_at(&self.still_under(first), PressCount::TWO)?;
            self.settle_now();
            Ok(())
        });
        self.step(format!("double click {query}"), outcome)
    }

    /// Moves the pointer onto the node `query` matches, presses and releases the secondary button there: what asks for a context menu.
    pub fn secondary_click(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim(&query).and_then(|target| {
            self.press_with_button(&target, PointerButton::Secondary, None)?;
            self.settle_now();
            Ok(())
        });
        self.step(format!("secondary click {query}"), outcome)
    }

    /// Lands a finger on the node `query` matches, holds it still for the theme's `motion_long_press` on the surface's clock, and lifts it: what asks for a context menu on touch. What the long press opens is open when the step returns, and the lift activates nothing under the finger.
    pub fn long_press(&mut self, query: Query) -> PlayResult {
        let outcome = self.finger_onto(&query).and_then(|()| {
            let held = self.within(|| crate::use_theme_tokens().motion_long_press());
            self.settle_now();
            self.stage.let_pass(held);
            self.settle_now();
            self.stage.perform(vec![FingerStep::Lift.into()])?;
            self.settle_now();
            Ok(())
        });
        self.step(format!("long press {query}"), outcome)
    }

    /// Presses and releases the pointer on the surface beside the node `query` matches, in the widest room left around it, as a person taps outside a panel to put it away. What lies there is not looked for: behind a modal layer a reader finds nothing.
    pub fn click_outside(&mut self, query: Query) -> PlayResult {
        let size = self.stage.size();
        let outcome = self
            .in_view(&query)
            .and_then(|target| {
                room_outside(target.shown, size).ok_or_else(|| {
                    PlayError::new(format!(
                        "{query} leaves no room outside it on the {}",
                        self.stage.name()
                    ))
                })
            })
            .and_then(|room| {
                let (x, y) = testing::center(room);
                let press = PointerStep::Press {
                    surface: self.stage.id(),
                    x,
                    y,
                    button: PointerButton::Primary,
                    count: Some(PressCount::ONE),
                };
                self.stage
                    .perform(vec![press.into(), PointerStep::Release.into()])?;
                self.settle_now();
                Ok(())
            });
        self.step(format!("click outside {query}"), outcome)
    }

    /// Moves the pointer onto the node `query` matches and turns the wheel there by `dx`, `dy` logical px, positive toward the end of what it scrolls: how a person looks through a list or a page. What scrolls is whatever a wheel turned over the node does, so any row of a list will do. Every other step brings what it is done to into view by itself.
    pub fn scroll(&mut self, query: Query, dx: f32, dy: f32) -> PlayResult {
        let outcome = self.aim(&query).and_then(|target| {
            self.turn_wheel(&target, dx, dy)?;
            self.settle_now();
            Ok(())
        });
        self.step(format!("scroll {query} by ({dx}, {dy})"), outcome)
    }

    /// Moves the pointer onto the node `query` matches.
    pub fn hover(&mut self, query: Query) -> PlayResult {
        let outcome = self.aim(&query).map(|_| ());
        self.step(format!("hover {query}"), outcome)
    }

    /// Moves the pointer from the middle of the node `from` matches in a straight line toward the middle of the one `toward` matches, at [`POINT_SPEED`], and stops on the one `on` matches, midway along the stretch of the line over it: a hand heading from a menu's row into its submenu, crossing the rows between, so whatever reads where the pointer is heading sees it on its way. `on` is `toward` itself for a pointer that arrives. The surface's clock moves with the hand, as in a [`drag`](Self::drag). Fails where the line never crosses `on`.
    pub fn hover_toward(&mut self, from: Query, toward: Query, on: Query) -> PlayResult {
        let outcome = self
            .heading(&from, &toward, &on)
            .and_then(|(start, on, stop)| {
                self.glide(start, stop, POINT_SPEED, |at| self.point_at_target(&on, at))?;
                self.settle_now();
                Ok(())
            });
        self.step(
            format!("hover from {from} toward {toward}, stopping on {on}"),
            outcome,
        )
    }

    /// Where [`hover_toward`](Self::hover_toward) starts, with the pointer moved there, what it stops on, and where on that.
    fn heading(
        &self,
        from: &Query,
        toward: &Query,
        on: &Query,
    ) -> Result<((f64, f64), Target, (f64, f64)), PlayError> {
        for query in [toward, on] {
            self.in_view(query)?;
        }
        let start = self.aim(from)?.point;
        let end = self.in_view(toward)?.point;
        let on_target = self.in_view(on)?;
        let along = crossed(start, end, on_target.shown).ok_or_else(|| {
            PlayError::new(format!(
                "the line from {from} toward {toward} never crosses {on}"
            ))
        })?;
        let stop = (
            start.0 + (end.0 - start.0) * along,
            start.1 + (end.1 - start.1) * along,
        );
        Ok((start, on_target, stop))
    }

    /// Takes the pointer off the surface, as a hand moving away would, so whatever it left hovered settles back. Not a step: a canvas a person goes on to use after a play shows no hover but theirs, while a snapshot keeps the canvas as the play left it and never calls this.
    pub fn let_go(&mut self) {
        // What is left to do after this is the host's, which the seat reaches no more.
        let _ = self.stage.perform(vec![PointerStep::Leave.into()]);
        self.settle_now();
    }

    /// Presses on the node `query` matches, moves the pointer `dx`, `dy` logical px away in even steps at [`DRAG_SPEED`], and releases it there, as a person drags a thumb, a divider or a row: deliberately, so what is dragged lands where it was let go rather than being thrown on. The surface's clock moves with the hand, so what times a gesture reads that pace, and a wait it brings due runs on the way.
    pub fn drag(&mut self, query: Query, dx: f32, dy: f32) -> PlayResult {
        let outcome = self
            .aim_enabled(&query)
            .and_then(|target| self.stroke(&target, (dx, dy), DRAG_SPEED));
        self.step(format!("drag {query} by ({dx}, {dy})"), outcome)
    }

    /// [`drag`](Self::drag) at [`FLING_SPEED`], as a person throws a panel or a list: what is thrown carries on past where it was let go.
    pub fn fling(&mut self, query: Query, dx: f32, dy: f32) -> PlayResult {
        let outcome = self
            .aim_enabled(&query)
            .and_then(|target| self.stroke(&target, (dx, dy), FLING_SPEED));
        self.step(format!("fling {query} by ({dx}, {dy})"), outcome)
    }

    /// A press on `target`, a move `by` away at `speed` logical px a second, a frame of the surface's clock or less between moves, and a release there.
    fn stroke(&self, target: &Target, by: (f32, f32), speed: f32) -> PlayResult {
        let (x, y) = target.point;
        let to = (x + f64::from(by.0), y + f64::from(by.1));
        self.button_down(target)?;
        self.glide((x, y), to, speed, |at| self.point_at(at))?;
        self.stage.perform(vec![PointerStep::Release.into()])?;
        self.settle_now();
        Ok(())
    }

    /// Moves the pointer from `from` to `to` in even steps at `speed` logical px a second, a frame of the surface's clock or less between moves, the last of them made by `arrive`.
    fn glide(
        &self,
        from: (f64, f64),
        to: (f64, f64),
        speed: f32,
        arrive: impl FnOnce((f64, f64)) -> PlayResult,
    ) -> PlayResult {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let (length, speed) = (dx.hypot(dy), f64::from(speed));
        let steps = ((length / (speed * STROKE_FRAME.as_secs_f64())).ceil() as u32).max(DRAG_STEPS);
        let each = Duration::from_secs_f64(length / speed / f64::from(steps));
        for step in 1..steps {
            self.stage.let_pass(each);
            let along = f64::from(step) / f64::from(steps);
            self.point_at((from.0 + dx * along, from.1 + dy * along))?;
        }
        self.stage.let_pass(each);
        arrive(to)
    }

    /// Clicks the node `query` matches, then types `text` into it a key at a time.
    pub fn type_text(&mut self, query: Query, text: &str) -> PlayResult {
        let outcome = self.aim_enabled(&query).and_then(|target| {
            self.press_at(&target, PressCount::ONE)?;
            self.stage.perform(vec![
                KeyStep::Type {
                    surface: self.stage.id(),
                    text: text.to_owned(),
                }
                .into(),
            ])?;
            self.settle_now();
            Ok(())
        });
        self.step(format!("type {text:?} into {query}"), outcome)
    }

    /// Presses and releases `key` wherever the keyboard is. A Tab pressed so on a canvas reaches the control that has the keyboard and moves nothing: moving along the canvas is [`tab`](Self::tab)'s.
    pub fn press(&mut self, key: Key) -> PlayResult {
        let action = format!("press {}", key_name(&key));
        let outcome = self
            .stage
            .perform(self.key_steps(key, ModifiersState::default()));
        self.settle_now();
        self.step(action, outcome)
    }

    /// Presses and releases `key` wherever the keyboard is, with the modifiers `held` names held through it, as a [`Chord`](crate::Chord) writes them and in the convention in force: `"Shift"` with an arrow extends a selection, `"Mod"` with a letter is Ctrl or Command with it.
    pub fn press_with(&mut self, key: Key, held: &str) -> PlayResult {
        let action = format!("press {held}+{}", key_name(&key));
        let outcome = self.modifiers(held).and_then(|modifiers| {
            self.stage.perform(self.key_steps(key, modifiers))?;
            self.settle_now();
            Ok(())
        });
        self.step(action, outcome)
    }

    /// [`click`](Self::click) with the modifiers `held` names held through the press, as [`press_with`](Self::press_with) reads them: `"Mod"` adds a row to a selection, `"Shift"` chooses the run of rows up to it.
    pub fn click_with(&mut self, query: Query, held: &str) -> PlayResult {
        let outcome = self.modifiers(held).and_then(|modifiers| {
            let target = self.aim_enabled(&query)?;
            let hold = |modifiers| KeyStep::Hold {
                surface: self.stage.id(),
                modifiers,
            };
            self.stage.perform(vec![hold(modifiers).into()])?;
            let pressed = self.press_at(&target, PressCount::ONE);
            self.stage
                .perform(vec![hold(ModifiersState::default()).into()])?;
            self.settle_now();
            pressed
        });
        self.step(format!("click {query} holding {held}"), outcome)
    }

    /// Moves focus forward a stop, as Tab does.
    ///
    /// Fails where it steps past the last focusable of a surface that hands the keyboard on to its host, as a preview's canvas does: what Tab reaches then is the host's, so a play that went on from there would pass in one host and fail in another. An application's window goes round to its first instead.
    pub fn tab(&mut self) -> PlayResult {
        let outcome = self.tab_with(ModifiersState::default(), ["tab", "last", "`tab_back`"]);
        self.step(String::from("tab"), outcome)
    }

    /// Moves focus back a stop, as Shift+Tab does.
    ///
    /// Fails where it steps back past the first focusable, as [`tab`](Self::tab) does past the last.
    pub fn tab_back(&mut self) -> PlayResult {
        let shift = ModifiersState {
            is_shift: true,
            ..ModifiersState::default()
        };
        let outcome = self.tab_with(shift, ["shift+tab", "first", "`tab`"]);
        self.step(String::from("shift+tab"), outcome)
    }

    /// Gives the surface a new size, in logical pixels, as a person dragging the window's edge or turning the device does.
    pub fn resize(&mut self, width: f32, height: f32) -> PlayResult {
        self.stage.resize(Size::new(width, height));
        self.settle_now();
        self.step(format!("resize to {width}×{height}"), Ok(()))
    }

    /// Asks for the window to close, as a person does with the button the window system draws on it, which an application that would lose [unsaved work](crate::hold_leave) answers with a question. Once it closes the run is over, and every step after this one fails. A canvas has no window, and fails it.
    pub fn request_close(&mut self) -> PlayResult {
        let surface = self.stage.id();
        let outcome = self
            .stage
            .perform(vec![WindowStep::Close { surface }.into()]);
        self.settle_now();
        self.step(String::from("ask to close"), outcome)
    }

    /// Leaves the application for another window, puts it out of sight, or comes back to it, as [`use_app_attention`](crate::use_app_attention) reads it on the surface. A canvas goes on being shown to whoever looks at what it is drawn in: only what it shows is told otherwise.
    pub fn set_app_attention(&mut self, attention: AppAttention) -> PlayResult {
        self.stage.set_app_attention(attention);
        self.settle_now();
        self.step(format!("attention {attention:?}"), Ok(()))
    }

    /// Takes the network away from the surface, or gives it back, as [`use_connection`](crate::remote::use_connection) reads it there: what is drawn around a canvas keeps its own.
    pub fn set_connection(&mut self, connection: Connection) -> PlayResult {
        self.stage.set_connection(connection);
        self.settle_now();
        self.step(format!("connection {connection:?}"), Ok(()))
    }

    /// Runs what the last input left pending — animations, layout, a [`run_after`](crate::run_after) already due — to its end, with no time passing. Every action settles before it returns; this is for what a caller changes by other means, such as an arg. Background work is [`finish_tasks`](Self::finish_tasks)'s.
    pub fn settle(&mut self) -> PlayResult {
        self.settle_now();
        self.step(String::from("settle"), Ok(()))
    }

    /// Lets `by` pass on the surface's clock, without anyone waiting it out, and runs every [`run_after`](crate::run_after) that comes due on the way — a notice that puts itself away, a tooltip that opens once the pointer rests — each at its own moment and settled before the next, so one that schedules another every second runs five times in five. Only this and a gesture that takes time, such as a [`drag`](Self::drag) or a [`long_press`](Self::long_press), move the clock, in a window as on a canvas, and only the surface visited's: another visitor's stands where it was, as the first of two canvases does while a check replays a play on the second.
    pub fn advance(&mut self, by: Duration) -> PlayResult {
        self.stage.let_pass(by);
        self.settle_now();
        self.step(format!("advance {by:?}"), Ok(()))
    }

    /// Runs the background work the surface started, [`spawn_task`](crate::spawn_task), [`spawn_stream`](crate::spawn_stream) and [`spawn_future`](crate::spawn_future), to its end, here and in the order it was started, then what it hands back, and settles what that changes: the rows a request fills, the children a tree loads as a branch opens. Work what comes back starts in turn is run as well. A surface being visited holds its work until this, on every target, so the step is the same on the desktop and on the web. It fails where the work keeps starting more for [`TASK_ROUNDS`] rounds; a stream's work runs to its end here, so a stream that never ends never lets the step return. A future gets as far as it can without the clock: one that waits for a time goes on at the next of these after an [`advance`](Self::advance).
    pub fn finish_tasks(&mut self) -> PlayResult {
        let mut rounds = 0;
        let outcome = loop {
            let ran = self.stage.run_tasks();
            self.settle_now();
            if !ran {
                break Ok(());
            }
            rounds += 1;
            if rounds == TASK_ROUNDS {
                break Err(PlayError::new(format!(
                    "the {}'s background work kept starting more after {TASK_ROUNDS} rounds",
                    self.stage.name()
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

    /// That the surface draws `text`, as a part of one string it draws.
    pub fn expect_text(&mut self, text: &str) -> PlayResult {
        let frame = self.frame();
        let outcome = if frame.texts().any(|drawn| drawn.contains(text)) {
            Ok(())
        } else {
            Err(PlayError::new(format!(
                "expected the text {text:?}; the {} draws {:?}",
                self.stage.name(),
                frame.texts().collect::<Vec<_>>()
            )))
        };
        self.step(format!("expect text {text:?}"), outcome)
    }

    /// That the surface draws `text` nowhere.
    pub fn expect_no_text(&mut self, text: &str) -> PlayResult {
        let frame = self.frame();
        let outcome = match frame.texts().find(|drawn| drawn.contains(text)) {
            None => Ok(()),
            Some(drawn) => Err(PlayError::new(format!(
                "expected no text {text:?}, but the {} draws {drawn:?}",
                self.stage.name()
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

    pub(crate) fn step(&mut self, action: String, outcome: PlayResult) -> PlayResult {
        let outcome = match self.has_ended {
            true => Err(PlayError::new(
                "the application closed its window, which ended its run",
            )),
            false => outcome.and_then(|()| self.built()),
        };
        self.has_ended = self.stage.has_closed();
        let frame = self.frame();
        self.steps.push(PlayStep {
            action,
            outcome: outcome.clone(),
            frame,
        });
        outcome
    }

    /// Fails with what the preview's boundary caught since this was last asked, so a build that fails midway fails the step that caused it.
    pub(crate) fn built(&self) -> PlayResult {
        match self.failures.take().first() {
            None => Ok(()),
            Some(failure) => Err(PlayError::new(format!("the preview failed: {failure}"))),
        }
    }

    fn find_some(&self, query: &Query) -> PlayResult {
        let snapshot = self.snapshot();
        if query.find_all(&snapshot).is_empty() {
            Err(self.none_found(query, &snapshot))
        } else {
            Ok(())
        }
    }

    fn point_at(&self, (x, y): (f64, f64)) -> PlayResult {
        let surface = self.stage.id();
        self.stage
            .perform(vec![PointerStep::Move { surface, x, y }.into()])
    }

    /// The modifiers `held` names, under the convention in force.
    fn modifiers(&self, held: &str) -> Result<ModifiersState, PlayError> {
        ModifiersState::parse(held, crate::keyboard_convention())
            .map_err(|error| PlayError::new(format!("`{held}` names no modifiers: {error}")))
    }

    /// `key` going down and up, with `modifiers` held through it.
    fn key_steps(&self, key: Key, modifiers: ModifiersState) -> Vec<SeatStep> {
        let surface = self.stage.id();
        let press = KeyStep::Press { surface, key }.into();
        let hold = |modifiers| KeyStep::Hold { surface, modifiers }.into();
        match modifiers == ModifiersState::default() {
            true => vec![press],
            false => vec![hold(modifiers), press, hold(ModifiersState::default())],
        }
    }

    /// Moves the keyboard as Tab does with `modifiers` held, and settles; `past` names the key, the end it may step past and the way back, for a surface it leaves.
    fn tab_with(&self, modifiers: ModifiersState, past: [&str; 3]) -> PlayResult {
        let left = self
            .stage
            .tab(self.key_steps(Key::Named(NamedKey::Tab), modifiers))?;
        self.settle_now();
        let [key, end, instead] = past;
        match left {
            false => Ok(()),
            true => Err(PlayError::new(format!(
                "{key} left the {} past its {end} control: what comes next is its host's; start from a control inside, or use {instead}",
                self.stage.name()
            ))),
        }
    }

    pub(crate) fn settle_now(&self) {
        self.stage.settle();
    }

    fn none_found(&self, query: &Query, snapshot: &[AccessNode]) -> PlayError {
        let reads = match platform_core::accessibility::transcript(snapshot) {
            transcript if transcript.is_empty() => String::from("nothing"),
            transcript => transcript,
        };
        PlayError::new(format!(
            "found no {query}; the {} reads:\n{reads}",
            self.stage.name()
        ))
    }
}

impl<V> fmt::Debug for Visitor<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Visitor")
            .field("on", &self.stage.name())
            .field("steps", &self.steps.len())
            .finish_non_exhaustive()
    }
}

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

/// The widest strip of a surface of `size` beside `rect`, left of it, right of it, above or below; `None` when `rect` leaves no whole pixel on any side.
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

pub(super) fn describe(node: &AccessNode) -> String {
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
#[path = "visitor.test.rs"]
mod tests;
