[logic]
use crate::strings;
use telar::Role;
use telar::preview::by_role;

[previews "Chrome/Window controls" layout:centered]
The minimize, maximize and close buttons of a title bar an application draws itself, as one group named for the window: ghost buttons in the ink of the bar, each drawn as its mark and named in its tooltip. Maximize is named Restore and draws two squares while the window is maximized; close runs `on_close`, which closes the window unless the caller says otherwise.

[preview "Default" matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
window_controls size:regular on_close:(|| {})

[play]
let [minimize, maximize, close] = [strings::MINIMIZE, strings::MAXIMIZE, strings::CLOSE]
    .map(|key| canvas.within(|| strings::text(key)));
canvas.expect(by_role(Role::Button).named(minimize))?;
canvas.expect(by_role(Role::Button).named(maximize))?;
canvas.click(by_role(Role::Button).named(close))?;
canvas.expect_action("on_close", 1)?;
canvas.expect_accessible()?;

[preview "Close only" matrix:themes]
window_controls minimize_button:false maximize_button:false on_close:(|| {})

[play]
canvas.expect_absent(by_role(Role::Button).named("Minimize"))?;
canvas.expect_absent(by_role(Role::Button).named("Maximize"))?;
canvas.expect(by_role(Role::Button).named("Close"))?;
