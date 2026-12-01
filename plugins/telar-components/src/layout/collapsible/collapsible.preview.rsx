[logic]
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

const GRID: &str =
    "12 columns, 24 px apart, stretched across the frame with a 32 px margin on either side.";

[previews "Layout/Collapsible" layout:centered]
A control that shows and hides what it holds, under it and in the flow, pushing what follows. The control is the caller's, put in its `trigger` slot: a `button`, which a press, Enter or Space opens and shuts it with, and which a reader hears expanded or collapsed and pointing at what it shows. The collapsible draws nothing of its own, no frame and no chevron: what says which way it points is the trigger's to draw. What it holds is built once and keeps its state while it is shut. While it is `disabled` its trigger takes no press and Tab passes over it, and what it holds stays shown or hidden as it was. Nested in each other, as in “A small tree”, collapsibles are still buttons over what they show and nothing more: a reader meets no tree, the arrows do not walk them and nothing in them is selected. `tree_view` is the tree a reader navigates.

[preview "Default" args(open:false) tags:[stateful] matrix:themes]
collapsible open:open width:280
    button slot:"trigger" label:"Layout grid" variant:ghost tone:ink self:start
        row slot:"trailing"
            if $open
                glyph shape:Mark::ChevronUp
            else
                glyph shape:Mark::ChevronDown
    col pad_top:8
        text "{GRID}"

[play]
let grid = by_role(Role::Button).named("Layout grid");
canvas.expect_expanded(grid.clone(), false)?;
canvas.expect_no_text(GRID)?;
canvas.click(grid.clone())?;
canvas.expect_expanded(grid.clone(), true)?;
canvas.expect_text(GRID)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(grid.clone(), false)?;
canvas.expect_no_text(GRID)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(grid, true)?;
canvas.expect_text(GRID)?;
canvas.expect_accessible()?;

[preview "Settings panel" args(open:false) matrix:themes]
collapsible open:open width:280
    button slot:"trigger" label:"More options" variant:ghost tone:ink self:start
        row slot:"trailing"
            if $open
                glyph shape:Mark::ChevronUp
            else
                glyph shape:Mark::ChevronDown
    col gap:12 pad_top:8
        slider label:"Radius" value:(signal(8.0f32)) range:(0.0..=32.0) step:1 readout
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

[preview "A small tree" args(frame_1:true, header:false, frame_2:true, card:true) matrix:themes]
col width:240
    collapsible open:frame_1
        button slot:"trigger" label:"Frame 1" variant:ghost tone:ink self:start
            row slot:"leading"
                if $frame_1
                    glyph shape:Mark::ChevronDown
                else
                    glyph shape:Mark::ChevronForward
        col pad_start:20
            collapsible open:header
                button slot:"trigger" label:"Header" variant:ghost tone:ink self:start
                    row slot:"leading"
                        if $header
                            glyph shape:Mark::ChevronDown
                        else
                            glyph shape:Mark::ChevronForward
                col pad_start:48 gap:15 pad_y:8
                    text "Logo"
                    text "Navigation"
            col pad_start:28 gap:15 pad_y:8
                text "Hero image"
                text "Title"
    collapsible open:frame_2 disabled
        button slot:"trigger" label:"Frame 2" variant:ghost tone:ink self:start
            row slot:"leading"
                if $frame_2
                    glyph shape:Mark::ChevronDown
                else
                    glyph shape:Mark::ChevronForward
        col pad_start:20
            collapsible open:card
                button slot:"trigger" label:"Card" variant:ghost tone:ink self:start
                    row slot:"leading"
                        if $card
                            glyph shape:Mark::ChevronDown
                        else
                            glyph shape:Mark::ChevronForward
                col pad_start:48 pad_y:8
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
