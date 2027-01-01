use std::cell::RefCell;
use std::rc::Rc;

use telar::backend::drain_tasks;
use telar::spawn_future;
use telar::testing::advance_time;

use super::*;

const THOUGHT: &str = "The width is rounded twice.";
const START: &str = "Keep the size it was ";
const REST: &str = "drawn at.";

const SCRIPT: Script = Script {
    beats: &[
        Beat::Wait(Duration::from_secs(1)),
        Beat::Think(THOUGHT),
        Beat::Write(START),
        Beat::Lose(Duration::from_secs(2)),
        Beat::Write(REST),
    ],
    ending: Ending::Whole,
};

const STEP: Duration = Duration::from_millis(50);

/// Everything `script` came to, one look a step, with how it ended.
fn read(script: Script) -> (Vec<Arrived>, Result<(), Ending>) {
    let looks = Rc::new(RefCell::new(vec![Arrived::nothing()]));
    let ended = Rc::new(RefCell::new(None));
    let (seen, told) = (Rc::clone(&looks), Rc::clone(&ended));
    let mut reply = Reply::to(script);
    let reading = async move {
        while let Some((piece, after)) = reply.next().await? {
            let mut now = seen.borrow().last().expect("it starts with one").clone();
            now.take(piece, after);
            seen.borrow_mut().push(now);
        }
        Ok(())
    };
    spawn_future(reading, move |how| *told.borrow_mut() = Some(how));
    for _ in 0..200 {
        drain_tasks();
        if ended.borrow().is_some() {
            break;
        }
        advance_time(STEP);
    }
    let how = ended.borrow_mut().take().expect("an answer ends");
    (looks.take(), how)
}

#[test]
fn an_answer_comes_a_piece_at_a_time_and_only_grows() {
    let (looks, ended) = read(SCRIPT);
    assert_eq!(ended, Ok(()));
    for pair in looks.windows(2) {
        assert!(pair[1].thought.starts_with(&pair[0].thought));
        assert!(pair[1].text.starts_with(&pair[0].text));
    }
    let halfway = |look: &Arrived| !look.text.is_empty() && look.text.len() < START.len();
    assert!(looks.iter().any(halfway));
}

#[test]
fn what_came_before_the_connection_was_lost_stays_and_the_rest_follows_it() {
    let (looks, _) = read(SCRIPT);
    let lost = looks
        .iter()
        .find(|look| look.progress == Progress::Reconnecting)
        .expect("the connection is lost once");
    assert_eq!(lost.text, START);
    let last = looks.last().expect("it starts with one");
    assert_eq!(last.text, format!("{START}{REST}"));
}

#[test]
fn an_answer_read_to_its_end_is_the_one_read_at_once() {
    let (mut looks, _) = read(SCRIPT);
    let mut last = looks.pop().expect("it starts with one");
    last.progress = Progress::Ended(Ending::Whole);
    let whole = SCRIPT.whole();
    assert_eq!((&last.text, &last.thought), (&whole.text, &whole.thought));
    assert_eq!(last.progress, whole.progress);
    assert_eq!(last.thought_for.as_millis(), whole.thought_for.as_millis());
}

#[test]
fn what_was_thought_took_as_long_as_it_did_and_not_as_the_answer_after_it() {
    let thought = SCRIPT.beats[..2].iter().map(|beat| beat.lasts());
    assert_eq!(SCRIPT.whole().thought_for, thought.sum());
}

#[test]
fn an_answer_that_fails_says_how_after_what_it_wrote() {
    let failed = Ending::Failed("The model is busy.");
    let (looks, ended) = read(Script {
        beats: &[Beat::Write(START)],
        ending: failed,
    });
    assert_eq!(ended, Err(failed));
    assert_eq!(looks.last().map(|look| look.text.as_str()), Some(START));
}
