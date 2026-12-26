[logic]
use std::time::Duration;

use crate::{DrawerSnap, InitialFocus, strings};
use telar::preview::by_role;
use telar::{ControlSize, HeadingLevel, Key, Modality, NamedKey, PressAway, Role, Side};

[previews "Overlays/Drawer" layout:centered]
A panel pinned to an edge of the window over a scrim that dims the page, for what is worked on beside the page rather than answered before going on: filters, layers, settings. It opens from the control in its trigger slot or from its control, takes the keyboard onto the first control of its body or else of its footer, or else onto the panel itself, keeps Tab inside it, and closes with its Close, Escape or a press on the scrim, giving the keyboard back to where it was. A swipe toward its edge moves the panel with the hand and, let go of far or fast enough, puts it away, or else springs it back; a swipe on content that can still scroll that way scrolls it instead. Given snap points it rests at the first, settles at the nearest a swipe leaves it by, and with a handle on its open edge steps between them from the keyboard. What it holds starts over each time it opens. A modeless one draws no scrim and leaves the page usable beside it: a press on the page reaches it, Tab walks out of the drawer into the page and back, and Escape closes it only while the keyboard is inside it or on the button that opened it.

[preview "Default" args(open:signal(false), size:ControlSize::Regular) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
drawer open:open title:"Drawer" heading_level:HeadingLevel::Two description:"Used for every frame you export." side:Side::Start size:size on_open:(|| {}) on_opened:(|| {}) on_close:(|| {})
    button slot:"trigger" label:"Drawer" size:size
    text_input label:"File name" size:size width:100%
    switch label:"Include background" size:size
    button slot:"footer" label:"Reset" variant:outline size:size
    button slot:"footer" label:"Export" size:size on_press:(move |_| open.set(false))

[play]
let opener = by_role(Role::Button).named("Drawer");
let name = by_role(Role::TextInput).named("File name");
let drawer = by_role(Role::Dialog).named("Drawer");
let close = by_role(Role::Button).named(canvas.within(|| strings::text(strings::CLOSE)));
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_expanded(opener.clone(), true)?;
canvas.expect_action("on_open", 1)?;
canvas.expect_action("on_opened", 1)?;
canvas.expect(drawer.clone())?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Drawer"))?;
canvas.expect_described(drawer.clone(), "Used for every frame you export.")?;
canvas.expect_focused(name.clone())?;
canvas.expect_accessible()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Switch).named("Include background"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Reset"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Export"))?;
canvas.tab()?;
canvas.expect_focused(close.clone())?;
canvas.tab()?;
canvas.expect_focused(name.clone())?;
canvas.type_text(name.clone(), "Logo")?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(drawer.clone())?;
canvas.expect_focused(drawer.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_focused(opener.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.expect_expanded(opener.clone(), false)?;
canvas.click(opener.clone())?;
canvas.expect_value(name.clone(), "")?;
canvas.expect_action("on_open", 2)?;
canvas.click(close)?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_focused(opener.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.click(opener.clone())?;
canvas.expect_action("on_open", 3)?;
canvas.expect(drawer.clone())?;
canvas.click_outside(drawer.clone())?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_action("on_close", 3)?;
canvas.click(opener.clone())?;
canvas.expect_action("on_open", 4)?;
canvas.expect_action("on_opened", 4)?;
canvas.click(by_role(Role::Button).named("Export"))?;
canvas.expect_absent(drawer)?;
canvas.expect_focused(opener)?;
canvas.expect_action("on_close", 4)?;

[preview "Open" args(open:signal(true)) tags:[stateful] matrix:themes]
drawer open:open title:"Filter layers" description:"Show only the layers of these kinds."
    button slot:"trigger" label:"Filter…"
    checkbox label:"Frames" selected:(signal(true))
    checkbox label:"Text" selected:(signal(true))
    checkbox label:"Images"
    button slot:"footer" label:"Reset" variant:outline
    button slot:"footer" label:"Apply" on_press:(move |_| open.set(false))

[play]
let drawer = by_role(Role::Dialog).named("Filter layers");
canvas.expect(drawer.clone())?;
canvas.expect_described(drawer.clone(), "Show only the layers of these kinds.")?;
canvas.expect_focused(by_role(Role::CheckBox).named("Frames"))?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Button).named("Apply"))?;
canvas.expect_absent(drawer.clone())?;
canvas.click(by_role(Role::Button).named("Filter…"))?;
canvas.expect(drawer)?;

[preview "At the end" args(open:signal(true)) tags:[stateful]]
drawer open:open title:"Inspector" side:Side::End
    button slot:"trigger" label:"Inspect"
    number_input label:"Width" unit:"px" min:1 max:4096 value:(signal(1280.0))
    number_input label:"Height" unit:"px" min:1 max:4096 value:(signal(720.0))

[play]
canvas.expect(by_role(Role::Dialog).named("Inspector"))?;
canvas.expect_focused(by_role(Role::SpinButton).named("Width"))?;
canvas.expect_accessible()?;

[preview "Modeless" args(open:signal(true), zoom:signal(100)) tags:[stateful] matrix:themes]
row gap:8 align:center
    drawer open:open title:"Inspector" side:Side::End extent:240 modality:Modality::Modeless on_close:(|| {})
        button slot:"trigger" label:"Inspect"
        number_input label:"Width" unit:"px" min:1 max:4096 value:(signal(1280.0))
    button label:"Zoom in" variant:outline on_press:(move |_| zoom.update(|zoom| *zoom += 10))
    text "{zoom.get()}%"

[play]
let opener = by_role(Role::Button).named("Inspect");
let zoom_in = by_role(Role::Button).named("Zoom in");
let width = by_role(Role::SpinButton).named("Width");
let close = by_role(Role::Button).named("Close");
let drawer = by_role(Role::Dialog).named("Inspector");
canvas.expect(drawer.clone())?;
canvas.expect_focused(width.clone())?;
canvas.expect(zoom_in.clone())?;
canvas.expect_accessible()?;
canvas.tab_back()?;
canvas.expect_focused(close.clone())?;
canvas.tab_back()?;
canvas.expect_focused(zoom_in.clone())?;
canvas.tab()?;
canvas.expect_focused(close.clone())?;
canvas.tab()?;
canvas.expect_focused(width.clone())?;
canvas.click(zoom_in.clone())?;
canvas.expect_text("110%")?;
canvas.expect(drawer.clone())?;
canvas.expect_focused(zoom_in.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(drawer.clone())?;
canvas.expect_focused(zoom_in.clone())?;
canvas.expect_action("on_close", 0)?;
canvas.tab_back()?;
canvas.expect_focused(opener.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_focused(opener.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.click(opener.clone())?;
canvas.expect(drawer.clone())?;
canvas.expect_focused(width.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(drawer.clone())?;
canvas.expect_focused(drawer.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_focused(opener.clone())?;
canvas.expect_action("on_close", 2)?;
canvas.click(opener.clone())?;
canvas.expect(drawer.clone())?;
canvas.tab_back()?;
canvas.expect_focused(close)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect(drawer.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_action("on_close", 3)?;
canvas.click(opener.clone())?;
canvas.expect(drawer.clone())?;
canvas.click(opener.clone())?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_action("on_close", 4)?;
canvas.click(opener)?;
canvas.expect(drawer)?;

[preview "Below" args(open:signal(true)) tags:[stateful]]
drawer open:open title:"Version history" side:Side::Below
    button slot:"trigger" label:"History"
    text "Today, 10:42 — Logo moved to Frame 1"
    text "Yesterday, 18:05 — Frame 1 added"
    button slot:"footer" label:"Restore" on_press:(move |_| open.set(false))

[play]
canvas.expect(by_role(Role::Dialog).named("Version history"))?;
canvas.expect_focused(by_role(Role::Button).named("Restore"))?;
canvas.expect_accessible()?;

[preview "Handle and snap points" args(open:signal(true)) tags:[stateful] viewport:480x480 matrix:themes]
drawer open:open title:"Layers" side:Side::Below snaps:(vec![DrawerSnap::Fraction(0.4), DrawerSnap::Fraction(0.8)]) handle:true on_close:(|| {})
    button slot:"trigger" label:"Layers"
    for layer in 0..12
        text "Layer {layer}"

[play]
let handle = by_role(Role::Splitter).named("Resize");
let drawer = by_role(Role::Dialog).named("Layers");
canvas.expect(drawer.clone())?;
canvas.expect_value(handle.clone(), 40.0)?;
canvas.expect_accessible()?;
canvas.click(handle.clone())?;
canvas.expect_focused(handle.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(handle.clone(), 80.0)?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_value(handle.clone(), 80.0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(handle.clone(), 40.0)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_value(handle.clone(), 80.0)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(handle.clone(), 40.0)?;
canvas.expect(drawer.clone())?;
canvas.drag(handle.clone(), 0.0, 40.0)?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect(drawer.clone())?;
canvas.expect_value(handle.clone(), 40.0)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.fling(handle.clone(), 0.0, 60.0)?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_value(handle.clone(), 40.0)?;
canvas.expect_action("on_close", 0)?;
canvas.drag(handle.clone(), 0.0, 400.0)?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.click(by_role(Role::Button).named("Layers"))?;
canvas.expect(drawer)?;
canvas.expect_value(handle, 40.0)?;

[preview "Held where it rests" args(open:signal(true), snapped:signal(0_usize)) tags:[stateful] viewport:480x480 matrix:themes]
drawer open:open title:"Comments" side:Side::Below snaps:(vec![DrawerSnap::Fraction(0.4), DrawerSnap::Fraction(0.8)]) snapped:snapped handle:true on_snapped_change:(|_at: usize| {})
    button slot:"trigger" label:"Comments"
    if snapped.get() == 1
        text "Showing every comment"
    else
        text "Showing the latest comments"
    button label:"Show all" variant:outline on_press:(move |_| snapped.set(1))
    for comment in 0..8
        text "Comment {comment} on Frame 1"

[play]
let handle = by_role(Role::Splitter).named("Resize");
canvas.expect_value(handle.clone(), 40.0)?;
canvas.expect_text("Showing the latest comments")?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Button).named("Show all"))?;
canvas.expect_value(handle.clone(), 80.0)?;
canvas.expect_text("Showing every comment")?;
canvas.expect_action("on_snapped_change", 0)?;
canvas.click(handle.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_value(handle.clone(), 40.0)?;
canvas.expect_text("Showing the latest comments")?;
canvas.expect_action("on_snapped_change", 1)?;

[preview "Without a Close" args(open:signal(true)) tags:[stateful] matrix:themes]
drawer open:open title:"Export settings" close_button:false
    button slot:"trigger" label:"Settings"
    switch label:"Include background"
    switch label:"Export every frame"
    button slot:"footer" label:"Done" on_press:(move |_| open.set(false))

[play]
let drawer = by_role(Role::Dialog).named("Export settings");
canvas.expect(drawer.clone())?;
canvas.expect_absent(by_role(Role::Button).named("Close"))?;
canvas.expect_focused(by_role(Role::Switch).named("Include background"))?;
canvas.expect_accessible()?;
canvas.click(by_role(Role::Button).named("Done"))?;
canvas.expect_absent(drawer.clone())?;
canvas.click(by_role(Role::Button).named("Settings"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(drawer.clone())?;
canvas.click(by_role(Role::Button).named("Settings"))?;
canvas.click_outside(drawer.clone())?;
canvas.expect_absent(drawer.clone())?;
canvas.click(by_role(Role::Button).named("Settings"))?;
canvas.expect(drawer)?;

[preview "A press on the scrim keeps it" args(open:signal(true)) tags:[stateful] matrix:themes]
drawer open:open title:"New comment" side:Side::End press_away:PressAway::Holds on_close:(|| {})
    button slot:"trigger" label:"Add comment"
    text_input label:"Comment" value:(signal("The logo sits too close to the edge".to_string())) width:100%
    button slot:"footer" label:"Discard" variant:outline on_press:(move |_| open.set(false))
    button slot:"footer" label:"Post" on_press:(move |_| open.set(false))

[play]
let drawer = by_role(Role::Dialog).named("New comment");
canvas.expect_focused(by_role(Role::TextInput).named("Comment"))?;
canvas.expect_accessible()?;
canvas.click_outside(drawer.clone())?;
canvas.expect(drawer.clone())?;
canvas.expect_action("on_close", 0)?;
canvas.click(by_role(Role::Button).named("Close"))?;
canvas.expect_absent(drawer.clone())?;
canvas.expect_action("on_close", 1)?;
canvas.click(by_role(Role::Button).named("Add comment"))?;
canvas.expect(drawer)?;

[preview "Opens on its panel" args(open:signal(true)) tags:[stateful] matrix:themes]
drawer open:open title:"Find a layer" initial_focus:InitialFocus::Panel
    button slot:"trigger" label:"Find"
    text_input label:"Layer name" width:100%
    text "Frame 1"
    text "Logo"

[play]
let drawer = by_role(Role::Dialog).named("Find a layer");
canvas.expect_focused(drawer.clone())?;
canvas.expect_accessible()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Close"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Layer name"))?;

[preview "A control named for the keyboard" args(open:signal(true)) tags:[stateful] matrix:themes]
drawer open:open title:"Layer" side:Side::End
    button slot:"trigger" label:"Layer"
    switch label:"Visible" selected:(signal(true))
    switch label:"Locked"
    text_input label:"Name" value:(signal("Logo".to_string())) width:100% autofocus

[play]
canvas.expect_focused(by_role(Role::TextInput).named("Name"))?;
canvas.expect_accessible()?;
canvas.tab_back()?;
canvas.expect_focused(by_role(Role::Switch).named("Locked"))?;

[preview "Long body" args(open:signal(true)) tags:[stateful] viewport:480x360 matrix:themes]
drawer open:open title:"Assets"
    button slot:"trigger" label:"Assets"
    for line in 0..40
        text "Image {line}.png"
    button slot:"footer" label:"Import" on_press:(move |_| open.set(false))

[play]
canvas.expect(by_role(Role::Dialog).named("Assets"))?;
canvas.expect(by_role(Role::Button).named("Import"))?;
canvas.expect(by_role(Role::Button).named("Close"))?;
canvas.expect_accessible()?;

[preview "A header that stays put" signals(query:String::new()) args(open:signal(true)) tags:[stateful] viewport:480x360 matrix:themes]
drawer open:open title:"Assets"
    button slot:"trigger" label:"Assets"
    text_input slot:"header" label:"Search the assets" label_hidden value:query placeholder:"Search" width:100%
    for line in 0..40
        text "Image {line}.png"

[play]
let field = by_role(Role::TextInput).named("Search the assets");
canvas.expect(field.clone())?;
canvas.tab()?;
canvas.expect_accessible()?;
canvas.type_text(field, "Image")?;
canvas.expect_value(by_role(Role::TextInput).named("Search the assets"), "Image")?;

[preview "Narrow window" args(open:signal(true)) viewport:240x320 tags:[stateful]]
drawer open:open title:"Layers" extent:320
    button slot:"trigger" label:"Layers"
    text "Frame 1"
    text "Logo"

[play]
canvas.expect_focused(by_role(Role::Dialog).named("Layers"))?;
canvas.expect_accessible()?;

[preview "Right to left" args(open:signal(true)) dir:rtl tags:[stateful]]
drawer open:open title:"Comments" side:Side::End
    button slot:"trigger" label:"Comments"
    text_input label:"Reply" width:100%

[play]
canvas.expect(by_role(Role::Dialog).named("Comments"))?;
canvas.expect_focused(by_role(Role::TextInput).named("Reply"))?;
canvas.expect_accessible()?;

[preview "Clear of the system's bars" args(open:signal(true)) viewport:360x640 safe_area:40,0,34,0 tags:[stateful]]
drawer open:open title:"Layers" description:"Every layer of the page." side:Side::Start extent:280
    button slot:"trigger" label:"Layers"
    for layer in 0..24
        text "Layer {layer}"
    button slot:"footer" label:"New layer" on_press:(move |_| open.set(false))

[play]
canvas.expect(by_role(Role::Dialog).named("Layers"))?;
canvas.expect(by_role(Role::Button).named("New layer"))?;
canvas.expect_accessible()?;
