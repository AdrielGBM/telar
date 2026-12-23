[logic]
use crate::shared::{PictureProps, picture};
use telar::preview::{Play, by_role};
use telar::{Key, NamedKey, Role, current_direction};

/// The arrows that move to the next tab and back on `canvas`: right to left the next tab is to the left.
fn arrows(canvas: &Play) -> (NamedKey, NamedKey) {
    match canvas.canvas().with_entered(current_direction).is_rtl() {
        true => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        false => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
    }
}

[previews "Navigation/Tabs" layout:centered props:(TabsProps<&'static str>)]
A bar of tabs choosing one value, and after it the panel of the tab chosen. The bar is one stop in the tab order: the arrows move from tab to tab and choose the one they reach, passing over a disabled one. A panel is built the first time its tab is chosen and kept from then on, so what it holds keeps its state.

[preview "Default" tags:[stateful] matrix:[(mode size) (mode dir)]]
tabs value:(signal("design")) label:"Tabs" size:regular width:320
    tab value:"design" label:"Design"
        text "Fill, stroke and effects of the selected layer."
    tab value:"prototype" label:"Prototype"
        text "Where a click on the selected layer leads."
    tab value:"code" label:"Code"
        text "The selected layer written as markup."

[play]
let design = by_role(Role::Tab).named("Design");
let prototype = by_role(Role::Tab).named("Prototype");
let code = by_role(Role::Tab).named("Code");
let (forward, backward) = arrows(canvas);
canvas.expect(by_role(Role::TabList).named("Tabs"))?;
canvas.expect_toggled(design.clone(), true)?;
canvas.expect(by_role(Role::TabPanel).named("Design"))?;
canvas.expect_text("Fill, stroke and effects of the selected layer.")?;
canvas.click(prototype.clone())?;
canvas.expect_toggled(prototype.clone(), true)?;
canvas.expect_toggled(design.clone(), false)?;
canvas.expect(by_role(Role::TabPanel).named("Prototype"))?;
canvas.expect_absent(by_role(Role::TabPanel).named("Design"))?;
canvas.expect_no_text("Fill, stroke and effects of the selected layer.")?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_focused(code.clone())?;
canvas.expect_toggled(code.clone(), true)?;
canvas.expect_text("The selected layer written as markup.")?;
canvas.press(Key::Named(forward.clone()))?;
canvas.expect_focused(design.clone())?;
canvas.expect_toggled(design.clone(), true)?;
canvas.press(Key::Named(backward.clone()))?;
canvas.expect_toggled(code.clone(), true)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_focused(design.clone())?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_focused(code.clone())?;
canvas.expect_toggled(code, true)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(design, true)?;
canvas.expect_accessible()?;

[preview "Line" matrix:themes]
tabs value:(signal("design")) label:"Mode" appearance:TabsAppearance::Line width:320
    tab value:"design" label:"Design"
        switch label:"Clip content"
    tab value:"prototype" label:"Prototype"
        text "Where a click on the selected layer leads."
    tab value:"code" label:"Code"
        text "The selected layer written as markup."

[play]
let clip = by_role(Role::Switch).named("Clip content");
canvas.click(clip.clone())?;
canvas.expect_toggled(clip.clone(), true)?;
canvas.click(by_role(Role::Tab).named("Code"))?;
canvas.expect(by_role(Role::TabPanel).named("Code"))?;
canvas.expect_absent(clip.clone())?;
canvas.click(by_role(Role::Tab).named("Design"))?;
canvas.expect(by_role(Role::TabPanel).named("Design"))?;
canvas.expect_toggled(clip, true)?;
canvas.expect_accessible()?;

[preview "Vertical" matrix:themes]
tabs value:(signal("fill")) label:"Inspector" orientation:vertical width:360
    tab value:"layout" label:"Layout"
        text "Auto layout, 8 px between, packed to the start."
    tab value:"fill" label:"Fill"
        text "Solid, #2F6FEB at 100%."
    tab value:"stroke" label:"Stroke"
        text "Inside, 1 px, #1A1A1A."
    tab value:"effects" label:"Effects"
        text "A drop shadow, 4 px down, blurred 12 px."

[play]
let fill = by_role(Role::Tab).named("Fill");
canvas.expect(by_role(Role::TabPanel).named("Fill"))?;
canvas.click(fill.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_focused(by_role(Role::Tab).named("Stroke"))?;
canvas.expect(by_role(Role::TabPanel).named("Stroke"))?;
canvas.expect_text("Inside, 1 px, #1A1A1A.")?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_focused(by_role(Role::Tab).named("Layout"))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_focused(by_role(Role::Tab).named("Effects"))?;
canvas.expect_toggled(by_role(Role::Tab).named("Effects"), true)?;
canvas.expect_accessible()?;

[preview "A disabled tab" matrix:themes]
tabs value:(signal("design")) label:"Mode" width:320
    tab value:"design" label:"Design"
        text "Fill, stroke and effects of the selected layer."
    tab value:"prototype" label:"Prototype" disabled
        text "Where a click on the selected layer leads."
    tab value:"code" label:"Code"
        text "The selected layer written as markup."

[play]
let prototype = by_role(Role::Tab).named("Prototype");
let (forward, backward) = arrows(canvas);
canvas.expect_disabled(prototype.clone(), true)?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Tab).named("Design"))?;
canvas.press(Key::Named(forward))?;
canvas.expect_focused(by_role(Role::Tab).named("Code"))?;
canvas.expect_toggled(by_role(Role::Tab).named("Code"), true)?;
canvas.press(Key::Named(backward))?;
canvas.expect_focused(by_role(Role::Tab).named("Design"))?;
canvas.expect_toggled(prototype, false)?;
canvas.expect_accessible()?;

[preview "Icons" matrix:themes]
tabs value:(signal("design")) label:"Mode"
    tab value:"design" label:"Design"
        picture slot:"leading" icon:"lucide:layout-grid"
    tab value:"prototype" label:"Prototype"
        picture slot:"leading" icon:"lucide:play"
    tab value:"code" label:"Code"
        picture slot:"leading" icon:"lucide:file-text"

[play]
canvas.click(by_role(Role::Tab).named("Code"))?;
canvas.expect_toggled(by_role(Role::Tab).named("Code"), true)?;
canvas.expect_accessible()?;

[preview "Drawn as icons" matrix:themes]
tabs value:(signal("layers")) label:"Sidebar"
    tab value:"layers" label:"Layers" icon:"lucide:layers" shortcut:"Alt+1"
        text "Frame 1, Logo, Header and 9 more."
    tab value:"assets" label:"Assets" icon:"lucide:star" shortcut:"Alt+2"
        text "4 colors, 6 text styles, 18 components."
    tab value:"files" label:"Pages" icon:"lucide:file-text" shortcut:"Alt+3"
        text "Cover, Flows and Archive."

[play]
let assets = by_role(Role::Tab).named("Assets");
canvas.expect_no_text("Assets")?;
canvas.hover(assets.clone())?;
canvas.advance(std::time::Duration::from_secs(1))?;
canvas.expect_text("Assets")?;
canvas.click(assets.clone())?;
canvas.expect(by_role(Role::TabPanel).named("Assets"))?;
canvas.press(Key::Named(arrows(canvas).0))?;
canvas.expect_toggled(by_role(Role::Tab).named("Pages"), true)?;
canvas.expect_accessible()?;

[preview "With counts" matrix:themes]
tabs value:(signal("comments")) label:"Activity"
    tab value:"comments" label:"Comments"
        tag slot:"trailing" label:"3" size:small
        text "Three open threads on Frame 1."
    tab value:"history" label:"History"
        tag slot:"trailing" label:"12" size:small
        text "Twelve versions, the last saved 5 minutes ago."

[play]
canvas.expect(by_role(Role::Tab).named("Comments"))?;
canvas.expect_text("12")?;
canvas.click(by_role(Role::Tab).named("History"))?;
canvas.expect(by_role(Role::TabPanel).named("History"))?;
canvas.expect_accessible()?;

[preview "With tools at the end" matrix:themes]
tabs value:(signal("layers")) label:"Sidebar" width:360
    tab value:"layers" label:"Layers"
        text "Frame 1, Logo, Header and 9 more."
    tab value:"assets" label:"Assets"
        text "4 colors, 6 text styles, 18 components."
    button slot:"end" label:"Search layers" icon:"lucide:search" variant:ghost tone:ink
    button slot:"end" label:"Add a layer" icon:"lucide:plus" variant:ghost tone:ink

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::Tab).named("Layers"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Search layers"))?;
canvas.click(by_role(Role::Tab).named("Assets"))?;
canvas.expect(by_role(Role::TabPanel).named("Assets"))?;
canvas.expect_accessible()?;

[preview "Many tabs" matrix:themes]
tabs value:(signal("design")) label:"Panels" width:280
    tab value:"design" label:"Design"
    tab value:"prototype" label:"Prototype"
    tab value:"code" label:"Code"
    tab value:"comments" label:"Comments"
    tab value:"history" label:"History"
    tab value:"variables" label:"Variables"
    tab value:"styles" label:"Styles"
    tab value:"export" label:"Export"

[play]
let export = by_role(Role::Tab).named("Export");
canvas.click(by_role(Role::Tab).named("Design"))?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_focused(export.clone())?;
canvas.expect_toggled(export, true)?;
canvas.press(Key::Named(arrows(canvas).0))?;
canvas.expect_toggled(by_role(Role::Tab).named("Design"), true)?;
canvas.expect_absent(by_role(Role::TabPanel))?;
canvas.advance(std::time::Duration::from_secs(2))?;
canvas.expect_accessible()?;
