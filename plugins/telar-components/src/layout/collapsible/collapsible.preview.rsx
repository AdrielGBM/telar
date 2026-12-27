[logic]
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const GRID: &str =
    "12 columns, 24 px apart, stretched across the frame with a 32 px margin on either side.";

[previews "Layout/Collapsible" layout:centered]
A control that shows and hides what it holds, under it and in the flow, pushing what follows. The control is the caller's, put in its `trigger` slot: a `button`, which a press, Enter or Space opens and shuts it with, and which a reader hears expanded or collapsed and pointing at what it shows. The collapsible draws nothing of its own, no frame: the button in its trigger draws the shared disclosure chevron after its label, down while it is shut and up while it is open, as every control there does. What it holds is built once and keeps its state while it is shut. While it is `disabled` its trigger takes no press and Tab passes over it, and what it holds stays shown or hidden as it was. Nested in each other, as in “A small tree”, collapsibles are still buttons over what they show and nothing more: a reader meets no tree, the arrows do not walk them and nothing in them is selected. `tree_view` is the tree a reader navigates.

[preview "Default" signals(open:false) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
collapsible open:open width:280
    button slot:"trigger" label:"Collapsible" variant:ghost tone:ink align_self:start
    col pad_top:8
        text "{GRID}"

[play]
let collapsible = by_role(Role::Button).named("Collapsible");
canvas.expect_expanded(collapsible.clone(), false)?;
canvas.expect_no_text(GRID)?;
canvas.click(collapsible.clone())?;
canvas.expect_expanded(collapsible.clone(), true)?;
canvas.expect_text(GRID)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(collapsible.clone(), false)?;
canvas.expect_no_text(GRID)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(collapsible, true)?;
canvas.expect_text(GRID)?;
canvas.expect_accessible()?;

[preview "Settings panel" signals(open:false) matrix:themes]
collapsible open:open width:280
    button slot:"trigger" label:"More options" variant:ghost tone:ink align_self:start
    col gap:12 pad_top:8
        slider label:"Radius" value:(signal(8.0f32)) min:0 max:32 step:1 readout
        switch label:"Clip content"

[play]
let more = by_role(Role::Button).named("More options");
let radius = by_role(Role::Slider).named("Radius");
let clip = by_role(Role::Switch).named("Clip content");
canvas.expect_expanded(more.clone(), false)?;
canvas.expect_absent(radius.clone())?;
canvas.tab()?;
canvas.expect_focused(more.clone())?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(more.clone(), true)?;
canvas.tab()?;
canvas.expect_focused(radius.clone())?;
canvas.click(clip.clone())?;
canvas.expect_toggled(clip.clone(), true)?;
canvas.click(more.clone())?;
canvas.expect_expanded(more.clone(), false)?;
canvas.expect_absent(clip.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(more, true)?;
canvas.expect(radius)?;
canvas.expect_toggled(clip, true)?;
canvas.expect_accessible()?;

[preview "A small tree" signals(frame_1:true, header:false, frame_2:true, card:true) matrix:themes]
col width:240
    collapsible open:frame_1
        button slot:"trigger" label:"Frame 1" variant:ghost tone:ink align_self:start
        col pad_start:20
            collapsible open:header
                button slot:"trigger" label:"Header" variant:ghost tone:ink align_self:start
                col pad_start:36 gap:15 pad_y:8
                    text "Logo"
                    text "Navigation"
            col pad_start:16 gap:15 pad_y:8
                text "Hero image"
                text "Title"
    collapsible open:frame_2 disabled
        button slot:"trigger" label:"Frame 2" variant:ghost tone:ink align_self:start
        col pad_start:20
            collapsible open:card
                button slot:"trigger" label:"Card" variant:ghost tone:ink align_self:start
                col pad_start:36 pad_y:8
                    text "Price"

[play]
let frame_1 = by_role(Role::Button).named("Frame 1");
let header = by_role(Role::Button).named("Header");
let frame_2 = by_role(Role::Button).named("Frame 2");
let card = by_role(Role::Button).named("Card");
canvas.expect_absent(by_role(Role::Tree))?;
canvas.expect_expanded(frame_1.clone(), true)?;
canvas.expect_expanded(header.clone(), false)?;
canvas.expect_no_text("Logo")?;
canvas.tab()?;
canvas.expect_focused(frame_1)?;
canvas.tab()?;
canvas.expect_focused(header.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(header.clone(), true)?;
canvas.expect_text("Logo")?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(header.clone(), false)?;
canvas.expect_no_text("Logo")?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(header, true)?;
canvas.expect_disabled(frame_2.clone(), true)?;
canvas.expect_expanded(frame_2, true)?;
canvas.tab()?;
canvas.expect_focused(card.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(card.clone())?;
canvas.expect_expanded(card, true)?;
canvas.expect_text("Price")?;
canvas.expect_accessible()?;

[preview "With a mark of its own" matrix:themes]
let advanced = signal(true)
let history = signal(false)
let exports = signal(false)
col width:240 gap:8 align:start
    collapsible open:advanced
        button slot:"trigger" label:"Advanced" variant:outline
            if $open
                mark slot:"open_mark" with:open name:Mark::Dash
            else
                mark slot:"open_mark" with:open name:Mark::Plus
        text "Snap to pixels"
    collapsible open:history
        tag slot:"trigger" label:"History" variant:outline
            if $open
                mark slot:"open_mark" with:open name:Mark::Eye
            else
                mark slot:"open_mark" with:open name:Mark::EyeStruck
        text "Twelve versions"
    collapsible open:exports
        button slot:"trigger" label:"Exports" variant:outline open_mark:(Template::empty())
        text "PNG, SVG"

[play]
let advanced = by_role(Role::Button).named("Advanced");
let history = by_role(Role::Button).named("History");
let exports = by_role(Role::Button).named("Exports");
canvas.expect_expanded(advanced.clone(), true)?;
canvas.click(advanced.clone())?;
canvas.expect_expanded(advanced, false)?;
canvas.click(history.clone())?;
canvas.expect_expanded(history, true)?;
canvas.expect_text("Twelve versions")?;
canvas.click(exports.clone())?;
canvas.expect_expanded(exports, true)?;
canvas.expect_text("PNG, SVG")?;
canvas.expect_accessible()?;
