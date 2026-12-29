//! Whatever happens to an entry and in whichever order, what holds of it: judged by a stand-in for the network and the clock that does only what a step asked of it.

use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

use super::*;

#[derive(Clone, Copy, Debug)]
enum Happens {
    Observed {
        is_old: bool,
    },
    Released,
    Returned {
        is_old: bool,
    },
    Network(bool),
    Seen(bool),
    Refreshed,
    Invalidated,
    Given,
    Cleared,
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
        2 => Just(Happens::Released),
        1 => is_old.prop_map(|is_old| Happens::Returned { is_old }),
        2 => any::<bool>().prop_map(Happens::Network),
        1 => any::<bool>().prop_map(Happens::Seen),
        1 => Just(Happens::Refreshed),
        1 => Just(Happens::Invalidated),
        1 => Just(Happens::Given),
        1 => Just(Happens::Cleared),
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

fn rules() -> Rules {
    Rules {
        every: Some(Duration::from_secs(10)),
        retries: RETRIES,
        ..Rules::default()
    }
}

/// What stands around an entry.
#[derive(Default)]
struct Around {
    life: Life,
    is_observed: bool,
    is_offline: bool,
    is_hidden: bool,
    is_requesting: bool,
    is_resting: bool,
    has_data: bool,
    is_forgotten: bool,
}

impl Around {
    fn tell(&mut self, event: Event) {
        let next = self.life.step(event, &rules());
        if next.gives_up {
            let is_under_way = self.is_requesting || self.is_resting;
            assert!(is_under_way, "{event:?} gave up on nothing");
            self.is_requesting = false;
            self.is_resting = false;
        }
        match next.then {
            Some(Then::Start) => {
                assert!(!self.is_requesting, "{event:?} opened a second request");
                assert!(!self.is_offline, "{event:?} asked with no network");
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
            Activity::Fetching => assert!(self.is_requesting, "{}", at()),
            Activity::Retrying { failures } => {
                assert!(self.is_requesting != self.is_resting, "{}", at());
                assert!((1..=RETRIES).contains(&failures), "{}", at());
            }
            Activity::Waiting => assert!(self.is_offline && !self.is_requesting, "{}", at()),
        }
        if !self.is_observed {
            assert_eq!(activity, Activity::Idle, "{}", at());
        }
        let waits_for_clock = self.life.polls(&rules());
        let may_wait = self.is_observed && !self.is_hidden && activity == Activity::Idle;
        assert_eq!(waits_for_clock, may_wait, "{}", at());
    }

    fn happen(&mut self, what: Happens) {
        match what {
            Happens::Observed { is_old } => {
                self.is_observed = true;
                self.tell(Event::Observed { is_old });
                if !self.has_data || is_old {
                    assert!(self.life.is_asking(), "what is due is asked for");
                }
            }
            Happens::Released if self.is_observed => {
                self.is_observed = false;
                self.tell(Event::Released);
                assert_eq!(self.is_forgotten, !self.has_data);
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
                assert!(self.life.is_asking());
            }
            Happens::Refreshed => {}
            Happens::Invalidated => {
                self.tell(Event::Invalidated);
                assert_eq!(self.life.is_asking(), self.is_observed);
                assert!(self.life.is_due(false));
            }
            Happens::Given => {
                self.has_data = true;
                self.tell(Event::Given);
                assert!(!self.life.is_asking() && !self.life.is_due(false));
            }
            Happens::Cleared => {
                self.has_data = false;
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
                            assert!(self.life.is_due(false), "a return asks for it");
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
                } else if self.life.polls(&rules()) {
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
    law(4_000, collection::vec(happenings(), 1..40), |all| {
        let mut around = Around::default();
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
    law(2_000, collection::vec(happenings(), 0..40), |all| {
        let mut around = Around::default();
        for what in all {
            around.happen(what);
            if around.is_forgotten {
                return;
            }
        }
        around.happen(Happens::Network(true));
        around.happen(Happens::Observed { is_old: true });
        around.happen(Happens::TimePasses);
        around.happen(Happens::Answers(Answer::Data));
        assert!(around.has_data && !around.life.is_due(false));
        assert_eq!(around.life.activity(), Activity::Idle);
    });
}
