//! [`StepsContext`]: the membership a [`steps`](crate::steps) gives the [`step`](crate::step)s it holds, through which each joins it, and what the steps tell their caller of where the person is: [`StepsProgress`] and each [`StepStatus`].

use std::cell::Cell;
use std::rc::Rc;

use telar::focus::{self, FocusId};
use telar::motion::{Animated, plays_instantly};
use telar::{
    Binding, ControlSize, Handler, Membership, Memo, Reactive, RwSignal, after_settle, effect,
    memo, on_cleanup, signal,
};

use crate::forms::form::context::FormContext;

/// Where a step stands for the person answering the steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    /// Not reached yet: after every step the person has had in view.
    NotReached,
    /// Reached, and nothing in it is wrong now, or, for the step in view, nothing wrong in it shows yet: passed with Next, resumed past, or in view and not yet told wrong.
    Answered,
    /// Passed with Skip, left unanswered on purpose, and not checked when the steps are submitted.
    Skipped,
    /// Reached, and something in it is wrong: a required control holding nothing, or an error its fields or the step itself say. The step in view is invalid only once what is wrong in it shows, as its controls are: once the person left a wrong field in it or pressed Next on it.
    Invalid,
    /// Left out because it does not apply to the answers given before it: out of the order and the count.
    LeftOut,
}

/// Where the person is in a [`steps`](crate::steps), which the steps keep up to date in the signal handed to their `track_progress`, for a caller that draws a progress of its own or holds Next until a step is answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepsProgress {
    /// The step in view, counted among every `step` written in the steps, from 0: what the steps' `value` holds.
    pub current: usize,
    /// Where the step in view stands among the steps that apply, from 1: the 2 of "Step 2 of 5".
    pub number: usize,
    /// How many steps apply: the 5 of "Step 2 of 5".
    pub total: usize,
    /// Each step's status, one for every `step` written in the steps, in their order.
    pub steps: Vec<StepStatus>,
}

/// One step, as the steps it joined read it.
#[derive(Clone)]
pub(crate) struct Joined {
    id: usize,
    pub(crate) form: FormContext,
    applies: Reactive<bool>,
    optional: Reactive<bool>,
    focus: RwSignal<Option<FocusId>>,
}

impl Joined {
    /// A step known to the steps as `id`, whose fields enroll with `form`, which applies while `applies` reads true, may be skipped while `optional` does, and holds the keyboard by the id its box writes into `focus`.
    pub(crate) fn new(
        id: usize,
        form: FormContext,
        applies: Reactive<bool>,
        optional: Reactive<bool>,
        focus: RwSignal<Option<FocusId>>,
    ) -> Self {
        Self {
            id,
            form,
            applies,
            optional,
            focus,
        }
    }
}

/// Where the keyboard goes once a step comes into view.
#[derive(Clone, Copy)]
enum Arrival {
    /// Onto the step itself, which a reader hears by its title and description.
    Step,
    /// Onto the first control in it that is wrong, every error of it shown.
    Errors,
}

/// What the steps do when the person acts on them.
pub(crate) struct Handlers {
    pub(crate) on_change: Option<Handler<fn(usize)>>,
    pub(crate) on_submit: Option<Handler>,
    pub(crate) on_reset: Option<Handler>,
    pub(crate) next_disabled: Reactive<bool>,
    pub(crate) loading: Reactive<bool>,
}

/// The state of one [`steps`](crate::steps): the steps joined to it, the one in view, how far the person has come and which steps they skipped.
pub(crate) struct Steps {
    joined: RwSignal<Vec<Joined>>,
    next_id: Cell<usize>,
    current: Binding<usize>,
    start: usize,
    furthest: RwSignal<usize>,
    skipped: RwSignal<Vec<usize>>,
    sent: RwSignal<bool>,
    in_view: Memo<Option<usize>>,
    arrival: Animated<f32>,
    forward: RwSignal<bool>,
    handlers: Handlers,
    pub(crate) size: ControlSize,
}

/// The membership a [`steps`](crate::steps) gives the [`step`](crate::step)s it holds, which each finds as it builds and joins.
#[derive(Clone, Membership)]
pub(crate) struct StepsContext {
    pub(crate) steps: Rc<Steps>,
}

