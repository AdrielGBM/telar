[logic]
use std::time::Duration;

use telar::preview::{Play, PlayResult, Query, by_role, by_text};
use telar::{Key, Link, NamedKey, Role};

use crate::chat::team_chat::{TeamChatProps, team_chat};

use super::state::Chat;

fn pass(canvas: &mut Play, seconds: f32) -> PlayResult {
    for _ in 0..(seconds * 10.0).round() as u32 {
        canvas.advance(Duration::from_millis(100))?;
    }
    Ok(())
}

fn button(name: &str) -> Query {
    by_role(Role::Button).named(name)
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

fn message() -> Query {
    by_role(Role::MultilineTextInput).named("Message")
}

[previews "Screens/A chat" layout:fullscreen]
A team's conversation: what one person says without a break stands under their name once, a reply carries what it answers and leads to it, and a message says when it did not arrive. The place is kept as earlier messages load above it.

[preview "Wide" args(chat:Chat::default()) viewport:1000x760 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
team_chat chat:chat

[preview "Earlier messages and a like" args(chat:Chat::default()) viewport:1000x760 tags:[stateful]]
team_chat chat:chat

[play]
canvas.expect(by_role(Role::Log).named("Messages"))?;
canvas.expect_text("New messages")?;
canvas.expect_accessible()?;
reach_and_press(canvas, &button("Load earlier messages"))?;
pass(canvas, 1.0)?;
canvas.expect(by_text("Who has the poster this week?"))?;
canvas.expect_absent(button("Load earlier messages"))?;
canvas.click(button("2 likes"))?;
canvas.expect_toggled(button("3 likes"), true)?;

[preview "Narrow" args(chat:Chat::default()) viewport:393x780 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
team_chat chat:chat

[preview "Answering a message" args(chat:Chat::default()) viewport:900x760 tags:[stateful] matrix:themes]
team_chat chat:chat

[play]
canvas.click(button("Reply").nth(4))?;
canvas.expect_focused(message())?;
canvas.expect(button("Cancel reply"))?;
canvas.type_text(message(), "I will ask them for Monday.")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(button("Cancel reply"))?;
canvas.expect_text("Sending…")?;
pass(canvas, 1.6)?;
canvas.expect_no_text("Sending…")?;
canvas.expect(
    by_role(Role::Link(Link::default()))
        .named("Tomás Rivera: The printer closes on Friday at noon."),
)?;
canvas.expect_text("Mira Okafor is typing…")?;
canvas.expect_accessible()?;

[preview "A message that did not arrive" args(chat:Chat::offline()) viewport:900x760 tags:[stateful] matrix:themes]
team_chat chat:chat

[play]
canvas.type_text(message(), "Thank you both.")?;
canvas.click(button("Send"))?;
pass(canvas, 1.0)?;
canvas.expect_text("Not sent")?;
canvas.expect(button("Try again"))?;
canvas.expect_accessible()?;
