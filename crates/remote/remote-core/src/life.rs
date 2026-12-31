//! What becomes of one entry of the cache: a pure step from where it stands and what happened to where it stands next and what is to be done about its request.

use std::time::Duration;

use crate::asking::{Asking, Tries};
use crate::{Activity, Retry};

/// When one kind of resource is asked for again, retried and forgotten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// How long what arrived is taken to be true, `None` for data that does not age.
    pub fresh_for: Option<Duration>,
    /// How often it is asked for by the clock while something reads it.
    pub every: Option<Duration>,
    /// How long it is kept once nothing reads it.
    pub unused_for: Duration,
    /// How it is tried again when it fails.
    pub tries: Tries,
    /// Whether it is no use asking while there is no network.
    pub needs_network: bool,
    /// Whether a failure that would answer the same is an answer like any other, true until it is invalidated, rather than something to ask again about the next time there is a reason to.
    pub accepts_refusals: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            fresh_for: Some(Duration::from_secs(30)),
            every: None,
            unused_for: Duration::from_secs(5 * 60),
            tries: Tries::at_most(3),
            needs_network: true,
            accepts_refusals: false,
        }
    }
}

/// What happened to an entry. `is_old` says whether the data it holds is past the time it is fresh for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Observed {
        is_old: bool,
    },
    /// Read by somebody who may read it many times a second, so one that failed is left as it is.
    Read,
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
    /// More was asked for beside what is held.
    Extended,
    Invalidated,
    /// What another run of the application left has been looked for. `is_old` says of what was found whether it is past the time it is fresh for or was out of date already, `None` where there was nothing.
    Looked {
        is_old: Option<bool>,
    },
    Landed,
    Failed(Retry),
    /// The request ended with no answer: it panicked, or its task was ended by somebody else.
    Broke,
    /// Data was written into the entry.
    Given,
    Cleared,
    /// What it shows was edited by a write the server has yet to answer.
    Drafted,
    /// The last of those writes was answered.
    Undrafted,
}

/// What a step asks for: the request, or the rest before its next try, given up, and then what follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Next {
    pub(crate) gives_up: bool,
    pub(crate) then: Option<Then>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    /// To look for what another run of the application left, before the request.
    LookUp,
    Start,
    Rest(Duration),
    Forget,
}

impl Next {
    const NOTHING: Self = Self {
        gives_up: false,
        then: None,
    };

    fn with(then: Then) -> Self {
        Self {
            gives_up: false,
            then: Some(then),
        }
    }
}

/// Whether what another run of the application left is looked for before anybody is asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LookUp {
    Ahead,
    UnderWay,
    #[default]
    Over,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Life {
    is_observed: bool,
    has_data: bool,
    /// Whether the entry is to be asked for again whatever its age: it was invalidated, or the last request came to nothing.
    is_outdated: bool,
    /// Whether the last request came to nothing, and nothing asked again since.
    has_failed: bool,
    is_hidden: bool,
    /// Whether it is not to be asked for yet: an answer that already holds a write under way would have it shown twice.
    is_drafted: bool,
    look_up: LookUp,
    asking: Asking,
}

impl Life {
    pub(crate) fn new(is_offline: bool, is_hidden: bool, looks_first: bool) -> Self {
        Self {
            asking: Asking::new(is_offline),
            is_hidden,
            look_up: match looks_first {
                true => LookUp::Ahead,
                false => LookUp::Over,
            },
            ..Self::default()
        }
    }

