[logic]
use crate::features::layout::flex::scrolling::{ScrollingProps, scrolling};

[previews "Sandbox/Scrolling" layout:padded]
A list in a scroll with a padding of its own, which scrolls with it: there above the first item, and below the last once the list reaches its end.

[preview "Scrolling" viewport:360x240]
scrolling

[preview "Scrolling, at the end" viewport:360x240]
scrolling

[play]
canvas.tab()?;
canvas.press(telar::Key::Named(telar::NamedKey::End))?;
canvas.settle()?;
