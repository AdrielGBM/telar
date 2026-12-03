[logic]
use crate::{ResizeEdges, ResizeGrowth};
use telar::preview::{by_role, by_text};
use telar::{Key, NamedKey, Role, Size};

[previews "Workbench/Resizable"]
Content in a box of the size the user gives it, with handles on its inline-end edge, its bottom edge and the corner between them: dragged, or stepped with the arrow keys, Home and End once an edge handle has focus. Escape during a drag puts the size back.

[preview "Default" tags:[stateful] matrix:themes]
resizable size:(signal(Size::new(240.0, 160.0))) min:(Size::new(120.0, 80.0)) max:(Size::new(360.0, f32::INFINITY)) edges:(ResizeEdges::All) growth:(ResizeGrowth::Anchored) step:16
    col grow:1 pad:12 fill:(use_theme_tokens().surface_alt()) stroke:(use_theme_tokens().border()) stroke_width:1
        text "Panel"

[play]
let width = by_role(Role::Splitter).named("Resize width");
let height = by_role(Role::Splitter).named("Resize height");
canvas.tab()?;
canvas.expect_focused(width.clone())?;
canvas.press(Key::Named(NamedKey::ArrowLeft))?;
canvas.expect_value(width.clone(), 224.0)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(width.clone(), 360.0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(width.clone(), 120.0)?;
canvas.tab()?;
canvas.expect_focused(height.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(height, 176.0)?;
canvas.drag(width.clone(), 40.0, 0.0)?;
canvas.expect_value(width, 160.0)?;
canvas.expect(by_text("Panel"))?;
