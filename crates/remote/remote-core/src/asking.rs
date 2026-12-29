//! [`Asking`]: where a request stands, tried again by itself and held back while there is no network. The same for what is read and for what is written.

use std::time::Duration;

use crate::{Activity, Retry};

/// How many times in a row something is tried again by itself, and how long it rests before each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tries {
    /// How many tries follow the first, `None` for as many as it takes.
    pub limit: Option<u32>,
    /// The rest before the first of them, which doubles before each one after it.
    pub rest: Duration,
    /// The longest it comes to rest.
    pub longest_rest: Duration,
}

impl Tries {
    pub(crate) const fn at_most(limit: u32) -> Self {
        Self {
            limit: Some(limit),
            rest: Duration::from_secs(1),
            longest_rest: Duration::from_secs(30),
        }
    }

    /// How long to rest after the `failures`th failure in a row, `None` for no more tries.
    fn rest_after(&self, failures: u32, retry: Retry) -> Option<Duration> {
        if self.limit.is_some_and(|limit| failures > limit) {
            return None;
        }
        match retry {
            Retry::Never => None,
            Retry::After(rest) => Some(rest),
            Retry::Backoff => {
                let doublings = failures.saturating_sub(1).min(31);
                Some(
                    self.rest
                        .saturating_mul(1 << doublings)
                        .min(self.longest_rest),
                )
            }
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
pub(crate) struct Asking {
    is_offline: bool,
    request: Request,
}

impl Asking {
    pub(crate) fn new(is_offline: bool) -> Self {
        Self {
            is_offline,
            request: Request::None,
        }
    }

    /// Asks anew. Answers whether there is a request to send, which with no network waits for one.
    pub(crate) fn start(&mut self) -> bool {
        self.ask(0)
    }

    fn ask(&mut self, failures: u32) -> bool {
        self.request = match self.is_offline {
            true => Request::Held { failures },
            false => Request::Running { failures },
        };
        !self.is_offline
    }

    /// Leaves a request on its way where it is: it may still answer.
    pub(crate) fn go_offline(&mut self) {
        self.is_offline = true;
    }

    /// Answers whether what waited for a network is to be sent.
    pub(crate) fn go_online(&mut self) -> bool {
        self.is_offline = false;
        match self.request {
            Request::Held { failures } => self.ask(failures),
            _ => false,
        }
    }

    /// Answers whether there is a request to send.
    pub(crate) fn end_rest(&mut self) -> bool {
        match self.request {
            Request::Resting { failures } => self.ask(failures),
            _ => false,
        }
    }

    /// Takes a request to have failed. Answers how long to rest before the next, `None` when none follows.
    pub(crate) fn fail(&mut self, retry: Retry, tries: &Tries) -> Option<Duration> {
        let Request::Running { failures } = self.request else {
            return None;
        };
        let failures = failures.saturating_add(1);
        let rest = tries.rest_after(failures, retry);
        self.request = match rest {
            Some(_) => Request::Resting { failures },
            None => Request::None,
        };
        rest
    }

    /// Takes what is on its way to have worked, so the next failure is the first.
    pub(crate) fn succeed(&mut self) {
        if self.is_running() {
            self.request = Request::Running { failures: 0 };
        }
    }

    pub(crate) fn end(&mut self) {
        self.request = Request::None;
    }

    /// Whether it is being asked for, be it a request, the rest before its next try or the wait for a network.
    pub(crate) fn is_asking(&self) -> bool {
        self.request != Request::None
    }

    pub(crate) fn is_running(&self) -> bool {
        matches!(self.request, Request::Running { .. })
    }

    /// Whether there is a request, or a rest before one, to give up on.
    pub(crate) fn is_under_way(&self) -> bool {
        self.is_running() || matches!(self.request, Request::Resting { .. })
    }

    /// Whether the rest before the next try stands still.
    pub(crate) fn rest_is_paused(&self) -> bool {
        self.is_offline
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
