//! What becomes of one entry of the cache: a pure step from where it stands and what happened to where it stands next and what is to be done about its request.

use std::time::Duration;

use crate::{Activity, Retry};

const BACKOFF_BASE: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);

/// When one kind of resource is asked for again, retried and forgotten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rules {
    /// `None` for data that does not age.
    pub(crate) fresh_for: Option<Duration>,
    pub(crate) every: Option<Duration>,
    pub(crate) unused_for: Duration,
    pub(crate) retries: u32,
    pub(crate) needs_network: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            fresh_for: Some(Duration::from_secs(30)),
            every: None,
            unused_for: Duration::from_secs(5 * 60),
            retries: 3,
            needs_network: true,
        }
    }
}

/// What happened to an entry. `is_old` says whether the data it holds is past the time it is fresh for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Observed {
        is_old: bool,
    },
    Released,
    Returned {
        is_old: bool,
    },
    Connected {
        is_old: bool,
    },
    Disconnected,
    Shown,
    Hidden,
    PollDue,
    RestOver,
    Unused,
    Refreshed,
    Invalidated,
    Landed,
    Failed(Retry),
    /// The request ended with no answer: it panicked, or its task was ended by somebody else.
    Broke,
    /// Data was written into the entry.
    Given,
    Cleared,
}

/// What a step asks for: the request, or the rest before its next try, given up, and then what follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Next {
    pub(crate) gives_up: bool,
    pub(crate) then: Option<Then>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    Start,
    Rest(Duration),
    Forget,
}

impl Next {
    const NOTHING: Self = Self {
        gives_up: false,
        then: None,
    };
    const GIVE_UP: Self = Self {
        gives_up: true,
        then: None,
    };

    fn with(then: Then) -> Self {
        Self {
            gives_up: false,
            then: Some(then),
        }
    }
}

