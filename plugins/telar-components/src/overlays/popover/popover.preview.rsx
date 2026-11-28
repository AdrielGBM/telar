[logic]
use telar::preview::by_role;
use telar::{Key, NamedKey, Role, Side};

[previews "Overlays/Popover" layout:centered]
A panel of controls that opens beside its trigger and takes the keyboard while it is open: Escape or a press away closes it, and the keyboard goes back to the trigger.

[preview "Default" values(open:signal(false)) tags:[stateful] matrix:themes]
popover control:open label:"Filters" side:Side::Below size:regular
    button slot:"trigger" label:"Filters" on_press:(move || open.toggle())
    text_input label:"Name"
    switch label:"Only mine"

[play]
let filters = by_role(Role::Button).named("Filters");
let panel = by_role(Role::Dialog).named("Filters");
canvas.expect_expanded(filters.clone(), false)?;
canvas.click(filters.clone())?;
canvas.expect_expanded(filters.clone(), true)?;
canvas.expect_focused(by_role(Role::TextInput).named("Name"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(filters.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(panel.clone())?;
canvas.expect_expanded(filters.clone(), false)?;
canvas.expect_focused(filters.clone())?;
canvas.click(filters.clone())?;
canvas.expect(panel.clone())?;
canvas.click_outside(panel.clone())?;
canvas.expect_absent(panel)?;

[preview "Open" values(open:signal(true)) matrix:themes]
popover control:open label:"Filters"
    button slot:"trigger" label:"Filters" on_press:(move || open.toggle())
    text_input label:"Name"
    switch label:"Only mine"

[play]
canvas.expect(by_role(Role::Dialog).named("Filters"))?;
canvas.expect_accessible()?;
