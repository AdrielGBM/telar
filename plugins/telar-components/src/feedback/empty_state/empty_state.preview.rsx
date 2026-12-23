[logic]
use crate::metrics;
use crate::previews::sample::portrait;
use crate::{CellAlign, TreeNode};
use telar::preview::{by_role, by_text};
use telar::{ControlSize, HeadingLevel, Key, NamedKey, Role};

/// The assets a search for “logo” finds: none.
fn no_assets() -> Vec<&'static str> {
    Vec::new()
}

[style]
@welcome
    fill: linear($theme.primary.with_alpha(0.16), $theme.surface)
    radius: $theme.radius_surface

[previews "Feedback/Empty state" layout:centered]
What stands where there is nothing yet: an icon on a tile or a picture, a title saying what is missing, a quiet description held to a readable width, and the actions that fill the place, centered and in the reading direction. Unframed by default; `outline`, `soft` and `solid` set it apart, `style` amends its corners, frame and fill, and a box round it paints anything more, a gradient, behind it. A list, a table, a tree and a searched list draw one while they have nothing to show, and a reader hears its title there as a status as it appears; elsewhere it is read in place, its title a heading where it is the whole page.

[preview "Default" values(size:ControlSize::Regular) matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
empty_state title:"Empty state" description:"Layers you draw on the canvas show up here." icon:"lucide:layers" size:size width:360
    button label:"Draw a frame" size:size
    button label:"Import" variant:outline size:size

[play]
canvas.expect(by_role(Role::Label).named("Empty state"))?;
canvas.expect_text("Layers you draw on the canvas show up here.")?;
canvas.expect_absent(by_role(Role::Status))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Draw a frame"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Import"))?;
canvas.expect_accessible()?;

[preview "An icon" matrix:themes]
row gap:(metrics::gap_lg(ControlSize::Regular))
    empty_state title:"No files yet" description:"Files you create or import land here." icon:"lucide:folder" width:260
    empty_state title:"Nothing to export" description:"Select a frame to export it." icon:"lucide:download" tone:accent width:260

[play]
canvas.expect(by_role(Role::Label).named("No files yet"))?;
canvas.expect(by_role(Role::Label).named("Nothing to export"))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "An avatar" matrix:themes]
empty_state title:"Mira has not shared anything yet" description:"Files she shares with you show up here." width:320
    avatar slot:"media" label:"Mira Okafor" src:(portrait(1)) size:large
    button label:"Ask Mira to share" variant:outline

