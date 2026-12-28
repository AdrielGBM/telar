[logic]
use telar::preview::by_role;
use telar::{Align, Key, Modality, NamedKey, Role, Side, Variant};

[previews "Overlays/Popover" layout:centered]
A panel of controls that opens beside its trigger and takes the keyboard while it is open: Escape or a press away closes it, and the keyboard goes back to the trigger. A modeless one leaves the page beside it usable.

[preview "Default" args(open:signal(false)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
popover open:open label:"Popover" side:Side::Below size:regular on_open:(|| {}) on_close:(|| {})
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

[preview "Open" args(open:signal(true)) matrix:themes]
popover open:open label:"Filters"
    button slot:"trigger" label:"Filters"
    text_input label:"Name"
    switch label:"Only mine"

[play]
canvas.expect(by_role(Role::Dialog).named("Filters"))?;
canvas.expect_accessible()?;

[preview "Described, lined up with its end" args(open:signal(true), name:signal(String::new()), hidden:signal(false)) layout:padded matrix:themes]
row justify:end width:480
    popover open:open label:"Export" description:"Choose the format the selection is saved in." align:Align::End
        button slot:"trigger" label:"Export"
        text_input label:"File name" value:name
        switch label:"Include hidden layers" selected:hidden

[play]
canvas.expect(by_role(Role::Dialog).named("Export"))?;
canvas.expect_accessible()?;

[preview "On a narrow window" args(open:signal(false)) viewport:240x320 tags:[stateful]]
popover open:open label:"Filters"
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

[preview "On a sheet, clear of the system's bars" args(open:signal(true)) viewport:360x640 safe_area:40,0,34,0 tags:[stateful]]
popover open:open label:"Filters"
    button slot:"trigger" label:"Filters"
    text_input label:"Name"
    switch label:"Only mine"
    switch label:"Shared with me"

[play]
canvas.expect(by_role(Role::Dialog).named("Filters"))?;
canvas.expect_focused(by_role(Role::TextInput).named("Name"))?;
canvas.expect_accessible()?;

[preview "Beside a page still in use" args(open:signal(false), zoom:signal(100)) layout:padded tags:[stateful] matrix:themes]
row gap:8 align:center width:480
    popover open:open label:"Adjust" modality:Modality::Modeless on_close:(|| {})
        button slot:"trigger" label:"Adjust"
        text_input label:"Name"
    button label:"Zoom in" variant:outline on_press:(move |_| zoom.update(|zoom| *zoom += 10))
    text "{zoom.get()}%"

[play]
let adjust = by_role(Role::Button).named("Adjust");
let zoom_in = by_role(Role::Button).named("Zoom in");
let panel = by_role(Role::Dialog).named("Adjust");
canvas.click(adjust.clone())?;
canvas.expect_focused(by_role(Role::TextInput).named("Name"))?;
canvas.click(zoom_in.clone())?;
canvas.expect_text("110%")?;
canvas.expect(panel.clone())?;
canvas.expect_focused(zoom_in)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(panel.clone())?;
canvas.expect_accessible()?;
canvas.tab_back()?;
canvas.expect_focused(adjust.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(panel)?;
canvas.expect_action("on_close", 1)?;
canvas.expect_focused(adjust)?;

[preview "Modeless on a narrow window" args(open:signal(false), zoom:signal(100)) viewport:240x320 tags:[stateful]]
col gap:8 align:start
    button label:"Zoom in" variant:outline on_press:(move |_| zoom.update(|zoom| *zoom += 10))
    text "{zoom.get()}%"
    popover open:open label:"Adjust" modality:Modality::Modeless
        button slot:"trigger" label:"Adjust"
        text_input label:"Name"

[play]
let panel = by_role(Role::Dialog).named("Adjust");
canvas.click(by_role(Role::Button).named("Adjust"))?;
canvas.click(by_role(Role::Button).named("Zoom in"))?;
canvas.expect_text("110%")?;
canvas.expect(panel)?;
canvas.expect_accessible()?;

[preview "Read before acting" args(open:signal(false)) tags:[stateful]]
popover open:open label:"Reset" description:"Every setting goes back to what it was." initial_focus:InitialFocus::Panel
    button slot:"trigger" label:"Reset"
    button label:"Reset all"

[play]
canvas.click(by_role(Role::Button).named("Reset"))?;
canvas.expect_focused(by_role(Role::Dialog).named("Reset"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Reset all"))?;
