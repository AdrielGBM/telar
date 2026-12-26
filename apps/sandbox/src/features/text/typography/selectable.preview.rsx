[logic]
use crate::features::text::typography::selectable::{SelectableProps, selectable};
use telar::preview::{by_role, by_text};

[previews "Sandbox/Selectable text" layout:padded]
Text a person selects and copies. A finger held on a word selects it, with a handle at each end to stretch it and a bar over it to copy it or take the whole block.

[preview "Held by a finger"]
selectable

[play]
canvas.long_press(by_text(
    "Drag across these lines to select them, double-click a word or click three times for a paragraph.",
))?;
canvas.expect(by_role(Role::Button).named("Copy"))?;
