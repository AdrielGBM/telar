[logic]
use crate::{HoverTokens, Mark, WorkStatus};
use telar::preview::{by_role, by_text};
use telar::{Key, Link, NamedKey, Role, external};

const OUTPUT: &str = "Exported 3 frames to “Exports”: Poster.png, Logo.png and Cover.png.";

[previews "Display/Activity item" layout:centered]
One thing that happened, is happening or will, on a line, shaped as a list's row: what sits before its label, the label on one line ending in an ellipsis where it has no room, a quiet detail after it that is never cut, and what sits after them. A reader hears its label, described by its detail. Its status says how the work stands, in looks its words say too: a running label shimmers, held still where motion is reduced, and is heard as a status as it appears and as it changes; a failed one is in the error color and a pending one muted. On its own it is words; with `to` it is a link, with `on_press` a button, either one `disabled` while unavailable, and set in the trigger of a collapsible, a dialog, a drawer, a popover or a menu it is the button that opens it, under a collapsible drawing the shared chevron after itself and muted.

[preview "Default" matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
activity_item label:"Activity item" detail:"2 s" size:regular width:280

[play]
canvas.expect(by_text("Activity item"))?;
canvas.expect_described(by_text("Activity item"), "2 s")?;
canvas.expect_absent(by_role(Role::Status))?;
canvas.expect_accessible()?;

[preview "Statuses" matrix:themes]
col width:300
    activity_item label:"Exported “Poster”" detail:"1.2 s"
        glyph slot:"leading" shape:Mark::Check
    activity_item label:"Exporting “Logo”…" status:WorkStatus::Running
        spinner slot:"leading" label:"Exporting" label_hidden
    activity_item label:"Upload to “Brand”" status:WorkStatus::Pending
        glyph slot:"leading" shape:Mark::Ring
    activity_item label:"Failed to export “Cover”" detail:"no fonts" status:WorkStatus::Error
        glyph slot:"leading" shape:Mark::Error

[play]
canvas.expect(by_role(Role::Status).named("Exporting “Logo”…"))?;
canvas.expect(by_text("Exported “Poster”"))?;
canvas.expect(by_text("Upload to “Brand”"))?;
canvas.expect_described(by_text("Failed to export “Cover”"), "no fonts")?;
canvas.expect_absent(by_role(Role::Status).named("Exported “Poster”"))?;
canvas.expect_absent(by_role(Role::Status).named("Upload to “Brand”"))?;
canvas.expect_absent(by_role(Role::Status).named("Failed to export “Cover”"))?;
canvas.expect_accessible()?;

[preview "A detail" matrix:themes]
col width:240
    activity_item label:"Searched the web" detail:"8 results"
    activity_item label:"Thought" detail:"12 s"
    activity_item label:"Edited “components/poster/layout.tsx”" detail:"+12 −3"

[play]
canvas.expect_described(by_text("Searched the web"), "8 results")?;
canvas.expect_described(by_text("Thought"), "12 s")?;
canvas.expect_described(by_text("Edited “components/poster/layout.tsx”"), "+12 −3")?;
canvas.expect_text("+12 −3")?;
canvas.expect_accessible()?;

[preview "An icon alone" matrix:themes]
row gap:8 align:center
    text "“Poster” is saved"
    activity_item label:"Synced" icon:Mark::Check

[play]
let synced = by_role(Role::Drawing).named("Synced");
canvas.expect(synced.clone())?;
canvas.expect_no_text("Synced")?;
let open_delay = canvas
    .canvas()
    .with_entered(HoverTokens::current)
    .open_delay();
canvas.hover(synced)?;
canvas.advance(open_delay)?;
canvas.expect_text("Synced")?;
canvas.expect_accessible()?;

[preview "A collapsible item" signals(open:false) tags:[stateful] matrix:themes]
activity width:300
    collapsible open:open
        activity_item slot:"trigger" label:"Explored 3 files" detail:"4 s"
        activity
            activity_item label:"Read “Poster.fig”"
            activity_item label:"Read “Logo.svg”"
            activity_item label:"Read “Brand colors.json”"

[play]
let explored = by_role(Role::Button).named("Explored 3 files");
canvas.expect_expanded(explored.clone(), false)?;
canvas.expect_described(explored.clone(), "4 s")?;
canvas.expect_no_text("Read “Poster.fig”")?;
canvas.click(explored.clone())?;
canvas.expect_expanded(explored.clone(), true)?;
canvas.expect_text("Read “Poster.fig”")?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(explored.clone(), false)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_expanded(explored, true)?;
canvas.expect_text("Read “Brand colors.json”")?;
canvas.expect_accessible()?;

[preview "Held open from outside" signals(running:true, moved:false, open:true) tags:[stateful] matrix:themes]
col gap:12 width:300
    activity
        collapsible open:open on_change:(move |_| moved.set(true))
            activity_item slot:"trigger" label:(if $running { "Thinking…" } else { "Thought for 12 s" })
                    status:(if $running { WorkStatus::Running } else { WorkStatus::Done })
            activity
                activity_item label:"The logo reads small at 16 px."
                activity_item label:"A heavier weight would hold up."
    button label:(if $running { "Finish thinking" } else { "Think again" }) variant:outline align_self:start
            on_press:(move |_| if running.get() { running.set(false); if !moved.get() { open.set(false); } } else { running.set(true); moved.set(false); open.set(true); })

[play]
let thinking = by_role(Role::Button).named("Thinking…");
let thought = by_role(Role::Button).named("Thought for 12 s");
canvas.expect_expanded(thinking.clone(), true)?;
canvas.expect_inside(thinking.clone(), by_role(Role::Status))?;
canvas.click(by_role(Role::Button).named("Finish thinking"))?;
canvas.expect_expanded(thought.clone(), false)?;
canvas.expect_inside(thought.clone(), by_role(Role::Status))?;
canvas.click(by_role(Role::Button).named("Think again"))?;
canvas.expect_expanded(thinking.clone(), true)?;
canvas.click(thinking.clone())?;
canvas.expect_expanded(thinking.clone(), false)?;
canvas.click(thinking.clone())?;
canvas.expect_expanded(thinking, true)?;
canvas.click(by_role(Role::Button).named("Finish thinking"))?;
canvas.expect_expanded(thought, true)?;
canvas.expect_text("A heavier weight would hold up.")?;
canvas.expect_accessible()?;

[preview "A link outside" matrix:themes]
activity_item label:"Read the brand guidelines" detail:"example.com" to:(external("https://example.com/brand")) width:300

[play]
let guidelines =
    by_role(Role::Link(Link::default())).named("Read the brand guidelines (external link)");
canvas.tab()?;
canvas.expect_focused(guidelines.clone())?;
canvas.expect_described(guidelines, "example.com")?;
canvas.expect_accessible()?;

[preview "A button" matrix:themes]
activity_item label:"Restore to here" detail:"3 min ago" on_press:(move |_| actions.log("restore", Vec::new())) width:300
    glyph slot:"leading" shape:Mark::Clock

[play]
let restore = by_role(Role::Button).named("Restore to here");
canvas.tab()?;
canvas.expect_focused(restore.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("restore", 1)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_action("restore", 2)?;
canvas.click(restore)?;
canvas.expect_action("restore", 3)?;
canvas.expect_accessible()?;

[preview "Disabled" matrix:themes]
col gap:4 width:300
    activity_item label:"Restore to here" detail:"3 min ago" disabled on_press:(move |_| actions.log("restore", Vec::new()))
        glyph slot:"leading" shape:Mark::Clock
    activity_item label:"Open the diff" detail:"+12 −3" on_press:(move |_| actions.log("diff", Vec::new()))

[play]
let restore = by_role(Role::Button).named("Restore to here");
canvas.expect_disabled(restore, true)?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Open the diff"))?;
canvas.expect_action("restore", 0)?;
canvas.expect_accessible()?;

[preview "Opening a dialog" args(open:signal(false)) tags:[stateful] matrix:themes]
dialog control:open title:"rm -rf dist" description:"Ran in “poster-site”, exited with code 0."
    activity_item slot:"trigger" label:"Ran rm -rf dist" detail:"0.4 s" width:300
    text "Removed 24 files from “dist”."
    button slot:"footer" label:"Done" on_press:(move |_| open.set(false))

[play]
let ran = by_role(Role::Button).named("Ran rm -rf dist");
canvas.expect_expanded(ran.clone(), false)?;
canvas.click(ran.clone())?;
canvas.expect(by_role(Role::Dialog).named("rm -rf dist"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::Dialog).named("rm -rf dist"))?;
canvas.expect_focused(ran.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect(by_role(Role::Dialog).named("rm -rf dist"))?;
canvas.expect_accessible()?;

[preview "Opening a drawer" args(open:signal(false)) tags:[stateful] matrix:themes]
drawer control:open title:"Export output"
    activity_item slot:"trigger" label:"Exported 3 frames" detail:"2.1 s" width:300
    text "{OUTPUT}"

[play]
let exported = by_role(Role::Button).named("Exported 3 frames");
canvas.click(exported.clone())?;
canvas.expect(by_role(Role::Dialog).named("Export output"))?;
canvas.expect_text(OUTPUT)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(exported.clone())?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect(by_role(Role::Dialog).named("Export output"))?;
canvas.expect_accessible()?;

[preview "Opening a menu" matrix:themes]
menu
    activity_item slot:"trigger" label:"Checkpoint" detail:"3 min ago" width:300
    item label:"Restore to here"
    item label:"Copy the prompt"

[play]
let checkpoint = by_role(Role::Button).named("Checkpoint");
canvas.expect_expanded(checkpoint.clone(), false)?;
canvas.click(checkpoint.clone())?;
canvas.expect_expanded(checkpoint.clone(), true)?;
canvas.expect(by_role(Role::MenuItem).named("Restore to here"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(checkpoint.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(checkpoint.clone(), true)?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Restore to here"))?;
canvas.expect_accessible()?;
