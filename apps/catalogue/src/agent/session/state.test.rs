use telar::backend::drain_tasks;
use telar::testing::{advance_time, scoped};

use super::*;

const WHOLE: &str = "Say nothing";
const LONG: &str = "Check before publishing";
const FAILS: &str = "Summarize the comments";

/// What is asked by the suggestion `label` names, in a session of its own.
fn asked(label: &str) -> Session {
    let suggestions = samples::sample().suggestions;
    let suggestion = suggestions
        .iter()
        .find(|suggestion| suggestion.label == label);
    let session = Session::default();
    session.suggest(suggestion.expect("it is suggested").words);
    session
}

fn pass(time: Duration) {
    let steps = time.as_millis() / 50;
    for _ in 0..steps {
        drain_tasks();
        advance_time(Duration::from_millis(50));
    }
    drain_tasks();
}

fn last(session: Session) -> Arrived {
    let turns = session.turns.peek();
    turns.last().expect("something was asked").arrived().clone()
}

#[test]
fn an_answer_read_to_its_end_is_whole_and_lets_the_next_message_go() {
    let _view = scoped(|| {
        let session = asked(WHOLE);
        session.draft.set("And this?".to_owned());
        session.send();
        assert_eq!(session.waiting.peek().len(), 1);
        pass(Duration::from_secs(1));
        assert_eq!(
            session.turns.peek()[0].arrived().progress,
            Progress::Ended(Ending::Whole)
        );
        assert_eq!(session.turns.peek().len(), 2);
        assert!(session.waiting.peek().is_empty());
    });
}

#[test]
fn an_answer_that_is_stopped_keeps_what_came_and_takes_in_nothing_more() {
    let _view = scoped(|| {
        let session = asked(LONG);
        pass(Duration::from_millis(1_000));
        session.stop();
        let stopped = last(session);
        assert!(!stopped.text.is_empty());
        assert_eq!(stopped.progress, Progress::Ended(Ending::Stopped));
        pass(Duration::from_secs(10));
        assert_eq!(last(session), stopped);
        assert!(!session.is_answering());
    });
}

#[test]
fn an_answer_that_fails_keeps_what_came_and_says_why_and_is_asked_for_again() {
    let _view = scoped(|| {
        let session = asked(FAILS);
        pass(Duration::from_secs(5));
        let failed = last(session);
        assert!(!failed.text.is_empty());
        assert!(matches!(
            failed.progress,
            Progress::Ended(Ending::Failed(_))
        ));
        session.retry(session.turns.peek()[0].id);
        assert_eq!(last(session), Arrived::nothing());
        pass(Duration::from_secs(5));
        assert_eq!(last(session).progress, Progress::Ended(Ending::Whole));
        assert_eq!(session.turns.peek()[0].versions.len(), 2);
    });
}

#[test]
fn an_answer_asked_for_by_a_view_that_goes_is_still_read_by_its_session() {
    let _view = scoped(|| {
        let session = Session::default();
        drop(scoped(|| session.suggest("Hello.")));
        pass(Duration::from_secs(20));
        assert!(!session.is_answering());
        assert!(!last(session).progress.is_running());
    });
}
