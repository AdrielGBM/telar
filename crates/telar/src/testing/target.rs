//! What a [`Visitor`] points at: the node it found, brought into view, the point of it a hand would go to, and whether what it does there reaches the node.

use platform_headless::{FingerStep, PointerStep, SeatStep};
use ui_core::accessibility::Located;
use ui_core::{MIN_TARGET, Place, Reveal, Taker, TracedEvent, trace_pointer};

use crate::{AccessNode, FocusId, PointerButton, PressCount, Rect, testing};

use super::visitor::describe;
use super::{PlayError, PlayResult, Query, Visitor};

/// How many times the pointer goes after a node that moves away as it reaches it.
const CHASES: usize = 4;

/// A node of the surface as it was when it was looked for, with some of it in view.
pub(super) struct Target {
    query: Query,
    located: Vec<Located>,
    at: usize,
    /// The part of the node that shows.
    pub(super) shown: Rect,
    /// The middle of that part.
    pub(super) point: (f64, f64),
}

impl Target {
    pub(super) fn node(&self) -> &AccessNode {
        &self.located[self.at].node
    }

    fn place(&self) -> &Place {
        &self.located[self.at].place
    }

    /// The id the keyboard finds the node by, where it is one a person types into.
    fn field(&self) -> Option<FocusId> {
        let node = self.node();
        node.id
            .filter(|_| node.supports.set_selection)
            .map(|id| id.id)
    }

    /// Whether enough of the node shows for a hand to land on.
    fn shows_enough(&self) -> bool {
        let whole = self.node().rect;
        let enough = |shown: f32, whole: f32| shown >= whole.min(MIN_TARGET);
        enough(self.shown.width, whole.width) && enough(self.shown.height, whole.height)
    }

    /// Whether `taker` may yet hand the keyboard on to the node, a field: only a press tells.
    fn may_be_handed_on_by(&self, taker: &Taker) -> bool {
        self.field().is_some() && self.called(taker).is_none()
    }

    /// What a reader calls `taker` by, where it is told of it.
    fn called(&self, taker: &Taker) -> Option<&AccessNode> {
        let places = self.located.iter().map(|located| &located.place);
        taker
            .called(self.place(), places)
            .map(|at| &self.located[at].node)
    }

    /// Why nothing done at `point` reached the node, `taker` having taken it.
    fn covered(&self, taker: &Taker, (x, y): (f64, f64)) -> PlayError {
        let over = self
            .called(taker)
            .map(describe)
            .unwrap_or_else(|| String::from("a box no reader is told of"));
        PlayError::new(format!(
            "{} is covered: at ({x:.0}, {y:.0}) {over} takes the pointer",
            self.query
        ))
    }
}

fn holds(rect: Rect, (x, y): (f64, f64)) -> bool {
    rect.contains(x as f32, y as f32)
}

impl<V> Visitor<V> {
    /// The node `query` matches, among all the surface holds.
    fn located(&self, query: &Query) -> Result<(Vec<Located>, usize), PlayError> {
        let located = self.stage.located();
        let nodes: Vec<AccessNode> = located.iter().map(|found| found.node.clone()).collect();
        let at = self.only(query, &nodes)?;
        Ok((located, at))
    }

    /// The node `query` matches where it stands now, or `None` where no part of it shows.
    fn standing(&self, query: &Query) -> Result<Option<Target>, PlayError> {
        let (located, at) = self.located(query)?;
        Ok(located[at].place.in_view.map(|shown| Target {
            query: query.clone(),
            located,
            at,
            shown,
            point: testing::center(shown),
        }))
    }

    /// The node `query` matches, scrolled into view first where too little of it shows for a hand to land on.
    pub(super) fn in_view(&self, query: &Query) -> Result<Target, PlayError> {
        match self.standing(query)? {
            Some(target) if target.shows_enough() => Ok(target),
            _ => self.revealed(query, Reveal::Nearest),
        }
    }

    /// The node `query` matches once every scroll it sits in has moved as `reveal` says: an error where that shows no part of it.
    fn revealed(&self, query: &Query, reveal: Reveal) -> Result<Target, PlayError> {
        let (located, at) = self.located(query)?;
        self.stage.within(|| located[at].reveal(reveal));
        self.settle_now();
        let size = self.stage.size();
        self.standing(query)?.ok_or_else(|| {
            PlayError::new(format!(
                "{query} is out of view, and no scroll brings it onto the {}×{} {}; give it a `viewport` or a `resize` that holds it",
                size.width, size.height, self.stage.name()
            ))
        })
    }

    /// The node `query` matches with the pointer moved onto it, [in view](Self::in_view), and whatever that move changes settled. Where something lies over the node, as a header does that stays put while rows scroll under it, it is scrolled to the middle of its view before it is refused.
    pub(super) fn aim(&self, query: &Query) -> Result<Target, PlayError> {
        let mut target = self.in_view(query)?;
        if self.point_at_target(&target, target.point).is_err() {
            target = self.revealed(query, Reveal::Centered)?;
            self.point_at_target(&target, target.point)?;
        }
        for _ in 0..CHASES {
            self.settle_now();
            let point = target.point;
            let Some(now) = self.standing(query).unwrap_or_default() else {
                return Ok(target);
            };
            target = now;
            if holds(target.shown, point) {
                target.point = point;
                return Ok(target);
            }
            self.point_at_target(&target, target.point)?;
        }
        Err(PlayError::new(format!(
            "{query} moves away each time the pointer reaches it"
        )))
    }

