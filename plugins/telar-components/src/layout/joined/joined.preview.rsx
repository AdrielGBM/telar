[logic]
use crate::Mark;
use crate::shared;
use telar::preview::{by_role, by_text};
use telar::{ControlSize, Role};

/// What the split button's menu runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum SaveCommand {
    SaveAs,
    SaveCopy,
}

[previews "Layout/Joined" layout:centered]
Controls joined into one shape: a split button, an input with an action beside it, text standing before an address. Each control stays an action of its own, a Tab stop a reader hears by its own name inside a group named by the label; the corners square where two meet and their frames overlap, so one line stands between them, and the one hovered or holding focus is drawn over its neighbors.

[preview "Default" matrix:(mode dir)]
joined label:"Clipboard"
    button label:"Copy" variant:outline
    button label:"Paste" variant:outline
    button label:"Duplicate" variant:outline

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Copy"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Paste"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Duplicate"))?;
canvas.expect_accessible()?;

[preview "Sizes" matrix:themes]
col gap:(shared::gap_md(ControlSize::Regular)) align:start
    joined label:"Small"
        button label:"Copy" variant:outline size:small
        button label:"Paste" variant:outline size:small
    joined label:"Regular"
        button label:"Copy" variant:outline
        button label:"Paste" variant:outline
    joined label:"Large"
        button label:"Copy" variant:outline size:large
        button label:"Paste" variant:outline size:large

[play]
canvas.expect(by_text("Large"))?;
canvas.expect_accessible()?;

[preview "Down" matrix:themes]
joined label:"Arrange" orientation:vertical
    button label:"Bring to front" variant:outline
    button label:"Bring forward" variant:outline
    button label:"Send backward" variant:outline

[play]
canvas.expect(by_role(Role::Button).named("Bring forward"))?;
canvas.expect_accessible()?;

[preview "Separator" matrix:themes]
joined label:"History"
    button label:"Undo" icon:"lucide:rotate-ccw" variant:ghost tone:ink
    button label:"Redo" icon:"lucide:rotate-cw" variant:ghost tone:ink
    separator
    button label:"Clear history" icon:"lucide:trash" variant:ghost tone:ink

[play]
canvas.expect(by_role(Role::Separator))?;
canvas.expect(by_role(Role::Button).named("Clear history"))?;
canvas.expect_accessible()?;

[preview "Nested" matrix:themes]
row gap:(shared::gap_md(ControlSize::Regular)) align:center
    joined label:"View"
        button label:"Fit" variant:outline
        joined label:"Zoom" orientation:vertical
            button label:"Zoom in" icon:"lucide:zoom-in" variant:outline size:small
            button label:"Zoom out" icon:"lucide:zoom-out" variant:outline size:small
        button label:"Actual size" variant:outline
    joined label:"History"
        button label:"Undo" icon:"lucide:rotate-ccw" variant:outline
        button label:"Redo" icon:"lucide:rotate-cw" variant:outline

[play]
canvas.expect(by_role(Role::Button).named("Zoom in"))?;
canvas.expect(by_role(Role::Button).named("Redo"))?;
canvas.expect_accessible()?;

[preview "Split button" matrix:themes]
joined label:"Save"
    button label:"Save" variant:solid tone:accent
    menu on_activate:(|_| {})
        button slot:"trigger" label:"More ways to save" icon:Mark::ChevronDown variant:solid tone:accent
        item key:SaveCommand::SaveAs label:"Save as…"
        item key:SaveCommand::SaveCopy label:"Save a copy"

[play]
let more = by_role(Role::Button).named("More ways to save");
canvas.click(more.clone())?;
canvas.expect_expanded(more.clone(), true)?;
canvas.expect(by_role(Role::MenuItem).containing("Save a copy"))?;
canvas.expect_accessible()?;

[preview "With an input" matrix:themes]
joined label:"Share link"
    text_input label:"Share link" label_hidden value:(signal(String::from("telar.dev/s/7f3a"))) width:220
    button label:"Copy link" icon:"lucide:copy" variant:outline

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Share link"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Copy link"))?;
canvas.expect_accessible()?;

[preview "With a select" matrix:themes]
joined label:"Export"
    select label:"Format" label_hidden value:(signal(Some("png")))
        option value:"png" label:"PNG"
        option value:"svg" label:"SVG"
        option value:"pdf" label:"PDF"
    button label:"Export" variant:outline

[play]
canvas.expect_value(by_role(Role::ComboBox).named("Format"), "PNG")?;
canvas.expect_accessible()?;

[preview "With a popover" values(open:signal(false)) tags:[stateful] matrix:themes]
joined label:"Filters"
    button label:"Apply filters" variant:outline
    popover control:open label:"Filter options"
        button slot:"trigger" label:"Filter options" icon:"lucide:settings" variant:outline
        switch label:"Only mine"

[play]
let options = by_role(Role::Button).named("Filter options");
canvas.click(options.clone())?;
canvas.expect(by_role(Role::Dialog).named("Filter options"))?;
canvas.expect_expanded(options, true)?;

[preview "Fixed text" matrix:themes]
joined label:"Website"
    row surface a11y_label:"https://" align:center pad_x:(shared::control_pad_x(ControlSize::Regular)) fill:$theme.surface_alt
            stroke:(shared::control_border()) stroke_width:(shared::border_width()) radius:(shared::radius_control())
        text "https://" color:$theme.muted
    text_input label:"Website" label_hidden placeholder:"example.com" width:200

[play]
canvas.expect(by_text("https://"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::TextInput).named("Website"))?;
canvas.expect_accessible()?;