[play]
canvas.expect(by_role(Role::Drawing).named("Mira Okafor"))?;
canvas.expect(by_role(Role::Label).named("Mira has not shared anything yet"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Ask Mira to share"))?;
canvas.expect_accessible()?;

[preview "An avatar group" matrix:themes]
empty_state title:"No comments on this frame" description:"Your team sees what you write here." width:320
    avatar_group slot:"media" label:"People in this file" more:2
        avatar label:"Mira Okafor" src:(portrait(0))
        avatar label:"Tomás Rivera"
        avatar label:"Leila Haddad" src:(portrait(2))
    button label:"Write a comment"

[play]
canvas.expect(by_role(Role::Label).named("People in this file"))?;
canvas.expect(by_role(Role::Label).named("2 more"))?;
canvas.expect(by_role(Role::Label).named("No comments on this frame"))?;
canvas.expect_accessible()?;

[preview "Framed" matrix:themes]
row gap:(metrics::gap_lg(ControlSize::Regular))
    empty_state title:"No styles" description:"Save a fill as a style to reuse it." variant:outline width:220
    empty_state title:"No styles" description:"Save a fill as a style to reuse it." variant:soft width:220
    empty_state title:"No styles" description:"Save a fill as a style to reuse it." variant:solid width:220

[play]
canvas.expect_text("Save a fill as a style to reuse it.")?;
canvas.expect_accessible()?;

[preview "A gradient background" matrix:themes]
col @welcome width:360
    empty_state title:"Start your first design" description:"Pick a frame size, or start from a template." icon:"lucide:layout-grid" tone:accent
        button label:"New frame"
        button label:"Browse templates" variant:outline

[play]
canvas.expect(by_role(Role::Label).named("Start your first design"))?;
canvas.expect_accessible()?;

[preview "With an input" args(email:String::new()) matrix:themes]
empty_state title:"No one else is in this file" description:"Invite people by email to edit it with you." width:360
    row gap:(metrics::gap_sm(ControlSize::Regular)) width:100%
        text_input label:"Email" label_hidden placeholder:"name@example.com" value:email grow:1
        button label:"Invite" on_press:(move || actions.log("invite", Vec::new()))

[play]
let email = by_role(Role::TextInput).named("Email");
canvas.tab()?;
canvas.expect_focused(email.clone())?;
canvas.type_text(email, "ada@example.com")?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Invite"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("invite", 1)?;
canvas.expect_accessible()?;

[preview "Inside a list" matrix:themes]
list selection:(signal(None::<&'static str>)) label:"Comments" width:280 height:260
    empty_state slot:"empty" title:"No comments yet" description:"Comments on this frame show up here." icon:"lucide:file-text" size:small
        button label:"Add a comment" size:small on_press:(move || actions.log("add", Vec::new()))

[play]
canvas.expect(by_role(Role::ListBox).named("Comments"))?;
canvas.expect(by_role(Role::Status).named("No comments yet"))?;
canvas.expect_text("Comments on this frame show up here.")?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Add a comment"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("add", 1)?;
canvas.expect_accessible()?;

[preview "Inside a table" matrix:themes]
table label:"Assets" width:440 height:280
    table_column id:"name" label:"Name"
    table_column id:"kind" label:"Kind"
    table_column id:"size" label:"Size" fixed:88.0 align:(CellAlign::End)
    for asset in no_assets() key *asset
        table_row
            cell text:asset
            cell text:"Component"
            cell text:"4 KB"
    empty_state slot:"empty" title:"No assets match “logo”" description:"Try another name, or clear the search." size:small
        button label:"Clear search" variant:outline size:small

[play]
canvas.expect(by_role(Role::ColumnHeader).named("Name"))?;
canvas.expect(by_role(Role::Status).named("No assets match “logo”"))?;
canvas.expect_text("Try another name, or clear the search.")?;
canvas.expect_accessible()?;

[preview "Inside a tree view" matrix:themes]
tree_view items:(Vec::<TreeNode<&'static str>>::new()) label:"Layers" width:260 height:280
    empty_state slot:"empty" title:"No layers yet" description:"Draw a shape to add one." icon:"lucide:layers" size:small

[play]
canvas.expect(by_role(Role::Tree).named("Layers"))?;
canvas.expect(by_role(Role::Status).named("No layers yet"))?;
canvas.expect_absent(by_role(Role::TreeItem))?;
canvas.expect_accessible()?;

[preview "Inside a searched select" values(font:signal(Some("atlas"))) tags:[stateful] matrix:themes]
select label:"Font" value:font search on_change:(|_| {})
    option value:"atlas" label:"Atlas Sans"
    option value:"marlow" label:"Marlow"
    option value:"ledger" label:"Ledger Mono"
    empty_state slot:"empty" title:"No fonts by that name"

[play]
let font = by_role(Role::ComboBox).named("Font");
let field = by_role(Role::TextInput);
canvas.click(font.clone())?;
canvas.type_text(field.clone(), "zzz")?;
canvas.expect(by_role(Role::Status).named("No fonts by that name"))?;
canvas.expect_absent(by_role(Role::Option))?;
canvas.expect_accessible()?;
for _ in 0..3 {
    canvas.press(Key::Named(NamedKey::Backspace))?;
}
canvas.expect(by_role(Role::Option).named("Marlow"))?;
canvas.expect_absent(by_role(Role::Status).named("No fonts by that name"))?;
canvas.type_text(field, "zzz")?;
canvas.expect(by_role(Role::Status).named("No fonts by that name"))?;

[preview "A whole page" matrix:themes]
col width:640 height:420 align:center justify:center
    empty_state title:"Welcome to your workspace" heading_level:HeadingLevel::One description:"Designs you create, and files your team shares with you, are kept here." icon:"lucide:folder" size:large
        button label:"New design" size:large
        button label:"Import a file" variant:outline size:large

[play]
canvas.expect(by_role(Role::Heading(HeadingLevel::One)).named("Welcome to your workspace"))?;
canvas.expect_absent(by_role(Role::Status))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("New design"))?;
canvas.expect_accessible()?;

[preview "Appearing in answer to a filter" args(filtered:false) matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:360 align:center
    button label:"Show only locked layers" variant:outline on_press:(move || filtered.set(true))
    if $filtered
        empty_state announced title:"No locked layers" description:"Lock a layer to keep it from moving." variant:soft size:small

[play]
canvas.expect_absent(by_role(Role::Status))?;
canvas.click(by_role(Role::Button).named("Show only locked layers"))?;
canvas.expect(by_role(Role::Status).named("No locked layers"))?;
canvas.expect_text("Lock a layer to keep it from moving.")?;
canvas.expect_accessible()?;
