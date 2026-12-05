[logic]
use telar::preview::by_role;
use telar::{ControlSize, Role};

[previews "Chrome/Window frame" layout:centered]
A titled, closable frame round what a surface drawn without the window system's decorations holds: a title strip in the theme's quiet surface, with the window's controls at its end, over the body. A frame that is its window's own moves it from the strip and is resized by the window system from its edges; a surface the application sizes itself, such as a panel, takes `on_resize` and draws a grip in the bottom corner at the end of the line. The card is square, as a window is, unless its `style` rounds it.

[preview "Resizable panel" values(size:ControlSize::Regular, wide:signal(360.0f32), tall:signal(220.0f32)) tags:[stateful] matrix:(mode size)]
col width:(wide.get()) height:(tall.get())
    window_frame title:"Settings" size:size on_close:(|| {}) on_resize:(move |width, height| { wide.set(width); tall.set(height) })
        col gap:8
            text "Drag the corner grip to resize the panel."
            text "It never gets smaller than 180 by 120."

[play]
canvas.expect(by_role(Role::Button).named("Close"))?;
canvas.click(by_role(Role::Button).named("Close"))?;
canvas.expect_action("on_close", 1)?;
canvas.expect_accessible()?;

[preview "Window controls" matrix:themes]
window_frame title:"Editor" minimize maximize on_close:(|| {}) width:360 height:200
    text "A frame drawn round a window of its own also offers minimize and maximize."

[play]
canvas.expect(by_role(Role::Button).named("Minimize"))?;
canvas.expect(by_role(Role::Button).named("Maximize"))?;
canvas.expect(by_role(Role::Button).named("Close"))?;
