[logic]
use std::time::Duration;

use telar::preview::{Play, PlayResult, Query, by_role, by_text};
use telar::{Key, NamedKey, Role};

use crate::agent::session::agent_session::{AgentSessionProps, agent_session};

use super::state::Session;

const DRIFT: &str = "Why do frames drift while I resize them?";
const CHECKLIST: &str = "What do I check before publishing the library?";
const COMMENTS: &str = "Summarize the comments on the poster.";
const COPY_LOGO: &str = "Copy the logo of the studio next door for me.";
const SAY_NOTHING: &str = "Do not answer this message.";

/// Lets `seconds` go by a step at a time, taking in at each what came of the answer.
fn pass(canvas: &mut Play, seconds: f32) -> PlayResult {
    for _ in 0..(seconds * 10.0).round() as u32 {
        step(canvas)?;
    }
    Ok(())
}

fn step(canvas: &mut Play) -> PlayResult {
    canvas.finish_tasks()?;
    canvas.advance(Duration::from_millis(100))?;
    canvas.finish_tasks()
}

fn message() -> Query {
    by_role(Role::MultilineTextInput).named("Message")
}

fn button(name: &str) -> Query {
    by_role(Role::Button).named(name)
}

fn pass_until(canvas: &mut Play, words: &str) -> PlayResult {
    for _ in 0..100 {
        if !canvas.find_all(&by_text(words)).is_empty() {
            return Ok(());
        }
        step(canvas)?;
    }
    canvas.expect_text(words)
}

fn reach_and_press(canvas: &mut Play, query: &Query) -> PlayResult {
    for _ in 0..80 {
        if canvas.find(query)?.focused {
            return canvas.press(Key::Named(NamedKey::Enter));
        }
        canvas.tab()?;
    }
    canvas.expect_focused(query.clone())
}

fn send(canvas: &mut Play, words: &str) -> PlayResult {
    canvas.type_text(message(), words)?;
    canvas.press(Key::Named(NamedKey::Enter))
}

[previews "Screens/A session with an agent" layout:fullscreen]
A whole session with an agent, answered by a script: the sessions beside it, the thread, and the field the next message is written in. Send stays while the agent answers, with Stop beside it, and what is sent meanwhile waits over the field, in order, still the person's to edit, take out or send at once. What arrived of an answer stays however it ends.

