//! Whatever happens to an entry and in whichever order, what holds of it: judged by a stand-in for the network and the clock that does only what a step asked of it.

use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

use super::*;

#[derive(Clone, Copy, Debug)]
enum Happens {
    Observed {
        is_old: bool,
    },
    Read,
    Released,
    Returned {
        is_old: bool,
    },
    Network(bool),
    Seen(bool),
    Refreshed,
    Extended,
    Invalidated,
    /// What another run left has been looked for, if it is.
    Looked {
        is_old: Option<bool>,
    },
    Given,
    Cleared,
    Drafted,
    Undrafted,
    /// The request answers, if one is open.
    Answers(Answer),
    /// Every wait there is passes.
    TimePasses,
}

#[derive(Clone, Copy, Debug)]
enum Answer {
    Data,
    Fails(Retry),
    Breaks,
}

fn happenings() -> impl Strategy<Value = Happens> {
    let is_old = any::<bool>();
    prop_oneof![
        3 => is_old.prop_map(|is_old| Happens::Observed { is_old }),
        2 => Just(Happens::Read),
        2 => Just(Happens::Released),
        1 => is_old.prop_map(|is_old| Happens::Returned { is_old }),
        2 => any::<bool>().prop_map(Happens::Network),
        1 => any::<bool>().prop_map(Happens::Seen),
        1 => Just(Happens::Refreshed),
        1 => Just(Happens::Extended),
        1 => Just(Happens::Invalidated),
        2 => prop_oneof![Just(None), Just(Some(false)), Just(Some(true))]
            .prop_map(|is_old| Happens::Looked { is_old }),
        1 => Just(Happens::Given),
        1 => Just(Happens::Cleared),
        2 => Just(Happens::Drafted),
        3 => Just(Happens::Undrafted),
        2 => Just(Happens::Answers(Answer::Data)),
        4 => prop_oneof![
            Just(Retry::Never),
            Just(Retry::Backoff),
            Just(Retry::After(Duration::from_secs(7)))
        ]
        .prop_map(|retry| Happens::Answers(Answer::Fails(retry))),
        1 => Just(Happens::Answers(Answer::Breaks)),
        3 => Just(Happens::TimePasses),
    ]
}

const RETRIES: u32 = 2;

fn rules(accepts_refusals: bool) -> Rules {
    Rules {
        every: Some(Duration::from_secs(10)),
        tries: Tries::at_most(RETRIES),
        accepts_refusals,
        ..Rules::default()
    }
}

/// What stands around an entry.
struct Around {
    rules: Rules,
    life: Life,
    is_observed: bool,
    is_offline: bool,
    is_hidden: bool,
    is_requesting: bool,
    is_resting: bool,
    has_data: bool,
    is_forgotten: bool,
    is_drafted: bool,
    is_looking: bool,
    /// Whether what another run left was looked for, or needs not be.
    has_looked: bool,
    /// Whether the last request came to nothing, and nothing asked again since.
    has_failed: bool,
    /// Whether that would come to the same if it were asked for again, and it is taken for an answer.
    is_refused: bool,
}

impl Around {
    fn new(accepts_refusals: bool, looks_first: bool) -> Self {
        Self {
            rules: rules(accepts_refusals),
            life: Life::new(false, false, looks_first),
            is_looking: false,
            has_looked: !looks_first,
            is_observed: false,
            is_offline: false,
            is_hidden: false,
            is_requesting: false,
            is_resting: false,
            has_data: false,
            is_forgotten: false,
            is_drafted: false,
            has_failed: false,
            is_refused: false,
        }
    }