impl Steps {
    /// The steps showing the step `current` holds, as large as `size`, answering the person through `handlers`.
    pub(crate) fn new(current: Binding<usize>, size: ControlSize, handlers: Handlers) -> Rc<Self> {
        let joined: RwSignal<Vec<Joined>> = signal(Vec::new());
        let start = current.peek();
        let in_view = memo({
            let current = current.clone();
            move || {
                let at = current.get();
                joined.with(|joined| {
                    let applies = |index: &usize| joined[*index].applies.get();
                    (at..joined.len())
                        .find(applies)
                        .or_else(|| (0..at.min(joined.len())).rev().find(applies))
                })
            }
        });
        let steps = Rc::new(Self {
            joined,
            next_id: Cell::new(0),
            current,
            start,
            furthest: signal(start),
            skipped: signal(Vec::new()),
            sent: signal(false),
            in_view,
            arrival: Animated::new(1.0, crate::shared::motion::unfolding()),
            forward: signal(true),
            handlers,
            size,
        });
        steps.follow();
        steps
    }

    fn follow(self: &Rc<Self>) {
        let (in_view, furthest, arrival, forward) =
            (self.in_view, self.furthest, self.arrival, self.forward);
        let last = Cell::new(None::<usize>);
        effect(move || {
            let Some(now) = in_view.get() else {
                return;
            };
            if now > furthest.peek() {
                furthest.set(now);
            }
            if let Some(before) = last.replace(Some(now))
                && before != now
            {
                forward.set(now > before);
                // Under reduced motion the step is put in place at once rather than drawn once where the motion would begin.
                if !plays_instantly() {
                    arrival.jump(0.0);
                    arrival.retarget(1.0);
                }
            }
        });
        let first_wrong = {
            let steps = Rc::clone(self);
            memo(move || steps.first_wrong(None))
        };
        let steps = Rc::clone(self);
        effect(move || {
            if let Some(at) = first_wrong.get()
                && steps.sent.peek()
            {
                steps.sent.set(false);
                steps.go(at, Arrival::Errors);
            }
        });
    }

