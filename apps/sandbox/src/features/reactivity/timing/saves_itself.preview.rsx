[logic]
use std::time::Duration;

use crate::features::reactivity::timing::saves_itself::{SavesItselfProps, saves_itself};

[previews "Sandbox/Saves itself" layout:padded]
A title written once the typing rests, at once with the button, and as the page goes.

[preview "Saves itself"]
saves_itself

[play]
let title = || by_role(Role::TextInput);
canvas.type_text(title(), "!")?;
canvas.expect_text("Saving…")?;
canvas.advance(Duration::from_millis(400))?;
canvas.type_text(title(), "!")?;
canvas.advance(Duration::from_millis(400))?;
canvas.expect_text("Saving…")?;
canvas.advance(Duration::from_millis(100))?;
canvas.expect_text("Saved: Notes!!")?;
canvas.type_text(title(), "?")?;
canvas.click(by_role(Role::Button).named("Save now"))?;
canvas.expect_text("Saved: Notes!!?")?;
