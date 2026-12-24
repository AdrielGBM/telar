[logic]
use crate::strings;
use telar::preview::by_role;
use telar::{ControlSize, Role, Size};

/// The size the panel opens at.
fn panel() -> Size {
    Size::new(360.0, 220.0)
}

[previews "Chrome/Window frame" layout:centered]
A titled, closable frame round what a surface drawn without the window system's decorations holds: a title strip in the theme's quiet surface, with the window's controls at its end, over the body. A frame that is its window's own moves it from the strip and is resized by the window system from its edges; a surface the application sizes itself, such as a panel, binds its size to `peek_surface_size`, which handles on the body's inline-end and bottom edges write, the two meeting at the corner; Escape puts it back mid-drag. The card is square, as a window is, unless its `style` rounds it.

[preview "Default" args(size:ControlSize::Regular, surface:signal(panel())) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
col width:(surface.get().width) height:(surface.get().height)
    window_frame title:"Window frame" size:size on_close:(|| {}) surface_size:surface
        col gap:8
            text "Drag an edge or the corner to resize the panel."
            text "It never gets smaller than 180 by 120."

[play]
let close = by_role(Role::Button).named(canvas.within(|| strings::text(strings::CLOSE)));
canvas.expect(close.clone())?;
canvas.click(close)?;
canvas.expect_action("on_close", 1)?;
canvas.expect_accessible()?;

[preview "Window controls" matrix:themes]
window_frame title:"Editor" minimize_button maximize_button on_close:(|| {}) width:360 height:200
    text "A frame drawn round a window of its own also offers minimize and maximize."

[play]
canvas.expect(by_role(Role::Button).named("Minimize"))?;
canvas.expect(by_role(Role::Button).named("Maximize"))?;
canvas.expect(by_role(Role::Button).named("Close"))?;
