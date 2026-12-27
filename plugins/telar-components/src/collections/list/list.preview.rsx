[logic]
use crate::shared::{IconContentProps, Mark, icon_content};
use telar::preview::by_role;
use telar::{Key, Link, Location, NamedKey, Role, external};

/// A font the file uses, by its id and the name it shows.
#[derive(Clone, PartialEq)]
struct Font {
    id: &'static str,
    name: &'static str,
}

/// The fonts the file uses, in the order the font picker lists them.
fn fonts() -> Vec<Font> {
    [
        ("halden", "Halden Sans"),
        ("mirro", "Mirro Mono"),
        ("vessel", "Vessel Serif"),
        ("quill", "Quill Script"),
        ("arbor", "Arbor Grotesk"),
        ("tessel", "Tessel Display"),
    ]
    .into_iter()
    .map(|(id, name)| Font { id, name })
    .collect()
}

/// The name of the font `id` names, for the line under the font picker.
fn font_name(id: Option<&'static str>) -> &'static str {
    fonts()
        .into_iter()
        .find(|font| Some(font.id) == id)
        .map_or("nothing", |font| font.name)
}

/// One saved version of the file, by its number.
#[derive(Clone, PartialEq)]
struct Version {
    number: u32,
    title: String,
    saved: String,
}

/// The file's version history, newest first: two thousand saves, one every quarter of an hour.
fn versions() -> Vec<Version> {
    (1..=2_000u32)
        .rev()
        .map(|number| {
            let minutes = number * 15;
            Version {
                number,
                title: format!("Version {number}"),
                saved: format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60),
            }
        })
        .collect()
}

/// What changed in each of the last versions, as the people who saved them wrote it down.
fn notes() -> Vec<Version> {
    const SAID: [&str; 5] = [
        "Moved the logo into the header and nudged it to line up with the title",
        "Autosave",
        "Swapped the hero image for the cropped one, masked by a rounded rectangle",
        "Renamed Header to Top bar",
        "Published the buttons, the cards and the text styles to the team library",
    ];
    (1..=40u32)
        .rev()
        .map(|number| Version {
            number,
            title: format!("{number}. {}", SAID[number as usize % SAID.len()]),
            saved: format!("{}:{:02}", 9 + number / 6, number * 7 % 60),
        })
        .collect()
}

