[logic]
use crate::{ResizeEdges, ResizeGrowth, strings};
use telar::preview::{by_role, by_text};
use telar::{Key, NamedKey, Role, Size};

[previews "Workbench/Resizable"]
Content in a box of the size the user gives it, with handles on its bottom edge and its inline-end edge: dragged, or stepped with the arrow keys, Home and End once one has focus. The end handle runs past the bottom over the corner the two meet at, where a drag resizes both ways; a drag from either edge taken past the other edge resizes that way too. An edge lights once the pointer rests on it, and both light at the corner. Escape during a drag puts the size back.

[preview "Default" tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
resizable content_size:(signal(Size::new(240.0, 160.0))) min:(Size::new(120.0, 80.0)) max:(Size::new(360.0, f32::INFINITY)) edges:(ResizeEdges::All) growth:(ResizeGrowth::Anchored) step:16
    col grow:1 pad:12 fill:(use_theme_tokens().surface_alt()) stroke:(use_theme_tokens().border()) stroke_width:1
        text "Resizable"

[play]
let [width, height] = [strings::RESIZE_WIDTH, strings::RESIZE_HEIGHT]
    .map(|key| by_role(Role::Splitter).named(canvas.within(|| strings::text(key))));
let (_, narrower) = canvas.line_arrows();
let outward = if canvas.direction().is_rtl() {
    -1.0
} else {
    1.0
};
canvas.tab()?;
canvas.expect_focused(height.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(height.clone(), 176.0)?;
canvas.tab()?;
canvas.expect_focused(width.clone())?;
canvas.press(Key::Named(narrower))?;
canvas.expect_value(width.clone(), 224.0)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(width.clone(), 360.0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(width.clone(), 120.0)?;
canvas.drag(width.clone(), 40.0 * outward, 0.0)?;
canvas.expect_value(width, 160.0)?;
canvas.expect_value(height, 176.0)?;
canvas.expect(by_text("Resizable"))?;

[preview "Rounded" tags:[stateful] matrix:themes]
resizable content_size:(signal(Size::new(240.0, 160.0))) min:(Size::new(120.0, 80.0)) radius:12.0
    col grow:1 pad:12 radius:12 fill:(use_theme_tokens().surface_alt()) stroke:(use_theme_tokens().border()) stroke_width:1
        text "Rounded panel"

[play]
canvas.expect(by_role(Role::Splitter).named("Resize width"))?;
canvas.expect(by_role(Role::Splitter).named("Resize height"))?;
canvas.expect(by_text("Rounded panel"))?;
