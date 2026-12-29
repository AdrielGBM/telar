[logic]
use crate::HoverTokens;
use crate::previews::sample::{Sample, sample_commands};
use crate::shared::{IconContentProps, icon_content};
use telar::preview::by_role;
use telar::{Align, Key, NamedKey, Role, Side};

const THEMES: [&str; 3] = ["System", "Light", "Dark"];

/// What the File menus' rows run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FileCommand {
    New,
    Open,
    Share,
    Mail,
    CopyLink,
    Close,
}

/// The layers the searched menu moves a selection to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Layer {
    Header,
    Hero,
    Features,
    Pricing,
    Footer,
    SignIn,
    Reset,
    Onboarding,
    Button,
    Card,
    Avatar,
    Locked,
    DraftLanding,
    DraftPricing,
}

[style]
@sunken
    fill: $theme.surface_alt

[previews "Overlays/Menu" layout:centered]
A menu of rows dropped under the control in its `trigger` slot, a button, a tag or the rows of a list: a press, Enter, Space or the downward arrow opens it, committing a row runs it, tells `on_activate` its key and closes the menu, and the keyboard goes back to the control. Its rows are `item`s, `separator`s, `group`s and `submenu`s, declared rather than built: a row needs no key except under an `if` or a `match`, where its place can change and its `key:` names it, and a loop over any value can take a `key` naming the rows it writes. A key is what `on_activate` is told, a value of the type its closure takes, such as an enum of the menu's commands, so a misspelled command does not compile, and a menu without one keys no row. A row is left out by an `if` around it rather than hidden with `shown:`, and the menu builds only the rows it shows, so a loop in it is never `virtual`.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row commands:(sample_commands())
    menu on_activate:(|_| {}) size:regular
        button slot:"trigger" label:"Menu" variant:ghost
        item key:FileCommand::New command:Sample::NewFile
        item key:FileCommand::Open command:Sample::Open
        separator
        item key:FileCommand::Close label:"Close" disabled

[play]
let menu = by_role(Role::Button).named("Menu");
canvas.expect_expanded(menu.clone(), false)?;
canvas.click(menu.clone())?;
canvas.expect_expanded(menu.clone(), true)?;
canvas.expect(by_role(Role::MenuItem).containing("New file"))?;
canvas.click(by_role(Role::MenuItem).containing("Open"))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_expanded(menu.clone(), false)?;
canvas.expect_action("on_activate", 1)?;
canvas.click(menu)?;
canvas.expect(by_role(Role::MenuItem).containing("New file"))?;

[preview "Drawn as an icon" matrix:themes]
row commands:(sample_commands())
    menu
        button slot:"trigger" label:"More actions" icon:"lucide:menu" variant:ghost
        item command:Sample::Duplicate
        item command:Sample::Group