    /// A new id for a step about to join.
    pub(crate) fn next_id(&self) -> usize {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    /// Counts the step `step` in, after every step joined before it, until it is cleaned up.
    pub(crate) fn join(&self, step: Joined) {
        let id = step.id;
        self.joined.update(|joined| joined.push(step));
        let joined = self.joined;
        on_cleanup(move || {
            if joined.is_alive() {
                joined.update(|joined| joined.retain(|step| step.id != id));
            }
        });
    }

    fn index_of(&self, id: usize) -> Option<usize> {
        self.joined
            .with(|joined| joined.iter().position(|step| step.id == id))
    }

    fn applying(&self) -> Vec<usize> {
        self.joined.with(|joined| {
            (0..joined.len())
                .filter(|&index| joined[index].applies.get())
                .collect()
        })
    }

    /// The step in view, among every step joined, or `None` while none applies.
    pub(crate) fn in_view(&self) -> Option<usize> {
        self.in_view.get()
    }

    /// Whether the step `id` is the one in view now.
    pub(crate) fn shows(&self, id: usize) -> bool {
        self.in_view().is_some() && self.in_view() == self.index_of(id)
    }

    fn before(&self) -> Option<usize> {
        let at = self.in_view()?;
        self.applying().into_iter().rev().find(|&index| index < at)
    }

    fn after(&self) -> Option<usize> {
        let at = self.in_view()?;
        self.applying().into_iter().find(|&index| index > at)
    }

    /// Whether a step that applies stands before the one in view, which Previous goes back to.
    pub(crate) fn has_previous(&self) -> bool {
        self.before().is_some()
    }

    /// Whether the step in view is the last that applies, which Submit ends in place of Next.
    pub(crate) fn at_last(&self) -> bool {
        self.in_view().is_some() && self.after().is_none()
    }

    /// Whether the step in view may be skipped.
    pub(crate) fn may_skip(&self) -> bool {
        self.in_view
            .get()
            .is_some_and(|at| self.joined.with(|joined| joined[at].optional.get()))
    }

    fn step(&self, index: usize) -> Option<Joined> {
        self.joined.with(|joined| joined.get(index).cloned())
    }

    fn status(&self, index: usize) -> StepStatus {
        let Some(step) = self.step(index) else {
            return StepStatus::NotReached;
        };
        if !step.applies.get() {
            StepStatus::LeftOut
        } else if self.skipped.with(|skipped| skipped.contains(&step.id)) {
            StepStatus::Skipped
        } else if index > self.furthest.get() {
            StepStatus::NotReached
        } else if self.tells_wrong(index, &step) {
            StepStatus::Invalid
        } else {
            StepStatus::Answered
        }
    }

    /// Whether the reached step at `index` is told wrong: the step in view once what is wrong in it shows, any other while anything in it is wrong.
    fn tells_wrong(&self, index: usize, step: &Joined) -> bool {
        if self.in_view() == Some(index) {
            step.form.shows_wrong()
        } else {
            step.form.wrong()
        }
    }

    /// Where the person is now, read as it changes.
    pub(crate) fn progress(&self) -> StepsProgress {
        let applying = self.applying();
        let current = self.in_view().unwrap_or(0);
        StepsProgress {
            current,
            number: applying.iter().filter(|&&index| index <= current).count(),
            total: applying.len(),
            steps: (0..self.joined.with(Vec::len))
                .map(|index| self.status(index))
                .collect(),
        }
    }

    /// The first step that applies, is not skipped, has been reached and holds something wrong now, shown or not, passing over `but`.
    fn first_wrong(&self, but: Option<usize>) -> Option<usize> {
        self.applying().into_iter().find(|&index| {
            Some(index) != but
                && matches!(
                    self.status(index),
                    StepStatus::Answered | StepStatus::Invalid
                )
                && self.step(index).is_some_and(|step| step.form.wrong())
        })
    }

    /// The motion the step in view arrives with: how far it has come in, from 0 to 1.
    pub(crate) fn arrival(&self) -> f32 {
        self.arrival.get()
    }

    /// Whether the step in view came after the one before it, so it arrives from the end of the line rather than its start.
    pub(crate) fn came_forward(&self) -> bool {
        self.forward.get()
    }

    fn sending(&self) -> bool {
        self.handlers.loading.get()
    }

    fn go(&self, to: usize, arrival: Arrival) {
        self.sent.set(false);
        if self.current.set_if_changed(to)
            && let Some(on_change) = &self.handlers.on_change
        {
            on_change.run(to);
        }
        let Some(step) = self.step(to) else {
            return;
        };
        // The step is shown by this frame's styles, so the keyboard goes there once they are settled.
        after_settle(move || match arrival {
            Arrival::Step => {
                if let Some(id) = step.focus.peek() {
                    focus::pass_to(id);
                }
            }
            Arrival::Errors => step.form.reveal(),
        });
    }

    /// Checks the step in view, as Next does: what is wrong in it shows, and the keyboard goes to the first control that is; with nothing wrong, it is passed.
    pub(crate) fn next(&self) {
        if let Some(step) = self.in_view().and_then(|at| self.step(at)) {
            step.form.submit();
        }
    }

    /// The step `id` was checked with nothing wrong in it: goes on to the next step that applies, or, past the last, submits the steps.
    pub(crate) fn passed(&self, id: usize) {
        if self.handlers.next_disabled.get()
            || self.sending()
            || self.index_of(id) != self.in_view()
        {
            return;
        }
        self.skipped
            .update(|skipped| skipped.retain(|at| *at != id));
        self.go_on();
    }

    /// Leaves the step in view unanswered on purpose and goes on as Next would, without checking it.
    pub(crate) fn skip(&self) {
        let Some(step) = self.in_view().and_then(|at| self.step(at)) else {
            return;
        };
        if self.sending() {
            return;
        }
        self.skipped.update(|skipped| {
            if !skipped.contains(&step.id) {
                skipped.push(step.id);
            }
        });
        self.go_on();
    }

    fn go_on(&self) {
        match self.after() {
            Some(next) => self.go(next, Arrival::Step),
            None => self.finish(),
        }
    }

    /// Goes back to the step before the one in view, checking nothing.
    pub(crate) fn previous(&self) {
        if let Some(before) = self.before() {
            self.go(before, Arrival::Step);
        }
    }

    fn finish(&self) {
        if let Some(wrong) = self.first_wrong(self.in_view()) {
            self.go(wrong, Arrival::Errors);
            return;
        }
        self.sent.set(true);
        if let Some(on_submit) = &self.handlers.on_submit {
            on_submit.run();
        }
    }

    /// Starts the steps over from the step they opened at: nothing skipped, nothing past it reached and no error shown, then runs `on_reset`, which puts the answers back.
    pub(crate) fn reset(&self) {
        self.skipped.set(Vec::new());
        self.furthest.set(self.start);
        for step in self.joined.peek() {
            step.form.start_over();
        }
        self.go(self.start, Arrival::Step);
        if let Some(on_reset) = &self.handlers.on_reset {
            on_reset.run();
        }
    }
}
