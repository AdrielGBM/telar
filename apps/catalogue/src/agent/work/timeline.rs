//! An agent's work as it goes on: one clock every piece of it reads, held while the agent waits for an answer.

use std::time::Duration;

use telar::{RwSignal, Timer, batch, run_after, signal};
use telar_components::WorkStatus;

use crate::agent::parts::state::State;

const TICK: Duration = Duration::from_millis(100);
const APPROVAL_EXPIRES: Duration = Duration::from_secs(120);
const ANSWER_TAKES: Duration = Duration::from_millis(400);
const ELSEWHERE_TAKES: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub starts: Duration,
    pub lasts: Duration,
}

impl Stage {
    const fn new(starts: u64, lasts: u64) -> Self {
        Self {
            starts: Duration::from_millis(starts),
            lasts: Duration::from_millis(lasts),
        }
    }

    const fn ends(self) -> Duration {
        self.starts.saturating_add(self.lasts)
    }
}

pub const THINK: Stage = Stage::new(0, 2_000);
pub const LOOK: Stage = Stage::new(2_000, 1_500);
pub const READ: Stage = Stage::new(3_500, 1_000);
pub const REFUSED_CALL: Stage = Stage::new(4_500, 600);
pub const ARGUMENTS: Stage = Stage::new(5_100, 1_200);
pub const CALL: Stage = Stage::new(6_300, 1_200);
pub const ASK: Stage = Stage::new(7_500, 0);
pub const COMMAND: Stage = Stage::new(7_600, 3_000);
pub const TESTS: Stage = Stage::new(10_600, 3_000);
pub const DELEGATE: Stage = Stage::new(13_600, 2_400);
pub const WHOLE: Duration = DELEGATE.ends();

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    Waiting,
    Running(f32),
    Done,
    Stopped(f32),
}

impl Standing {
    pub fn has_begun(self) -> bool {
        self != Self::Waiting
    }

    pub fn is_running(self) -> bool {
        matches!(self, Self::Running(_))
    }

    pub fn share(self) -> f32 {
        match self {
            Self::Waiting => 0.0,
            Self::Running(share) | Self::Stopped(share) => share,
            Self::Done => 1.0,
        }
    }

    pub fn state(self) -> State {
        match self {
            Self::Waiting => WorkStatus::Pending.into(),
            Self::Running(_) => WorkStatus::Running.into(),
            Self::Done => WorkStatus::Done.into(),
            Self::Stopped(_) => State::Stopped,
        }
    }