[play]
let more = by_role(Role::Button).named("More actions");
canvas.click(more.clone())?;
canvas.expect(by_role(Role::MenuItem).containing("Duplicate"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_focused(more)?;
canvas.expect_accessible()?;

[preview "Submenus" signals(chosen:0usize rulers:true) layout:padded tags:[stateful] matrix:themes]
row commands:(sample_commands())
    menu
        button slot:"trigger" label:"View" variant:outline
        submenu label:"Theme" detail:(THEMES[$chosen].to_string())
            for at in 0..THEMES.len()
                item label:(THEMES[at]) selected:(chosen.is(at)) toggle:ItemToggle::Radio
        submenu label:"Zoom"
            item command:Sample::ZoomIn
            item command:Sample::ZoomOut
        separator
        item label:"Rulers" selected:rulers

[play]
let (onward, _) = canvas.line_arrows();
let view = by_role(Role::Button).named("View");
let theme = by_role(Role::MenuItem).containing("Theme");
let zoom = by_role(Role::MenuItem).named("Zoom");
let dark = by_role(Role::MenuItemRadio).containing("Dark");
let hover = canvas.within(HoverTokens::current);
canvas.tab()?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(theme.clone(), false)?;
canvas.press(Key::Named(onward))?;
canvas.expect_expanded(theme.clone(), true)?;
canvas.expect_toggled(by_role(Role::MenuItemRadio).containing("System"), true)?;
canvas.expect_accessible()?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(by_role(Role::MenuItemRadio))?;
canvas.expect_focused(view.clone())?;
canvas.click(view.clone())?;
canvas.hover(theme.clone())?;
canvas.expect_expanded(theme.clone(), false)?;
canvas.advance(hover.submenu_delay())?;
canvas.expect_expanded(theme.clone(), true)?;
canvas.expect_toggled(dark.clone(), true)?;
canvas.click(by_role(Role::MenuItemRadio).containing("Light"))?;
canvas.expect_absent(by_role(Role::MenuItemRadio))?;
canvas.click(view)?;
canvas.hover(theme.clone())?;
canvas.advance(hover.submenu_delay())?;
canvas.expect_toggled(by_role(Role::MenuItemRadio).containing("Light"), true)?;
canvas.hover_toward(theme.clone(), dark.clone(), zoom.clone())?;
canvas.expect_expanded(theme.clone(), true)?;
canvas.hover_toward(theme.clone(), dark.clone(), dark.clone())?;
canvas.advance(hover.close_delay())?;
canvas.expect_expanded(theme.clone(), true)?;
canvas.hover_toward(theme.clone(), dark, zoom.clone())?;
canvas.advance(hover.close_delay())?;
canvas.expect_expanded(theme.clone(), true)?;
canvas.advance(hover.close_delay())?;
canvas.expect_expanded(theme.clone(), false)?;
canvas.advance(hover.submenu_delay())?;
canvas.expect_expanded(zoom.clone(), true)?;
canvas.hover(theme.clone())?;
canvas.expect_expanded(zoom, false)?;
canvas.advance(hover.submenu_delay())?;
canvas.expect_expanded(theme, true)?;

[preview "A submenu under an if" signals(sharing:false) layout:padded tags:[stateful]]
col gap:12 align:start
    switch selected:sharing label:"Sharing"
    menu on_activate:(|_| {})
        button slot:"trigger" label:"File" variant:outline
        item key:FileCommand::Open label:"Open…"
        if $sharing
            submenu key:FileCommand::Share label:"Share"
                item key:FileCommand::Mail label:"Mail"
                item key:FileCommand::CopyLink label:"Copy link"
        item key:FileCommand::Close label:"Close"

[play]
let (onward, back) = canvas.line_arrows();
let file = by_role(Role::Button).named("File");
let open = by_role(Role::MenuItem).named("Open…");
let share = by_role(Role::MenuItem).named("Share");
let close = by_role(Role::MenuItem).named("Close");
canvas.click(file.clone())?;
canvas.expect_absent(share.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(open.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(close.clone())?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.click(by_role(Role::Switch).named("Sharing"))?;
canvas.click(file.clone())?;
canvas.expect(share.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(open.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(share.clone())?;
canvas.press(Key::Named(onward))?;
canvas.expect_expanded(share.clone(), true)?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Mail"))?;
canvas.press(Key::Named(back))?;
canvas.expect_expanded(share.clone(), false)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(close)?;
canvas.expect_accessible()?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.click(by_role(Role::Switch).named("Sharing"))?;
canvas.click(file)?;
canvas.expect_absent(share)?;
canvas.expect(open)?;

[preview "Switches" signals(chosen:0usize motion:false contrast:true) layout:padded tags:[stateful] matrix:themes]
menu
    button slot:"trigger" label:"Settings"
    submenu label:"Theme" detail:(THEMES[$chosen].to_string())
        for at in 0..THEMES.len()
            item label:(THEMES[at]) selected:(chosen.is(at)) toggle:ItemToggle::Radio
    separator
    item label:"Reduce motion" selected:motion toggle:ItemToggle::Switch
    item label:"High contrast" selected:contrast toggle:ItemToggle::Switch

[play]
let settings = by_role(Role::Button).named("Settings");
let motion = by_role(Role::MenuItemCheckBox).containing("Reduce motion");
canvas.click(settings)?;
canvas.expect_toggled(motion.clone(), false)?;
canvas.click(motion.clone())?;
canvas.expect_toggled(motion.clone(), true)?;
canvas.expect(by_role(Role::MenuItemCheckBox).containing("High contrast"))?;
canvas.hover(motion.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(motion, false)?;

[preview "Icons, groups and a destructive row" layout:padded matrix:themes]
row commands:(sample_commands())
    menu
        button slot:"trigger" label:"Layer" variant:outline
        group label:"Layer"
            item command:Sample::Duplicate
                icon_content slot:"leading" icon:"lucide:copy"
            item label:"Add to favorites"
                icon_content slot:"leading" icon:"lucide:star"
            item label:"Rename"
        separator
        group label:"Arrange"
            item label:"Move to folder…"
                icon_content slot:"leading" icon:"lucide:folder"
            submenu label:"Align"
                icon_content slot:"leading" icon:"lucide:layout-grid"
                item label:"Left"
                item label:"Center"
        separator
        item command:Sample::Delete tone:danger
            icon_content slot:"leading" icon:"lucide:x"

[play]
let layer = by_role(Role::Button).named("Layer");
canvas.click(layer)?;
canvas.expect_inside(
    by_role(Role::MenuItem).named("Move to folder…"),
    by_role(Role::NamedGroup).named("Arrange"),
)?;
canvas.expect_described(by_role(Role::MenuItem).containing("Delete"), None)?;
canvas.expect_accessible()?;

[preview "Lined up with the end of its button" layout:padded]
row commands:(sample_commands()) justify:end width:480
    menu align:Align::End
        button slot:"trigger" label:"More actions" icon:"lucide:menu" variant:ghost
        item command:Sample::Duplicate
        item command:Sample::Group

[play]
canvas.click(by_role(Role::Button).named("More actions"))?;
canvas.expect(by_role(Role::MenuItem).containing("Duplicate"))?;

[preview "Opened by its control" args(open:signal(false)) layout:padded tags:[stateful]]
row commands:(sample_commands()) gap:12 align:center
    menu open:open on_open:(|| {}) on_close:(|| {})
        button slot:"trigger" label:"File" variant:outline
        item command:Sample::NewFile
        item command:Sample::Open
    button label:"Show the File menu" variant:ghost on_press:(move |_| open.set(true))

[play]
let file = by_role(Role::Button).named("File");
canvas.click(by_role(Role::Button).named("Show the File menu"))?;
canvas.expect_expanded(file.clone(), true)?;
canvas.expect(by_role(Role::MenuItem).containing("New file"))?;
canvas.expect_action("on_open", 1)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_expanded(file.clone(), false)?;
canvas.expect_action("on_close", 1)?;
canvas.click(file.clone())?;
canvas.expect_action("on_open", 2)?;
canvas.click(by_role(Role::MenuItem).containing("Open"))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.expect_action("on_close", 2)?;
canvas.click(file)?;
canvas.expect_accessible()?;

[preview "Its panel restyled" layout:padded matrix:themes]
row commands:(sample_commands())
    menu @sunken
        button slot:"trigger" label:"Layer" variant:outline
        item command:Sample::Duplicate
        item command:Sample::Group

[play]
canvas.click(by_role(Role::Button).named("Layer"))?;
canvas.expect(by_role(Role::MenuItem).containing("Duplicate"))?;
canvas.expect_accessible()?;

[preview "With search" layout:padded tags:[stateful] matrix:themes]
menu search on_activate:(|_| {})
    button slot:"trigger" label:"Move to layer…" variant:outline
    group label:"Home page"
        item key:Layer::Header label:"Header" keywords:(["top", "navigation"])
        item key:Layer::Hero label:"Hero image"
        item key:Layer::Features label:"Feature grid"
        item key:Layer::Pricing label:"Pricing table"
        item key:Layer::Footer label:"Footer" keywords:(["bottom"])
    separator
    group label:"Sign-in page"
        item key:Layer::SignIn label:"Sign-in form" keywords:(["login"])
        item key:Layer::Reset label:"Password reset"
        item key:Layer::Onboarding label:"Onboarding steps"
    separator
    group label:"Components"
        item key:Layer::Button label:"Button"
        item key:Layer::Card label:"Card"
        item key:Layer::Avatar label:"Avatar" keywords:(["profile", "picture"])
        item key:Layer::Locked label:"Locked layer" disabled
    separator
    submenu label:"Drafts"
        item key:Layer::DraftLanding label:"Draft landing page"
        item key:Layer::DraftPricing label:"Draft pricing table"

[play]
let trigger = by_role(Role::Button).named("Move to layer…");
let field = by_role(Role::TextInput);
canvas.click(trigger.clone())?;
canvas.expect_focused(field.clone())?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Header"))?;
canvas.expect_accessible()?;
canvas.type_text(field.clone(), "zzz")?;
canvas.expect_text("No results")?;
canvas.expect(by_role(Role::Status))?;
canvas.expect_absent(by_role(Role::Menu))?;
canvas.expect_absent(by_role(Role::MenuItem))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(field.clone())?;
canvas.expect_focused(trigger.clone())?;
canvas.click(trigger.clone())?;
canvas.expect_value(field.clone(), "")?;
canvas.type_text(field.clone(), "login")?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Sign-in form"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.click(trigger.clone())?;
canvas.type_text(field.clone(), "sign-in page")?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Sign-in form"))?;
canvas.expect_inside(
    by_role(Role::MenuItem).named("Sign-in form"),
    by_role(Role::NamedGroup).named("Sign-in page"),
)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Password reset"))?;
canvas.expect_absent(by_role(Role::MenuItem).named("Header"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.click(trigger.clone())?;
canvas.type_text(field.clone(), "ca")?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Pricing table"))?;
canvas.expect_absent(by_role(Role::MenuItem).named("Sign-in form"))?;
canvas.expect_absent(by_role(Role::MenuItem).named("Header"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Card"))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Pricing table"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Card"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(field.clone())?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_focused(trigger.clone())?;
canvas.click(trigger)?;
canvas.expect_value(field.clone(), "")?;
canvas.expect(by_role(Role::MenuItem).named("Header"))?;
canvas.type_text(field, "draft")?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Drafts"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::MenuItem).containing("Draft landing page"))?;
canvas.expect_text("Drafts ›")?;
canvas.expect_accessible()?;

[preview "Near the top, clear of the system's bar" viewport:640x400 safe_area:40,0,0,0 layout:padded]
col commands:(sample_commands()) pad_top:134
    menu side:Side::Above
        button slot:"trigger" label:"File" variant:outline
        item command:Sample::NewFile
        item command:Sample::Open
        separator
        item label:"Close"

[play]
canvas.click(by_role(Role::Button).named("File"))?;
canvas.expect(by_role(Role::MenuItem).containing("New file"))?;
canvas.expect_accessible()?;

[preview "On a narrow window" viewport:240x320 tags:[stateful]]
row commands:(sample_commands())
    menu
        button slot:"trigger" label:"View" variant:outline
        submenu label:"Size"
            item label:"Larger" command:Sample::ZoomIn
            item label:"Smaller" command:Sample::ZoomOut
        separator
        item label:"Rulers"

[play]
let view = by_role(Role::Button).named("View");
let size = by_role(Role::MenuItem).containing("Size");
canvas.click(view)?;
canvas.click(size.clone())?;
canvas.expect_expanded(size.clone(), true)?;
canvas.expect(by_role(Role::MenuItem).containing("Larger"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(size.clone(), false)?;
canvas.expect(by_role(Role::MenuItem).containing("Rulers"))?;
canvas.click(size)?;
canvas.expect(by_role(Role::MenuItem).containing("Larger"))?;
canvas.expect_accessible()?;
