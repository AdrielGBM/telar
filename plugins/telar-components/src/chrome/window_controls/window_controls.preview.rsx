[logic]
use telar::preview::by_role;
use telar::{ControlSize, Role};

[previews "Chrome/Window controls" layout:centered]
The minimize, maximize and close buttons of a title bar an application draws itself, as one group named for the window: ghost buttons in the ink of the bar, each drawn as its mark and named in its tooltip. Maximize is named Restore and draws two squares while the window is maximized; close runs `on_close`, which closes the window unless the caller says otherwise.

[preview "Default" values(size:ControlSize::Regular) matrix:(mode size)]
window_controls size:size on_close:(|| {})

[play]
canvas.expect(by_role(Role::Button).named("Minimize"))?;
canvas.expect(by_role(Role::Button).named("Maximize"))?;
canvas.click(by_role(Role::Button).named("Close"))?;
canvas.expect_action("on_close", 1)?;
canvas.expect_accessible()?;

[preview "Close only" matrix:themes]
window_controls minimize:false maximize:false on_close:(|| {})

[play]
canvas.expect_absent(by_role(Role::Button).named("Minimize"))?;
canvas.expect_absent(by_role(Role::Button).named("Maximize"))?;
canvas.expect(by_role(Role::Button).named("Close"))?;
