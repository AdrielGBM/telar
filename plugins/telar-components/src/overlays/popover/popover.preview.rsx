[logic]
use telar::preview::by_role;
use telar::{AnchorAlign, Key, NamedKey, Role, Side};

[previews "Overlays/Popover" layout:centered]
A panel of controls that opens beside its trigger and takes the keyboard while it is open: Escape or a press away closes it, and the keyboard goes back to the trigger.

[preview "Default" values(open:signal(false)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
popover control:open label:"Popover" side:Side::Below size:regular on_open:(|| {}) on_close:(|| {})
    button slot:"trigger" label:"Popover"
    text_input label:"Name"
    switch label:"Only mine"

[play]
let popover = by_role(Role::Button).named("Popover");
let panel = by_role(Role::Dialog).named("Popover");
canvas.expect_expanded(popover.clone(), false)?;
canvas.click(popover.clone())?;
canvas.expect_expanded(popover.clone(), true)?;
canvas.expect_action("on_open", 1)?;
canvas.expect_focused(by_role(Role::TextInput).named("Name"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(popover.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(panel.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.expect_expanded(popover.clone(), false)?;
canvas.expect_focused(popover.clone())?;
canvas.click(popover.clone())?;
canvas.expect(panel.clone())?;
canvas.expect_action("on_open", 2)?;
canvas.click_outside(panel.clone())?;
canvas.expect_absent(panel)?;
canvas.expect_action("on_close", 2)?;

[preview "Open" values(open:signal(true)) matrix:themes]
popover control:open label:"Filters"
    button slot:"trigger" label:"Filters"
    text_input label:"Name"
    switch label:"Only mine"

[play]
canvas.expect(by_role(Role::Dialog).named("Filters"))?;
canvas.expect_accessible()?;

[preview "Described, lined up with its end" values(open:signal(true), name:signal(String::new()), hidden:signal(false)) layout:padded matrix:themes]
row justify:end width:480
    popover control:open label:"Export" description:"Choose the format the selection is saved in." align:AnchorAlign::End
        button slot:"trigger" label:"Export"
        text_input label:"File name" value:name
        switch label:"Include hidden layers" selected:hidden

[play]
canvas.expect(by_role(Role::Dialog).named("Export"))?;
canvas.expect_accessible()?;

[preview "On a narrow window" values(open:signal(false)) viewport:240x320 tags:[stateful]]
popover control:open label:"Filters"
    button slot:"trigger" label:"Filters"
    text_input label:"Name"
    switch label:"Only mine"

[play]
let filters = by_role(Role::Button).named("Filters");
let panel = by_role(Role::Dialog).named("Filters");
canvas.click(filters.clone())?;
canvas.expect_focused(by_role(Role::TextInput).named("Name"))?;
canvas.click_outside(panel.clone())?;
canvas.expect_absent(panel.clone())?;
canvas.expect_focused(filters.clone())?;
canvas.click(filters)?;
canvas.expect(panel)?;
canvas.expect_accessible()?;

[preview "On a sheet, clear of the system's bars" values(open:signal(true)) viewport:360x640 safe_area:40,0,34,0 tags:[stateful]]
popover control:open label:"Filters"
    button slot:"trigger" label:"Filters"
    text_input label:"Name"
    switch label:"Only mine"
    switch label:"Shared with me"

[play]
canvas.expect(by_role(Role::Dialog).named("Filters"))?;
canvas.expect_focused(by_role(Role::TextInput).named("Name"))?;
canvas.expect_accessible()?;