[previews "Collections/List" layout:centered props:(ListProps<&'static str>)]
Rows to choose one or several from, written as its children: `item`s, each named by its `key:` or by the `key` of the loop it is in, over a reading or any other value, `group`s of them under a heading, and `separator`s between them. Only the rows on screen are built, so a list of thousands costs what a screenful does. A row under an `if` or a `match` names itself with `key:`, a row is left out by an `if` around it rather than hidden with `shown:`, and a loop in a list is never `virtual`, since the list windows its rows itself. The keyboard walks a cursor over the rows, passing over rules and disabled rows, with the arrows, Home and End, Page Up and Page Down and type-ahead on the labels; Enter, Space or a press chooses a row, and Enter or a double press activates it. Bound to a selection of many, it takes several rows with Ctrl or Command, Shift and Shift with the arrows. A reader hears a list box of options, each by its label, described by its group's heading and its detail, chosen, disabled and where it sits among the rows of its group. With no rows, the list says so.

[preview "Default" tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
list selection:(signal(Some("logo"))) label:"List" size:regular on_activate:(|_| {}) on_change:(|_| {}) width:260 height:280
    item key:"frame-1" label:"Frame 1"
        icon_content slot:"leading" icon:"lucide:layout-grid"
    item key:"header" label:"Header"
        icon_content slot:"leading" icon:"lucide:group"
    item key:"logo" label:"Logo"
        icon_content slot:"leading" icon:"lucide:square"
    item key:"hero" label:"Hero image"
        icon_content slot:"leading" icon:"lucide:square"
    item key:"title" label:"Title"
        icon_content slot:"leading" icon:"lucide:file-text"
    separator
    item key:"background" label:"Background"
        icon_content slot:"leading" icon:"lucide:square"

[play]
let layer = |name| by_role(Role::Option).named(name);
canvas.expect(by_role(Role::ListBox).named("List"))?;
canvas.expect_toggled(layer("Logo"), true)?;
canvas.click(layer("Title"))?;
canvas.expect_toggled(layer("Title"), true)?;
canvas.expect_toggled(layer("Logo"), false)?;
canvas.expect_action("on_change", 1)?;
canvas.expect_action("on_activate", 0)?;
canvas.double_click(layer("Title"))?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_action("on_change", 1)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(layer("Background"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(layer("Frame 1"))?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_cursor(layer("Background"))?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_cursor(layer("Frame 1"))?;
canvas.press(Key::Char('h'))?;
canvas.expect_cursor(layer("Header"))?;
canvas.press(Key::Char('e'))?;
canvas.press(Key::Char('r'))?;
canvas.expect_cursor(layer("Hero image"))?;
canvas.expect_toggled(layer("Title"), true)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(layer("Hero image"), true)?;
canvas.expect_toggled(layer("Title"), false)?;
canvas.expect_action("on_activate", 2)?;
canvas.expect_action("on_change", 2)?;
canvas.expect_accessible()?;

[preview "Several at once" args(chosen:signal(vec!["halden", "vessel"]), active:signal(Some("vessel"))) tags:[stateful] matrix:themes]
col gap:8 width:260
    list selection:(Selection::Many {
                rows: chosen.into(),
                active: Some(active.into()),
            }) label:"Fonts" height:240
        for font in fonts() key font.id
            item label:($font.name)
    text "Shift extends from {font_name(active.get())}" font_size:13 color:$theme.muted

[play]
let font = |name| by_role(Role::Option).named(name);
canvas.expect(by_role(Role::ListBox).named("Fonts"))?;
canvas.expect_toggled(font("Halden Sans"), true)?;
canvas.expect_toggled(font("Vessel Serif"), true)?;
canvas.expect_toggled(font("Mirro Mono"), false)?;
canvas.expect_text("Shift extends from Vessel Serif")?;
canvas.click_with(font("Arbor Grotesk"), "Shift")?;
canvas.expect_toggled(font("Vessel Serif"), true)?;
canvas.expect_toggled(font("Quill Script"), true)?;
canvas.expect_toggled(font("Arbor Grotesk"), true)?;
canvas.expect_toggled(font("Halden Sans"), false)?;
canvas.expect_text("Shift extends from Vessel Serif")?;
canvas.click(font("Mirro Mono"))?;
canvas.expect_toggled(font("Mirro Mono"), true)?;
canvas.expect_toggled(font("Vessel Serif"), false)?;
canvas.expect_text("Shift extends from Mirro Mono")?;
canvas.click_with(font("Tessel Display"), "Mod")?;
canvas.expect_toggled(font("Tessel Display"), true)?;
canvas.expect_toggled(font("Mirro Mono"), true)?;
canvas.expect_text("Shift extends from Tessel Display")?;
canvas.press_with(Key::Named(NamedKey::ArrowUp), "Shift")?;
canvas.expect_toggled(font("Arbor Grotesk"), true)?;
canvas.expect_toggled(font("Tessel Display"), true)?;
canvas.expect_toggled(font("Mirro Mono"), false)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(font("Arbor Grotesk"), false)?;
canvas.expect_text("Shift extends from Arbor Grotesk")?;
canvas.press_with(Key::Char('a'), "Mod")?;
canvas.expect_toggled(font("Halden Sans"), true)?;
canvas.expect_toggled(font("Arbor Grotesk"), true)?;
canvas.expect_toggled(font("Tessel Display"), true)?;
canvas.expect_accessible()?;

[preview "Two thousand rows" tags:[stateful] matrix:themes props:(ListProps<u32>)]
list selection:(signal(Some(1_998))) label:"Version history" on_activate:(|_| {}) width:280 height:320
    for version in versions() key version.number
        item label:($version.title.clone()) detail:($version.saved.clone())

[play]
let version = |name| by_role(Role::Option).named(name);
canvas.expect(by_role(Role::ListBox).named("Version history"))?;
canvas.expect_toggled(version("Version 1998"), true)?;
canvas.expect_described(version("Version 1998"), "19:30")?;
canvas.click(version("Version 1999"))?;
canvas.expect_toggled(version("Version 1999"), true)?;
canvas.expect_toggled(version("Version 1998"), false)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_cursor(version("Version 1"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(version("Version 1"), true)?;
canvas.expect_action("on_activate", 1)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_cursor(version("Version 2000"))?;
canvas.expect_accessible()?;

[preview "Groups" args(chosen:signal(Some("vessel"))) tags:[stateful] matrix:themes]
list selection:chosen label:"Fonts" width:260 height:300
    group label:"In this file"
        item key:"halden" label:"Halden Sans"
        item key:"mirro" label:"Mirro Mono"
    separator
    group label:"Team library"
        for typeface in fonts().into_iter().skip(2) key typeface.id
            item label:($typeface.name)

[play]
let font = |name| by_role(Role::Option).named(name);
canvas.expect(by_role(Role::ListBox).named("Fonts"))?;
canvas.expect_text("In this file")?;
canvas.expect_text("Team library")?;
canvas.expect_toggled(font("Vessel Serif"), true)?;
let group = |name| by_role(Role::NamedGroup).named(name);
canvas.expect_inside(font("Vessel Serif"), group("Team library"))?;
canvas.expect_inside(font("Mirro Mono"), group("In this file"))?;
canvas.click(font("Mirro Mono"))?;
canvas.expect_toggled(font("Mirro Mono"), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(font("Vessel Serif"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(font("Vessel Serif"), true)?;
canvas.expect_toggled(font("Mirro Mono"), false)?;
canvas.expect_accessible()?;

[preview "Disabled rows" matrix:themes]
list label:"Libraries" width:260 height:220
    item key:"local" label:"Local components"
    item key:"team" label:"Team library" detail:"Offline" disabled
    item key:"brand" label:"Brand kit"
    item key:"icons" label:"Icon set"
    item key:"archive" label:"Archived library" disabled

[play]
let library = |name| by_role(Role::Option).named(name);
canvas.expect_disabled(library("Team library"), true)?;
canvas.expect_disabled(library("Archived library"), true)?;
canvas.click(library("Local components"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(library("Brand kit"))?;
canvas.expect_toggled(library("Team library"), false)?;
canvas.expect_toggled(library("Local components"), true)?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_cursor(library("Icon set"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(library("Local components"))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(library("Icon set"), true)?;
canvas.expect_accessible()?;

[preview "With details" matrix:themes]
list label:"Assets" width:260 height:200
    item key:"colors" label:"Colors" detail:"12"
        icon_content slot:"leading" icon:"lucide:star"
    item key:"text-styles" label:"Text styles" detail:"6"
        icon_content slot:"leading" icon:"lucide:file-text"
    item key:"components" label:"Components" detail:"18"
        icon_content slot:"leading" icon:"lucide:layout-grid"
    item key:"icons" label:"Icons" detail:"48"
        icon_content slot:"leading" icon:"lucide:folder"

[play]
let asset = |name| by_role(Role::Option).named(name);
canvas.expect_described(asset("Colors"), "12")?;
canvas.expect_described(asset("Icons"), "48")?;
canvas.click(asset("Components"))?;
canvas.expect_toggled(asset("Components"), true)?;
canvas.expect_described(asset("Components"), "18")?;
canvas.expect_accessible()?;

[preview "Wrapped rows" tags:[stateful] matrix:themes props:(ListProps<u32>)]
list selection:(signal(Some(39))) label:"Version notes" wrap:true on_activate:(|_| {}) width:280 height:320
    for note in notes() key note.number
        item label:($note.title.clone()) detail:($note.saved.clone())

[play]
let note = |name| by_role(Role::Option).named(name);
let moved = "40. Moved the logo into the header and nudged it to line up with the title";
canvas.click(note(moved))?;
canvas.expect_toggled(note(moved), true)?;
canvas.expect_described(note(moved), "15:40")?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(note(
    "37. Swapped the hero image for the cropped one, masked by a rounded rectangle",
))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_toggled(
    note("37. Swapped the hero image for the cropped one, masked by a rounded rectangle"),
    true,
)?;
canvas.expect_accessible()?;

[preview "Empty" matrix:themes]
list selection:(signal(None::<&'static str>)) label:"Comments" width:260 height:200
    empty_state slot:"empty" title:"No comments on this frame yet"

[play]
canvas.expect(by_role(Role::ListBox).named("Comments"))?;
canvas.expect_text("No comments on this frame yet")?;
canvas.expect_absent(by_role(Role::Option))?;
canvas.expect_accessible()?;

[preview "Links" matrix:themes]
list selection:(signal(Some("design"))) label:"Editor" width:260 height:200
    item key:"design" label:"Design" to:(Location::root().segment("design"))
    item key:"prototype" label:"Prototype" to:(Location::root().segment("prototype"))
    item key:"assets" label:"Assets" detail:"12" to:(Location::root().segment("assets"))
    separator
    item key:"help" label:"Help center" to:(external("https://example.com/help"))

[play]
let page = |name| by_role(Role::Link(Link::default())).named(name);
canvas.expect(by_role(Role::Grid).named("Editor"))?;
canvas.click(page("Prototype"))?;
canvas.expect_followed(Location::root().segment("prototype"))?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect(page("Help center (external link)"))?;
canvas.expect_cursor(by_role(Role::GridCell).named("Help center"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_followed(external("https://example.com/help"))?;
canvas.expect_accessible()?;

[preview "With an action" args(libraries:signal(vec!["Brand kit", "Icon set", "Team library"]), synced:signal(Vec::<&str>::new())) tags:[stateful] matrix:themes]
list label:"Libraries" on_change:(|_| {}) width:280 height:200
    for library in libraries.get() key *library
        item label:$library disabled:($library == "Icon set")
            switch slot:"action" label:(format!("Sync {}", $library)) label_hidden size:small selected:(synced.holds(library.peek()))
            button slot:"action" label:(format!("Remove {}", $library)) icon:Mark::Close variant:ghost tone:ink size:small on_press:(move |_| libraries.update(|all| all.retain(|kept| *kept != $library)))

[play]
let (onward, _) = canvas.line_arrows();
let library = |name| by_role(Role::Row).named(name);
let content = |name| by_role(Role::GridCell).named(name);
let sync = |name| by_role(Role::Switch).named(name);
let remove = |name| by_role(Role::Button).named(name);
let libraries = by_role(Role::Grid).named("Libraries");
canvas.tab()?;
canvas.expect_focused(libraries.clone())?;
canvas.expect_cursor(content("Brand kit"))?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_cursor(sync("Sync Brand kit"))?;
canvas.expect_inside(sync("Sync Brand kit"), content("Sync Brand kit"))?;
canvas.expect_inside(content("Sync Brand kit"), library("Brand kit"))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(sync("Sync Brand kit"), true)?;
canvas.expect_toggled(library("Brand kit"), false)?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_cursor(remove("Remove Brand kit"))?;
canvas.expect_text("Remove Brand kit")?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_disabled(content("Icon set"), true)?;
canvas.expect_cursor(remove("Remove Icon set"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(library("Icon set"))?;
canvas.expect_focused(libraries.clone())?;
canvas.expect_toggled(library("Team library"), false)?;
canvas.click(remove("Remove Team library"))?;
canvas.expect_absent(library("Team library"))?;
canvas.expect_action("on_change", 0)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_cursor(content("Brand kit"))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(library("Brand kit"), true)?;
canvas.expect_action("on_change", 1)?;
canvas.expect_accessible()?;

[preview "With a field in an action" args(layers:signal(vec!["Background", "Shapes", "Title"])) matrix:themes]
list label:"Layers" width:320 height:content
    for layer in layers.get() key *layer
        item label:$layer
            text_input slot:"action" label:(format!("Rename {}", $layer)) label_hidden placeholder:"New name" size:small width:140

[play]
let (onward, _) = canvas.line_arrows();
let layers = by_role(Role::Grid).named("Layers");
let rename = |name| by_role(Role::TextInput).named(name);
canvas.tab()?;
canvas.expect_focused(layers.clone())?;
canvas.press(Key::Named(onward))?;
canvas.expect_cursor(rename("Rename Background"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_focused(rename("Rename Background"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(layers.clone())?;
canvas.expect_cursor(rename("Rename Background"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::F2))?;
canvas.expect_focused(rename("Rename Shapes"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.click(rename("Rename Title"))?;
canvas.expect_focused(rename("Rename Title"))?;
for typed in "Logo".chars() {
    canvas.press(Key::Char(typed))?;
}
canvas.expect_value(rename("Rename Title"), "Logo")?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(layers)?;
canvas.expect_cursor(rename("Rename Title"))?;
canvas.expect_accessible()?;

[preview "Opening a menu" matrix:themes]
menu
    list slot:"trigger" label:"Project" width:240 height:content
        item key:"brand" label:"Brand refresh" detail:"Draft"
            icon_content slot:"leading" icon:"lucide:folder"
    item label:"Onboarding"
    item label:"Pricing page"

[play]
let project = by_role(Role::Button).named("Brand refresh");
let switcher = by_role(Role::Group).named("Project");
canvas.expect_inside(project.clone(), switcher.clone())?;
canvas.expect_expanded(project.clone(), false)?;
canvas.expect_current(project.clone(), false)?;
canvas.click(project.clone())?;
canvas.expect_expanded(project.clone(), true)?;
canvas.expect_current(project.clone(), true)?;
canvas.click(by_role(Role::MenuItem).named("Onboarding"))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_expanded(project.clone(), false)?;
canvas.expect_focused(switcher.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect(by_role(Role::MenuItem).named("Pricing page"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_focused(switcher)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(project, true)?;
canvas.expect_accessible()?;