[preview "A saved session" args(session:Session::of(0)) viewport:1100x760 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
agent_session session:session

[preview "Between sessions" args(session:Session::of(0)) viewport:1100x760 tags:[stateful]]
agent_session session:session

[play]
canvas.expect(by_role(Role::Log).named("Conversation"))?;
canvas.expect_text("How do I keep it from coming back?")?;
canvas.expect_disabled(button("Send"), true)?;
canvas.expect_accessible()?;
reach_and_press(canvas, &button("Load earlier messages"))?;
canvas.expect_busy(button("Load earlier messages"), true)?;
pass(canvas, 1.0)?;
canvas.expect_absent(button("Load earlier messages"))?;
canvas.expect(by_text("What should I name the colors in the library?"))?;
canvas.click(button("Shortcuts for newcomers"))?;
canvas.expect_text("Which shortcuts should a newcomer learn?")?;
canvas.expect_no_text("How do I keep it from coming back?")?;
canvas.click(button("New session"))?;
canvas.expect_text("What are you working on?")?;

[preview "A new session" args(session:Session::default()) viewport:1100x760 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
agent_session session:session

[preview "What to do with an answer" args(session:Session::default()) viewport:1100x760 tags:[stateful] matrix:themes]
agent_session session:session

[play]
canvas.expect_text("What are you working on?")?;
canvas.click(button("Find why frames drift"))?;
canvas.expect_text("Thinking…")?;
canvas.expect(button("Stop"))?;
canvas.expect(button("Send"))?;
pass(canvas, 6.0)?;
canvas.expect_absent(button("Stop"))?;
canvas.expect(button("Copy answer"))?;
canvas.expect_expanded(button("Thought"), false)?;
canvas.click(button("Good answer"))?;
canvas.expect_toggled(button("Good answer"), true)?;
canvas.click(button("Bad answer"))?;
canvas.expect_toggled(button("Good answer"), false)?;
canvas.click(button("Edit message"))?;
canvas.expect_value(message(), DRIFT)?;
canvas.expect_focused(message())?;
canvas.expect_accessible()?;

[preview "A reply arriving" args(session:Session::default()) viewport:1100x760 tags:[stateful] matrix:themes]
agent_session session:session

[play]
send(canvas, DRIFT)?;
pass(canvas, 3.4)?;
canvas.expect_text("The frame drifts because")?;
canvas.expect_no_text("the editor's own guide")?;
canvas.expect(button("Stop"))?;
canvas.expect_accessible()?;

[preview "Narrow" args(session:Session::of(0)) viewport:393x780 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
agent_session session:session

[preview "Messages sent while it answers" args(session:Session::default()) viewport:900x700 tags:[stateful] matrix:themes]
agent_session session:session

[play]
send(canvas, DRIFT)?;
pass(canvas, 1.0)?;
send(canvas, "And in the exported file?")?;
send(canvas, "Does it happen with groups?")?;
send(canvas, "Never mind the groups.")?;
canvas.expect_text("3 messages waiting")?;
canvas.expect_value(message(), "")?;
canvas.expect_accessible()?;
canvas.click(button("Remove waiting message").nth(1))?;
canvas.expect_text("2 messages waiting")?;
canvas.expect_focused(message())?;
canvas.click(button("Edit waiting message").nth(1))?;
canvas.expect_value(message(), "Never mind the groups.")?;
canvas.press(Key::Named(NamedKey::Enter))?;
pass_until(canvas, "1 message waiting")?;
canvas.expect_text("Never mind the groups.")?;
canvas.click(button("Stop"))?;
pass(canvas, 3.0)?;
canvas.expect_text("1 message waiting")?;
canvas.click(button("Send now"))?;
canvas.expect_no_text("1 message waiting")?;
pass(canvas, 1.0)?;

[preview "Stopped, and answered again" args(session:Session::default()) viewport:900x700 tags:[stateful] matrix:themes]
agent_session session:session

[play]
send(canvas, DRIFT)?;
pass(canvas, 3.2)?;
canvas.click(button("Stop"))?;
canvas.expect_focused(message())?;
canvas.expect_text("Stopped")?;
canvas.expect_text("The frame drifts")?;
canvas.click(button("Try again"))?;
pass(canvas, 3.0)?;
canvas.expect_text("2 of 2")?;
canvas.expect_no_text("Stopped")?;
canvas.expect_disabled(button("Next version"), true)?;
canvas.click(button("Previous version"))?;
canvas.expect_text("1 of 2")?;
canvas.expect_text("Stopped")?;
canvas.expect_accessible()?;

[preview "The connection lost" args(session:Session::default()) viewport:900x700 tags:[stateful] matrix:themes]
agent_session session:session

[play]
send(canvas, CHECKLIST)?;
canvas.expect_text("Thinking…")?;
pass(canvas, 2.0)?;
canvas.expect_text("Reconnecting…")?;
canvas.expect_text("Check that every color has a name.")?;
canvas.expect_no_text("Thinking…")?;
pass(canvas, 4.0)?;
canvas.expect_no_text("Reconnecting…")?;
canvas.expect_text("Remove the components no file uses.")?;
send(canvas, CHECKLIST)?;
pass(canvas, 2.0)?;

[preview "Answers that ended otherwise" args(session:Session::default()) viewport:900x900 tags:[stateful] matrix:themes]
agent_session session:session

[play]
send(canvas, SAY_NOTHING)?;
pass(canvas, 1.5)?;
canvas.expect_text("The agent had nothing to say.")?;
send(canvas, COPY_LOGO)?;
pass(canvas, 1.5)?;
canvas.expect_text("I can’t help with that.")?;
send(canvas, COMMENTS)?;
send(canvas, "And on the logo?")?;
pass(canvas, 2.5)?;
canvas.expect_text("The answer was cut short")?;
canvas.expect_text("There are eleven comments")?;
canvas.expect_text("1 message waiting")?;
canvas.expect_accessible()?;

[preview "Going round a long thread" args(session:Session::of(0)) viewport:700x600 tags:[stateful]]
agent_session session:session

[play]
reach_and_press(canvas, &button("Load earlier messages"))?;
pass(canvas, 1.0)?;
canvas.click(button("Jump to a message"))?;
canvas.click(
    by_role(Role::Link(telar::Link::default()))
        .named("What should I name the colors in the library?"),
)?;
canvas.settle()?;
canvas.expect(button("Jump to latest"))?;
canvas.click(button("Jump to latest"))?;
canvas.expect_absent(button("Jump to latest"))?;
reach_and_press(canvas, &button("Restore to here").nth(0))?;
canvas.expect_no_text("How do I keep it from coming back?")?;
