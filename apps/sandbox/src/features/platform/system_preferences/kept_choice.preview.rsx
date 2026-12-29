[logic]
use crate::features::platform::system_preferences::kept_choice::{
    KeptChoiceProps, kept_choice,
};

[previews "Sandbox/A kept choice" layout:padded]
A text size that is there the next time the application runs.

[preview "A kept choice"]
kept_choice

[play]
let size = by_role(Role::Slider).named("Text size");
canvas.expect_value(size.clone(), 16.0)?;
canvas.tab()?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(size, 28.0)?;
