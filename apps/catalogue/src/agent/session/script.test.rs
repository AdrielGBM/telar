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

fn until_lost() -> Duration {
    SCRIPT.beats[..3].iter().map(|beat| beat.lasts()).sum()
}

#[test]
fn nothing_has_come_as_the_message_is_sent() {
    let arrived = SCRIPT.after(Duration::ZERO);
    assert_eq!(arrived.progress, Progress::Thinking);
    assert!(arrived.thought.is_empty() && arrived.text.is_empty());
}

#[test]
fn what_came_before_the_connection_was_lost_stays_and_the_rest_follows_it() {
    let lost = SCRIPT.after(until_lost() + Duration::from_secs(1));
    assert_eq!(lost.progress, Progress::Reconnecting);
    assert_eq!(lost.text, START);
    let whole = SCRIPT.whole();
    assert_eq!(whole.progress, Progress::Ended(Ending::Whole));
    assert_eq!(whole.text, format!("{START}{REST}"));
    assert_eq!(whole.thought, THOUGHT);
}

#[test]
fn an_answer_only_grows() {
    let mut before = SCRIPT.after(Duration::ZERO);
    for tenths in 1..60 {
        let now = SCRIPT.after(Duration::from_millis(tenths * 100));
        assert!(now.thought.starts_with(&before.thought));
        assert!(now.text.starts_with(&before.text));
        before = now;
    }
}