    pub fn status(self) -> WorkStatus {
        self.state().status()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Publish,
    Install,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Allowed,
    Denied,
    Expired,
    AllowedElsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Approval {
    Asked,
    Sending(Answer),
    Answered(Answer),
}

#[derive(Clone, Copy)]
pub struct Work {
    elapsed: RwSignal<Duration>,
    stopped: RwSignal<bool>,
    approvals: RwSignal<[(Request, Approval); 3]>,
    ticking: RwSignal<Option<Timer>>,
    expiring: RwSignal<Option<Timer>>,
    sending: RwSignal<Vec<Timer>>,
}

impl Work {
    /// Work that has gone on for `elapsed`, with whatever was asked by then allowed.
    pub fn at(elapsed: Duration) -> Self {
        let is_past_asking = elapsed > ASK.starts;
        let approval = match is_past_asking {
            true => Approval::Answered(Answer::Allowed),
            false => Approval::Asked,
        };
        let work = Self {
            elapsed: signal(elapsed),
            stopped: signal(false),
            approvals: signal(
                [Request::Publish, Request::Install, Request::Delete]
                    .map(|request| (request, approval)),
            ),
            ticking: signal(None),
            expiring: signal(None),
            sending: signal(Vec::new()),
        };
        if elapsed < WHOLE {
            work.go_on();
        }
        work
    }

    pub fn asking() -> Self {
        Self::at(ASK.starts)
    }

    pub fn open_elsewhere_too() -> Self {
        let work = Self::asking();
        let answered = run_after(ELSEWHERE_TAKES, move || {
            work.settle(Request::Publish, Answer::AllowedElsewhere);
        });
        work.sending.set(vec![answered]);
        work
    }

    pub fn standing(self, stage: Stage) -> Standing {
        let elapsed = self.elapsed.get();
        if elapsed < stage.starts || (stage == ASK && elapsed == stage.starts) {
            Standing::Waiting
        } else if elapsed >= stage.ends() {
            Standing::Done
        } else {
            let done = elapsed.saturating_sub(stage.starts);
            let share = done.as_secs_f32() / stage.lasts.as_secs_f32();
            match self.stopped.get() {
                true => Standing::Stopped(share),
                false => Standing::Running(share),
            }
        }
    }

    pub fn is_running(self) -> bool {
        !self.stopped.get() && self.elapsed.get() < WHOLE
    }

    pub fn is_stopped(self) -> bool {
        self.stopped.get()
    }

    pub fn approvals(self) -> Vec<(Request, Approval)> {
        match self.elapsed.get() >= ASK.starts {
            true => self.approvals.get().to_vec(),
            false => Vec::new(),
        }
    }

    pub fn open_requests(self) -> Vec<(Request, Approval)> {
        if self.stopped.get() {
            return Vec::new();
        }
        let mut approvals = self.approvals();
        approvals.retain(|(_, approval)| !matches!(approval, Approval::Answered(_)));
        approvals
    }

    fn go_on(self) {
        self.ticking
            .set(Some(run_after(TICK, move || self.advance())));
    }

    fn advance(self) {
        let next = self.elapsed.peek() + TICK;
        let waits = self.approvals.with(|approvals| {
            approvals
                .iter()
                .any(|(_, one)| !matches!(one, Approval::Answered(_)))
        });
        if next >= ASK.starts && waits {
            self.elapsed.set(ASK.starts);
            if self.expiring.with(Option::is_none) {
                self.expiring
                    .set(Some(run_after(APPROVAL_EXPIRES, move || self.expire())));
            }
            return;
        }
        self.elapsed.set(next.min(WHOLE));
        if next < WHOLE {
            self.go_on();
        }
    }

    /// Takes the person's answer, which reaches the agent a moment later; a second press meanwhile changes nothing.
    pub fn answer(self, request: Request, answer: Answer) {
        if self.approval(request) != Some(Approval::Asked) {
            return;
        }
        self.write(request, Approval::Sending(answer));
        let sent = run_after(ANSWER_TAKES, move || self.settle(request, answer));
        self.sending.update(|sending| sending.push(sent));
    }

    pub fn settle(self, request: Request, answer: Answer) {
        batch(|| {
            self.write(request, Approval::Answered(answer));
            if self.open_requests().is_empty() && !self.stopped.peek() {
                self.expiring.set(None);
                self.go_on();
            }
        });
    }

    fn expire(self) {
        for (request, approval) in self.approvals.peek() {
            if approval == Approval::Asked {
                self.settle(request, Answer::Expired);
            }
        }
    }

    fn approval(self, request: Request) -> Option<Approval> {
        let approvals = self.approvals.peek();
        let found = approvals.iter().find(|(asked, _)| *asked == request);
        found.map(|(_, approval)| *approval)
    }

    fn write(self, request: Request, to: Approval) {
        self.approvals.update(|approvals| {
            for (asked, approval) in approvals {
                if *asked == request {
                    *approval = to;
                }
            }
        });
    }

    pub fn stop(self) {
        batch(|| {
            self.stopped.set(true);
            self.ticking.set(None);
            self.expiring.set(None);
            self.sending.set(Vec::new());
        });
    }

    pub fn start_again(self) {
        batch(|| {
            self.stopped.set(false);
            self.sending.set(Vec::new());
            self.expiring.set(None);
            self.approvals.update(|approvals| {
                for (_, approval) in approvals {
                    *approval = Approval::Asked;
                }
            });
            self.elapsed.set(Duration::ZERO);
            self.go_on();
        });
    }
}