    /// [`aim`](Self::aim), at what a disabled control does not answer.
    pub(super) fn aim_enabled(&self, query: &Query) -> Result<Target, PlayError> {
        match self.find(query)?.enabled {
            true => self.aim(query),
            false => Err(PlayError::new(format!("{query} is disabled"))),
        }
    }

    /// `target` as it stands now with the pointer still where it is, or as it was where it is no longer found.
    pub(super) fn still_under(&self, target: Target) -> Target {
        let point = target.point;
        match self.standing(&target.query) {
            Ok(Some(now)) => Target { point, ..now },
            _ => target,
        }
    }

    /// Does `step`, which sends `event` at `point`, and fails where something else than `target` took it.
    fn reach(
        &self,
        target: &Target,
        point: (f64, f64),
        event: TracedEvent,
        step: SeatStep,
    ) -> PlayResult {
        let (done, trace) = trace_pointer(event, || self.stage.perform(vec![step]));
        done?;
        match trace.taker(target.place()) {
            Some(taker) if event == TracedEvent::Press || !target.may_be_handed_on_by(&taker) => {
                Err(target.covered(&taker, point))
            }
            _ => Ok(()),
        }
    }

    /// Moves the pointer onto `target`, at `point`.
    pub(super) fn point_at_target(&self, target: &Target, point: (f64, f64)) -> PlayResult {
        let (x, y) = point;
        let surface = self.stage.id();
        let step = PointerStep::Move { surface, x, y }.into();
        self.reach(target, point, TracedEvent::Move, step)
    }

    /// Turns the wheel over `target` by `dx`, `dy`, toward the end of what it scrolls.
    pub(super) fn turn_wheel(&self, target: &Target, dx: f32, dy: f32) -> PlayResult {
        let (x, y) = target.point;
        let turn = PointerStep::Turn {
            surface: self.stage.id(),
            x,
            y,
            delta: platform_core::ScrollDelta::Pixels { x: -dx, y: -dy },
        };
        self.reach(target, target.point, TracedEvent::Wheel, turn.into())
    }

    fn press_step(
        &self,
        target: &Target,
        button: PointerButton,
        count: Option<PressCount>,
    ) -> SeatStep {
        let (x, y) = target.point;
        PointerStep::Press {
            surface: self.stage.id(),
            x,
            y,
            button,
            count,
        }
        .into()
    }

    /// Puts the primary button down on `target`, where the pointer is. One that lands on something else is let go of beside the surface, where it presses nothing.
    pub(super) fn button_down(&self, target: &Target) -> PlayResult {
        let press = self.press_step(target, PointerButton::Primary, Some(PressCount::ONE));
        self.reach(target, target.point, TracedEvent::Press, press)
            .inspect_err(|_| self.let_go_beside())
    }

    fn let_go_beside(&self) {
        let (x, y) = BESIDE;
        let surface = self.stage.id();
        // The step has failed already, and says why.
        let _ = self.stage.perform(vec![
            PointerStep::Move { surface, x, y }.into(),
            PointerStep::Release.into(),
            PointerStep::Leave.into(),
        ]);
    }

    /// Lands a finger on the node `query` matches, as [`aim`](Self::aim) moves the pointer onto it.
    pub(super) fn finger_onto(&self, query: &Query) -> PlayResult {
        let target = self.in_view(query)?;
        self.finger_down(&target)
            .or_else(|_| self.finger_down(&self.revealed(query, Reveal::Centered)?))
    }

    /// Lands a finger on `target`. One that lands on something else is lifted beside the surface, where it taps nothing.
    fn finger_down(&self, target: &Target) -> PlayResult {
        let (x, y) = target.point;
        let surface = self.stage.id();
        let land = FingerStep::Land { surface, x, y };
        self.reach(target, target.point, TracedEvent::Press, land.into())
            .inspect_err(|_| {
                let (x, y) = BESIDE;
                let away = FingerStep::Move { x, y };
                let _ = self
                    .stage
                    .perform(vec![away.into(), FingerStep::Lift.into()]);
            })
    }

    /// Presses and releases `button` on `target`. A box no reader is told of that hands a field the keyboard for the press, as the cells drawn over a code do, is the field to a person.
    pub(super) fn press_with_button(
        &self,
        target: &Target,
        button: PointerButton,
        count: Option<PressCount>,
    ) -> PlayResult {
        let (pressed, press) = trace_pointer(TracedEvent::Press, || {
            self.stage
                .perform(vec![self.press_step(target, button, count)])
        });
        pressed?;
        let release = || self.stage.perform(vec![PointerStep::Release.into()]);
        let Some(taker) = press.taker(target.place()) else {
            return release();
        };
        if let Some(field) = target
            .field()
            .filter(|_| target.may_be_handed_on_by(&taker))
        {
            let (released, release) = trace_pointer(TracedEvent::Press, release);
            released?;
            if press.gave_keyboard_to(field) || release.gave_keyboard_to(field) {
                return Ok(());
            }
        } else {
            self.let_go_beside();
        }
        Err(target.covered(&taker, target.point))
    }

    /// Presses and releases the primary button on `target`, counted as press `count` of a run.
    pub(super) fn press_at(&self, target: &Target, count: PressCount) -> PlayResult {
        self.press_with_button(target, PointerButton::Primary, Some(count))
    }
}

/// A point on no surface, where a hand takes what it should not have pressed.
const BESIDE: (f64, f64) = (-1.0, -1.0);
