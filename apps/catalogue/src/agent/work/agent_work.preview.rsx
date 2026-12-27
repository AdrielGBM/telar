[logic]
use std::time::Duration;

use telar::preview::{Play, PlayResult, Query, by_role, by_text};
use telar::{Key, NamedKey, Role};

use crate::agent::work::agent_work::{AgentWorkProps, agent_work};

use super::timeline::{WHOLE, Work};

fn pass(canvas: &mut Play, seconds: f32) -> PlayResult {
    for _ in 0..(seconds * 10.0).round() as u32 {
        canvas.advance(Duration::from_millis(100))?;
    }
    Ok(())
}

fn button(name: &str) -> Query {
    by_role(Role::Button).named(name)
}

[previews "Screens/An agent at work" layout:fullscreen]
What an agent does on one request, step by step, off a clock: what it thinks, looks for and reads, the calls of its tools, what it asks before it does it, a command, the tests and the work it hands on. Its plan, its tasks, what is left to do and the files it changed stand beside it. The work holds while an answer is owed, and stopping it leaves what was done.

[preview "At work" args(work:Work::at(Duration::from_millis(9_000))) viewport:1100x860 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
agent_work work:work

[preview "To the end" args(work:Work::at(Duration::from_millis(9_000))) viewport:1100x860 tags:[stateful] matrix:themes]
agent_work work:work

[play]
canvas.expect_text("3 of 5 done")?;
canvas.expect_text("Running cargo build --release…")?;
canvas.expect_accessible()?;
pass(canvas, 8.0)?;
canvas.expect_text("cargo build --release exited with code 1")?;
canvas.expect_text("Ran 5 tests, 1 failed")?;
canvas.expect_text("assertion failed: left is 101 px, right is 100 px")?;
canvas.expect_text("Ran the research agent")?;
canvas.expect_text("Used 3 sources")?;
canvas.expect(button("Run again"))?;
canvas.expect_accessible()?;

[preview "Finished" args(work:Work::at(WHOLE)) viewport:1100x1280 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
agent_work work:work

[preview "Looking over what it did" args(work:Work::at(WHOLE)) viewport:1100x1280 tags:[stateful] matrix:themes]
agent_work work:work

[play]
canvas.click(button("Used 3 sources"))?;
canvas.expect(by_role(Role::Link(telar::Link::default())).named("Handles (external link)"))?;
let todo = by_role(Role::CheckBox).named("Update the guide");
canvas.expect(button("2 to do"))?;
canvas.click(todo)?;
canvas.expect(button("1 to do"))?;
canvas.expect(button("2 completed"))?;
canvas.secondary_click(by_text("rounding.rs"))?;
canvas.expect(by_role(Role::MenuItem).named("Copy path"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.double_click(by_text("handles.rs").nth(0))?;
canvas.settle()?;
canvas.expect(by_role(Role::Dialog).named("src/handles.rs"))?;
canvas.expect_accessible()?;

[preview "Narrow" args(work:Work::at(Duration::from_millis(9_000))) viewport:393x780 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
agent_work work:work

[preview "Asking" args(work:Work::asking()) viewport:900x900 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
agent_work work:work

[preview "Asking before it acts" args(work:Work::at(Duration::from_millis(7_400))) viewport:900x900 tags:[stateful] matrix:themes]
agent_work work:work

[play]
canvas
    .expect_text("Ran edit_file")
    .or_else(|_| canvas.expect_text("Running edit_file…"))?;
pass(canvas, 1.0)?;
canvas.expect_text("3 requests need your answer")?;
canvas.expect_absent(by_text("Running cargo build --release…"))?;
canvas.expect_accessible()?;
canvas.click(button("Allow").nth(0))?;
canvas.expect_busy(button("Allow").nth(0), true)?;
canvas.expect_disabled(button("Deny").nth(0), true)?;
pass(canvas, 0.5)?;
canvas.expect_text("Ran publish_library")?;
canvas.expect_text("2 requests need your answer")?;
canvas.expect_focused(button("Deny").nth(0))?;
canvas.press(Key::Named(NamedKey::Enter))?;
pass(canvas, 0.5)?;
canvas.expect_text("Denied install_package")?;
canvas.expect_text("1 request needs your answer")?;

[preview "Answered elsewhere, and out of time" args(work:Work::open_elsewhere_too()) viewport:900x900 tags:[stateful] matrix:themes]
agent_work work:work

[play]
canvas.expect_text("3 requests need your answer")?;
pass(canvas, 1.2)?;
canvas.expect_text("Allowed on another device: publish_library")?;
canvas.expect_text("2 requests need your answer")?;
canvas.advance(Duration::from_secs(120))?;
canvas.expect_text("Expired: install_package")?;
canvas.expect_text("Expired: delete_file")?;
canvas.expect_absent(button("Allow"))?;

[preview "Stopped" args(work:Work::at(Duration::from_millis(9_000))) viewport:900x900 tags:[stateful] matrix:themes]
agent_work work:work

[play]
canvas.click(button("Stop"))?;
canvas.expect_text("Stopped cargo build --release")?;
canvas.expect_no_text("exit code 1")?;
canvas.expect_focused(button("Run again"))?;
canvas.expect_absent(by_text("Running cargo build --release…"))?;
canvas.expect_accessible()?;