    fn tell(&mut self, event: Event) {
        let next = self.life.step(event, &self.rules);
        if self.life.is_asking() || matches!(event, Event::Given | Event::Invalidated) {
            self.has_failed = false;
            self.is_refused = false;
        }
        if next.gives_up {
            let is_under_way = self.is_requesting || self.is_resting;
            assert!(is_under_way, "{event:?} gave up on nothing");
            self.is_requesting = false;
            self.is_resting = false;
        }
        match next.then {
            Some(Then::LookUp) => {
                assert!(!self.has_looked, "{event:?} looked twice");
                assert!(!self.has_data, "{event:?} looked for what is held");
                self.is_looking = true;
                self.has_looked = true;
            }
            Some(Then::Start) => {
                assert!(
                    self.has_looked && !self.is_looking,
                    "{event:?} asked before looking"
                );
                assert!(!self.is_requesting, "{event:?} opened a second request");
                assert!(!self.is_offline, "{event:?} asked with no network");
                assert!(!self.is_drafted, "{event:?} asked for what is edited");
                assert!(self.is_observed, "{event:?} asked for nobody");
                self.is_requesting = true;
                self.is_resting = false;
            }
            Some(Then::Rest(_)) => {
                assert!(!self.is_requesting);
                self.is_resting = true;
            }
            Some(Then::Forget) => {
                assert!(!self.is_observed, "{event:?} forgot what is read");
                assert!(!self.is_drafted, "{event:?} forgot what is edited");
                self.is_forgotten = true;
            }
            None => {}
        }
        self.agrees(event);
    }

    /// What holds after every step.
    fn agrees(&self, event: Event) {
        let activity = self.life.activity();
        let at = || format!("after {event:?}, {:?}", self.life);
        match activity {
            Activity::Idle => {
                assert!(!self.is_requesting && !self.is_resting, "{}", at());
            }
            Activity::Fetching => assert!(self.is_requesting != self.is_looking, "{}", at()),
            Activity::Retrying { failures } => {
                assert!(self.is_requesting != self.is_resting, "{}", at());
                assert!((1..=RETRIES).contains(&failures), "{}", at());
            }
            Activity::Waiting => assert!(self.is_offline && !self.is_requesting, "{}", at()),
        }
        if !self.is_observed {
            assert_eq!(activity, Activity::Idle, "{}", at());
        }
        let waits_for_clock = self.life.polls(&self.rules);
        let is_waited_for = self.is_observed && !self.is_hidden && !self.is_drafted;
        let may_wait = is_waited_for && activity == Activity::Idle;
        assert_eq!(waits_for_clock, may_wait, "{}", at());
    }