/// Where the asking stands, and how many times in a row it failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Request {
    #[default]
    None,
    Running {
        failures: u32,
    },
    Resting {
        failures: u32,
    },
    /// Held back until there is a network.
    Held {
        failures: u32,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Life {
    is_observed: bool,
    has_data: bool,
    /// Whether the entry is to be asked for again whatever its age: it was invalidated, or the last request came to nothing.
    is_outdated: bool,
    is_offline: bool,
    is_hidden: bool,
    request: Request,
}

impl Life {
    pub(crate) fn new(is_offline: bool, is_hidden: bool) -> Self {
        Self {
            is_offline,
            is_hidden,
            ..Self::default()
        }
    }

    pub(crate) fn step(&mut self, event: Event, rules: &Rules) -> Next {
        match event {
            Event::Observed { is_old } => {
                self.is_observed = true;
                self.ask_if_due(is_old)
            }
            Event::Returned { is_old } => self.ask_if_due(is_old),
            Event::Connected { is_old } => {
                self.is_offline = false;
                match self.request {
                    Request::Held { failures } => self.start(failures),
                    _ => self.ask_if_due(is_old),
                }
            }
            Event::Disconnected => {
                self.is_offline = true;
                Next::NOTHING
            }
            Event::Shown => {
                self.is_hidden = false;
                Next::NOTHING
            }
            Event::Hidden => {
                self.is_hidden = true;
                Next::NOTHING
            }
            Event::PollDue if self.polls(rules) => self.start(0),
            Event::PollDue => Next::NOTHING,
            Event::RestOver => match self.request {
                Request::Resting { failures } => self.start(failures),
                _ => Next::NOTHING,
            },
            Event::Refreshed => match self.request {
                Request::Running { .. } => Next::NOTHING,
                _ if self.is_observed => self.start(0),
                _ => Next::NOTHING,
            },
            Event::Invalidated => {
                self.is_outdated = true;
                match self.is_observed {
                    // The answer on its way may have been written before what it is told of now.
                    true => self.start(0),
                    false => Next::NOTHING,
                }
            }
            Event::Landed => {
                self.hold_data();
                Next::NOTHING
            }
            Event::Failed(retry) => self.fail(retry, rules),
            Event::Broke => {
                self.request = Request::None;
                self.is_outdated = true;
                Next::NOTHING
            }
            Event::Given => {
                let gives_up = self.is_under_way();
                self.hold_data();
                Next {
                    gives_up,
                    then: None,
                }
            }
            Event::Released => {
                self.is_observed = false;
                let gives_up = self.is_under_way();
                self.request = Request::None;
                Next {
                    gives_up,
                    then: (!self.has_data).then_some(Then::Forget),
                }
            }
            Event::Unused if !self.is_observed => Next::with(Then::Forget),
            Event::Unused => Next::NOTHING,
            Event::Cleared => {
                self.has_data = false;
                match self.is_observed {
                    true => self.start(0),
                    false => Next::with(Then::Forget),
                }
            }
        }
    }

    fn hold_data(&mut self) {
        self.has_data = true;
        self.is_outdated = false;
        self.request = Request::None;
    }

    /// Whether what is held is not worth showing without asking again.
    pub(crate) fn is_due(&self, is_old: bool) -> bool {
        !self.has_data || self.is_outdated || is_old
    }

    fn ask_if_due(&mut self, is_old: bool) -> Next {
        match self.is_observed && !self.is_asking() && self.is_due(is_old) {
            true => self.start(0),
            false => Next::NOTHING,
        }
    }

    /// Asks anew, giving up on what was being asked.
    fn start(&mut self, failures: u32) -> Next {
        let next = match self.is_under_way() {
            true => Next::GIVE_UP,
            false => Next::NOTHING,
        };
        if self.is_offline {
            self.request = Request::Held { failures };
            return next;
        }
        self.request = Request::Running { failures };
        Next {
            then: Some(Then::Start),
            ..next
        }
    }

    fn fail(&mut self, retry: Retry, rules: &Rules) -> Next {
        let Request::Running { failures } = self.request else {
            return Next::NOTHING;
        };
        let failures = failures + 1;
        let rest = match retry {
            Retry::Backoff => backoff(failures),
            Retry::After(rest) => rest,
            Retry::Never => return self.run_out(),
        };
        if failures > rules.retries {
            return self.run_out();
        }
        self.request = Request::Resting { failures };
        Next::with(Then::Rest(rest))
    }

    fn run_out(&mut self) -> Next {
        self.request = Request::None;
        self.is_outdated = true;
        Next::NOTHING
    }

    /// Whether the entry is being asked for, be it a request, the rest before its next try or the wait for a network.
    pub(crate) fn is_asking(&self) -> bool {
        self.request != Request::None
    }

    /// Whether there is a request, or a rest before one, to give up on.
    fn is_under_way(&self) -> bool {
        matches!(
            self.request,
            Request::Running { .. } | Request::Resting { .. }
        )
    }

    /// Whether the rest before the next try stands still.
    pub(crate) fn rest_is_paused(&self) -> bool {
        self.is_offline
    }

    /// Whether it waits to be asked for again by the clock.
    pub(crate) fn polls(&self, rules: &Rules) -> bool {
        rules.every.is_some() && self.is_observed && !self.is_hidden && !self.is_asking()
    }

    pub(crate) fn is_unused(&self) -> bool {
        !self.is_observed
    }

    pub(crate) fn activity(&self) -> Activity {
        match self.request {
            Request::None => Activity::Idle,
            Request::Held { .. } => Activity::Waiting,
            Request::Resting { .. } if self.is_offline => Activity::Waiting,
            Request::Running { failures: 0 } => Activity::Fetching,
            Request::Running { failures } | Request::Resting { failures } => {
                Activity::Retrying { failures }
            }
        }
    }
}

/// How long to rest after the `failures`th failure in a row.
fn backoff(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    BACKOFF_BASE.saturating_mul(1 << doublings).min(BACKOFF_MAX)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "life.model.test.rs"]
mod model_tests;
