[logic]
use crate::features::input::text_entry::follows_state::{FollowsStateProps, follows_state};
use telar::Role;
use telar::preview::by_role;

[previews "Sandbox/A field that follows state" layout:padded]
What a field takes, and the hint it shows, read a signal: the same field asks for a name or for a code.

[preview "A field that follows state"]
follows_state

[play]
let entry = || by_role(Role::TextInput).named("Entry");
canvas.expect_text("A name")?;
canvas.type_text(entry(), "ada 1")?;
canvas.expect_value(entry(), "ADA 1")?;
canvas.click(by_role(Role::Button).named("Change what it takes"))?;
canvas.expect_text("Four digits")?;
canvas.type_text(entry(), "a1b2c3d4e5")?;
canvas.expect_value(entry(), "1234")?;