    pub(crate) fn step(&mut self, event: Event, rules: &Rules) -> Next {
        match event {
            Event::Observed { is_old } => {
                self.is_observed = true;
                self.ask_if_due(is_old)
            }
            Event::Read => {
                self.is_observed = true;
                match self.asks_when_read() {
                    true => self.start(),
                    false => Next::NOTHING,
                }
            }
            Event::Returned { is_old } => self.ask_if_due(is_old),
            Event::Connected { is_old } => {
                if self.asking.go_online() {
                    return Next::with(Then::Start);
                }
                self.ask_if_due(is_old)
            }
            Event::Disconnected => {
                self.asking.go_offline();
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
            Event::PollDue if self.polls(rules) => self.start(),
            Event::PollDue => Next::NOTHING,
            Event::RestOver => match self.asking.end_rest() {
                true => Next::with(Then::Start),
                false => Next::NOTHING,
            },
            Event::Refreshed if self.is_looking() => {
                self.is_outdated = true;
                Next::NOTHING
            }
            Event::Refreshed if self.is_observed && !self.asking.is_running() => self.start(),
            Event::Extended if self.is_observed && !self.is_asking() => self.start(),
            Event::Refreshed | Event::Extended => Next::NOTHING,
            Event::Invalidated => {
                self.is_outdated = true;
                self.has_failed = false;
                match self.is_observed {
                    // The answer on its way may have been written before what it is told of now.
                    true => self.start(),
                    false => Next::NOTHING,
                }
            }
            Event::Looked { .. } if !self.is_looking() => Next::NOTHING,
            Event::Looked { is_old } => {
                self.look_up = LookUp::Over;
                self.has_data = is_old.is_some();
                self.ask_if_due(is_old.unwrap_or(false))
            }
            Event::Landed => {
                self.hold_data();
                Next::NOTHING
            }
            Event::Failed(retry) => self.fail(retry, rules),
            Event::Broke => {
                self.asking.end();
                self.is_outdated = true;
                Next::NOTHING
            }
            Event::Given => {
                let gives_up = self.asking.is_under_way();
                self.hold_data();
                Next {
                    gives_up,
                    then: None,
                }
            }
            Event::Released => {
                self.is_observed = false;
                if self.is_looking() {
                    self.look_up = LookUp::Ahead;
                }
                let gives_up = self.asking.is_under_way();
                self.asking.end();
                Next {
                    gives_up,
                    then: (!self.holds_something(rules)).then_some(Then::Forget),
                }
            }
            Event::Unused if self.is_unused() => Next::with(Then::Forget),
            Event::Unused => Next::NOTHING,
            Event::Cleared => {
                self.is_drafted = false;
                self.has_data = false;
                self.has_failed = false;
                self.look_up = LookUp::Over;
                match self.is_observed {
                    true => self.start(),
                    false => Next::with(Then::Forget),
                }
            }
            Event::Drafted => {
                self.is_drafted = true;
                self.is_outdated |= self.is_asking();
                let gives_up = self.asking.is_under_way();
                self.asking.end();
                Next {
                    gives_up,
                    then: None,
                }
            }
            Event::Undrafted => {
                self.is_drafted = false;
                self.ask_if_due(false)
            }
        }
    }

    fn hold_data(&mut self) {
        self.look_up = LookUp::Over;
        self.has_data = true;
        self.is_outdated = false;
        self.has_failed = false;
        self.asking.end();
    }

    /// Whether there is anything worth keeping once nobody reads it.
    fn holds_something(&self, rules: &Rules) -> bool {
        self.has_data || (rules.accepts_refusals && self.has_failed && !self.is_outdated)
    }

    /// Whether what is held is not worth showing without asking again.
    pub(crate) fn is_due(&self, is_old: bool) -> bool {
        self.is_outdated || is_old || !(self.has_data || self.has_failed)
    }

    /// Whether a read is what it waits for to be asked for.
    pub(crate) fn asks_when_read(&self) -> bool {
        !self.is_asking() && !self.is_drafted && !self.has_failed && self.is_due(false)
    }

    fn ask_if_due(&mut self, is_old: bool) -> Next {
        match self.is_observed && !self.is_asking() && self.is_due(is_old) {
            true => self.start(),
            false => Next::NOTHING,
        }
    }

    /// Asks anew, giving up on what was being asked, or once nothing edits it if something does.
    fn start(&mut self) -> Next {
        self.has_failed = false;
        if self.is_drafted {
            self.is_outdated = true;
            return Next::NOTHING;
        }
        match self.look_up {
            LookUp::Ahead => {
                self.look_up = LookUp::UnderWay;
                return Next::with(Then::LookUp);
            }
            LookUp::UnderWay => return Next::NOTHING,
            LookUp::Over => {}
        }
        Next {
            gives_up: self.asking.is_under_way(),
            then: self.asking.start().then_some(Then::Start),
        }
    }

    fn fail(&mut self, retry: Retry, rules: &Rules) -> Next {
        if !self.asking.is_running() {
            return Next::NOTHING;
        }
        if let Some(rest) = self.asking.fail(retry, &rules.tries) {
            return Next::with(Then::Rest(rest));
        }
        self.has_failed = true;
        self.is_outdated = !(rules.accepts_refusals && retry == Retry::Never);
        Next::NOTHING
    }

    /// Whether the entry is being asked for, be it a request, the rest before its next try or the wait for a network, or is about to be once what another run left has been looked for.
    pub(crate) fn is_asking(&self) -> bool {
        self.is_looking() || self.asking.is_asking()
    }

    /// Whether what another run of the application left is being looked for.
    pub(crate) fn is_looking(&self) -> bool {
        self.look_up == LookUp::UnderWay
    }

    pub(crate) fn is_running(&self) -> bool {
        self.asking.is_running()
    }

    /// Whether the last request came to nothing, and nothing asked again since.
    pub(crate) fn has_failed(&self) -> bool {
        self.has_failed
    }

    pub(crate) fn is_observed(&self) -> bool {
        self.is_observed
    }

    /// Whether the rest before the next try stands still.
    pub(crate) fn rest_is_paused(&self) -> bool {
        self.asking.rest_is_paused()
    }

    /// Whether it waits to be asked for again by the clock.
    pub(crate) fn polls(&self, rules: &Rules) -> bool {
        let is_waited_for = self.is_observed && !self.is_hidden && !self.is_drafted;
        rules.every.is_some() && is_waited_for && !self.is_asking()
    }

    pub(crate) fn is_unused(&self) -> bool {
        !self.is_observed && !self.is_drafted
    }

    pub(crate) fn is_drafted(&self) -> bool {
        self.is_drafted
    }

    /// Whether what whoever waits for it is to be told is not known yet.
    pub(crate) fn is_unsettled(&self) -> bool {
        self.is_asking() || (self.is_drafted && self.is_due(false))
    }

    pub(crate) fn activity(&self) -> Activity {
        match self.is_looking() {
            true => Activity::Fetching,
            false => self.asking.activity(),
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "life.model.test.rs"]
mod model_tests;