    fn happen(&mut self, what: Happens) {
        match what {
            Happens::Observed { is_old } => {
                self.is_observed = true;
                self.tell(Event::Observed { is_old });
                if is_old || !(self.has_data || self.is_refused) {
                    let is_asking = self.life.is_asking();
                    assert_ne!(is_asking, self.is_drafted, "what is due is asked for");
                }
            }
            Happens::Read => {
                self.is_observed = true;
                let had_failed = self.has_failed;
                self.tell(Event::Read);
                assert!(
                    self.has_data || self.life.is_asking() != had_failed,
                    "a read asks for what is not there, and leaves what failed as it is"
                );
            }
            Happens::Released if self.is_observed => {
                self.is_observed = false;
                self.is_looking = false;
                self.tell(Event::Released);
                assert_eq!(self.is_forgotten, !(self.has_data || self.is_refused));
            }
            Happens::Released => {}
            Happens::Returned { is_old } => self.tell(Event::Returned { is_old }),
            Happens::Network(is_there) if is_there == self.is_offline => {
                self.is_offline = !is_there;
                self.tell(match is_there {
                    true => Event::Connected { is_old: false },
                    false => Event::Disconnected,
                });
            }
            Happens::Network(_) => {}
            Happens::Seen(is_seen) => {
                self.is_hidden = !is_seen;
                self.tell(match is_seen {
                    true => Event::Shown,
                    false => Event::Hidden,
                });
            }
            Happens::Refreshed if self.is_observed => {
                self.tell(Event::Refreshed);
                assert_ne!(self.life.is_asking(), self.is_drafted);
            }
            Happens::Extended if self.is_observed => {
                self.tell(Event::Extended);
                assert_ne!(self.life.is_asking(), self.is_drafted);
            }
            Happens::Refreshed | Happens::Extended => {}
            Happens::Invalidated => {
                self.tell(Event::Invalidated);
                let is_asked_for = self.is_observed && !self.is_drafted;
                assert_eq!(self.life.is_asking(), is_asked_for);
                assert!(self.life.is_due(false));
            }
            Happens::Looked { is_old } if self.is_looking => {
                self.is_looking = false;
                let was_said_to_be = self.life.is_outdated;
                self.has_data = is_old.is_some();
                self.tell(Event::Looked { is_old });
                let is_due = was_said_to_be || is_old.unwrap_or(true);
                assert_eq!(self.life.is_asking(), is_due);
            }
            Happens::Looked { .. } => {}
            Happens::Given => {
                self.is_looking = false;
                self.has_looked = true;
                self.has_data = true;
                self.tell(Event::Given);
                assert!(!self.life.is_asking() && !self.life.is_due(false));
            }
            Happens::Drafted if self.has_data => {
                self.is_drafted = true;
                self.tell(Event::Drafted);
                assert!(!self.life.is_asking());
            }
            Happens::Drafted => {}
            Happens::Undrafted if self.is_drafted => {
                self.is_drafted = false;
                let was_due = self.life.is_due(false);
                self.tell(Event::Undrafted);
                assert_eq!(self.life.is_asking(), was_due && self.is_observed);
            }
            Happens::Undrafted => {}
            Happens::Cleared => {
                self.is_drafted = false;
                self.has_data = false;
                self.is_looking = false;
                self.has_looked = true;
                self.tell(Event::Cleared);
            }
            Happens::Answers(answer) if self.is_requesting => {
                self.is_requesting = false;
                match answer {
                    Answer::Data => {
                        self.has_data = true;
                        self.tell(Event::Landed);
                        assert!(!self.life.is_due(false));
                    }
                    Answer::Fails(retry) => {
                        self.tell(Event::Failed(retry));
                        if !self.life.is_asking() {
                            self.has_failed = true;
                            self.is_refused = self.rules.accepts_refusals && retry == Retry::Never;
                            assert_eq!(self.life.is_due(false), !self.is_refused);
                        }
                    }
                    Answer::Breaks => {
                        self.tell(Event::Broke);
                        assert!(!self.life.is_asking());
                    }
                }
            }
            Happens::Answers(_) => {}
            Happens::TimePasses => {
                if self.is_resting && !self.life.rest_is_paused() {
                    self.tell(Event::RestOver);
                    assert!(self.is_requesting);
                } else if self.life.polls(&self.rules) {
                    self.tell(Event::PollDue);
                    assert!(self.life.is_asking());
                } else if self.life.is_unused() {
                    self.tell(Event::Unused);
                    assert!(self.is_forgotten);
                }
            }
        }
    }
}

#[test]
fn an_entry_is_asked_for_once_at_a_time_and_only_while_it_is_read() {
    let entries = (
        any::<bool>(),
        any::<bool>(),
        collection::vec(happenings(), 1..40),
    );
    law(4_000, entries, |(accepts_refusals, looks_first, all)| {
        let mut around = Around::new(accepts_refusals, looks_first);
        for what in all {
            around.happen(what);
            if around.is_forgotten {
                return;
            }
        }
    });
}

#[test]
fn one_that_is_read_lands_once_there_is_a_network_and_a_server_that_answers() {
    let entries = (
        any::<bool>(),
        any::<bool>(),
        collection::vec(happenings(), 0..40),
    );
    law(2_000, entries, |(accepts_refusals, looks_first, all)| {
        let mut around = Around::new(accepts_refusals, looks_first);
        for what in all {
            around.happen(what);
            if around.is_forgotten {
                return;
            }
        }
        around.happen(Happens::Undrafted);
        around.happen(Happens::Network(true));
        around.happen(Happens::Observed { is_old: true });
        around.happen(Happens::Looked { is_old: Some(true) });
        around.happen(Happens::TimePasses);
        around.happen(Happens::Answers(Answer::Data));
        assert!(around.has_data && !around.life.is_due(false));
        assert_eq!(around.life.activity(), Activity::Idle);
    });
}
