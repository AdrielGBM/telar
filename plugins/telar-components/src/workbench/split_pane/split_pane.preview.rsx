[logic]
use crate::{PaneLimit, SizedPane};
use telar::preview::{by_role, by_text};
use telar::{Key, NamedKey, Role};

[previews "Workbench/Split pane" layout:fullscreen]
Two panes divided by a splitter that resizes one of them, dragged or stepped with the arrow keys, Home and End going to its limits. A double-click or Enter collapses it, and so does a drag past halfway below its least size; Escape undoes a drag whole.

[preview "Default" args(size:240.0f32, collapsed:false) tags:[stateful] matrix:themes]
split_pane orientation:horizontal sized:SizedPane::First size:size collapsed:collapsed min:(PaneLimit::Px(120.0)) collapsible:true
    col slot:"first" pad:16 gap:8
        text "Layers"
        text "Header"
        text "Hero image"
    col slot:"second" pad:16
        text "Canvas"

[play]
let splitter = by_role(Role::Splitter);
canvas.tab()?;
canvas.expect_focused(splitter.clone())?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(splitter.clone(), 120.0)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(by_text("Layers"))?;
canvas.press(Key::Named(NamedKey::ArrowRight))?;
canvas.expect(by_text("Layers"))?;
canvas.expect_value(splitter, 120.0)?;

[preview "A panel below, folded to its heading" tags:[stateful]]
split_pane orientation:vertical sized:SizedPane::Second size:(signal(180.0)) min:(PaneLimit::Px(96.0)) max:(PaneLimit::Fraction(0.6)) collapsed_size:40
    col slot:"first" pad:16
        text "Canvas"
    col slot:"second" pad:12 gap:8
        text "Properties" font_weight:semibold
        text "Opacity 100%"
        text "Blend normal"

[play]
let splitter = by_role(Role::Splitter);
canvas.drag(splitter.clone(), 0.0, 200.0)?;
canvas.expect_value(splitter.clone(), 40.0)?;
canvas.expect(by_text("Properties"))?;
canvas.expect_focused(splitter.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_value(splitter, 180.0)?;
canvas.expect(by_text("Opacity 100%"))?;
