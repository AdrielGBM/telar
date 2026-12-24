[logic]
use crate::{Mark, WorkStatus};
use telar::preview::{by_role, by_text};
use telar::{ControlSize, Role};

const STEPS: [&str; 4] = [
    "Read the brief",
    "Grouped the layers",
    "Exported “Poster”",
    "Shared it with the print team",
];

[style]
@bordered
    stroke: $theme.border
    stroke_width: $theme.border_width

[previews "Display/Activity" layout:centered]
What happened, is happening or will, an `activity_item` each, in a column: an agent's steps, an audit log, a deploy's progress. It adds nothing a reader hears: its items are read in turn, and they keep the column before their labels once one has something there, so the labels line up. An activity inside the collapsible one of its items opens is indented by that column, so a summary opens into its steps and a step into its output. One that grows as work happens sets `announced` and is a log, whose new items a reader hears once each as they are added.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
activity size:regular width:300
    activity_item label:"Activity" detail:"3 steps"
        glyph slot:"leading" shape:Mark::Check
    activity_item label:"Grouped the layers"
        glyph slot:"leading" shape:Mark::Check
    activity_item label:"Exporting “Poster”…" status:WorkStatus::Running
        spinner slot:"leading" label:"Exporting" label_hidden

[play]
canvas.expect_described(by_text("Activity"), "3 steps")?;
canvas.expect(by_text("Grouped the layers"))?;
canvas.expect(by_role(Role::Status).named("Exporting “Poster”…"))?;
canvas.expect_absent(by_role(Role::Log))?;
canvas.expect_accessible()?;

[preview "Nested" signals(summary:true, step:true) tags:[stateful] matrix:themes]
activity width:320
    collapsible open:summary
        activity_item slot:"trigger" label:"Updated the poster" detail:"3 steps"
        activity
            activity_item label:"Read “Poster.fig”"
                glyph slot:"leading" shape:Mark::Check
            collapsible open:step
                activity_item slot:"trigger" label:"Ran the export" detail:"2.1 s"
                    glyph slot:"leading" shape:Mark::Check
                activity
                    activity_item label:"Exported 3 frames to “Exports”" status:WorkStatus::Pending
            activity_item label:"Shared it with the print team"
                glyph slot:"leading" shape:Mark::Check

[play]
let summary = by_role(Role::Button).named("Updated the poster");
let step = by_role(Role::Button).named("Ran the export");
canvas.expect_expanded(summary.clone(), true)?;
canvas.expect_expanded(step.clone(), true)?;
canvas.expect_text("Exported 3 frames to “Exports”")?;
canvas.click(step.clone())?;
canvas.expect_expanded(step.clone(), false)?;
canvas.expect_no_text("Exported 3 frames to “Exports”")?;
canvas.click(summary.clone())?;
canvas.expect_expanded(summary.clone(), false)?;
canvas.expect_absent(step.clone())?;
canvas.click(summary)?;
canvas.click(step)?;
canvas.expect_text("Exported 3 frames to “Exports”")?;
canvas.expect_accessible()?;

[preview "Growing, as a log" signals(count:2usize) tags:[stateful] matrix:themes]
col gap:12 width:300
    activity announced
        for step in STEPS.iter().copied().take($count) key *step
            activity_item label:"{step}"
                glyph slot:"leading" shape:Mark::Check
    button label:"Next step" variant:outline align_self:start disabled:($count == STEPS.len())
            on_press:(move |_| count.update(|count| *count = (*count + 1).min(STEPS.len())))

[play]
let log = by_role(Role::Log);
canvas.expect_inside(by_text("Grouped the layers"), log.clone())?;
canvas.expect_absent(by_text("Exported “Poster”"))?;
canvas.click(by_role(Role::Button).named("Next step"))?;
canvas.expect_inside(by_text("Exported “Poster”"), log.clone())?;
canvas.click(by_role(Role::Button).named("Next step"))?;
canvas.expect_inside(by_text("Shared it with the print team"), log)?;
canvas.expect_disabled(by_role(Role::Button).named("Next step"), true)?;
canvas.expect_accessible()?;

[preview "Markers in a conversation" matrix:themes]
col gap:16 width:340
    activity_item label:"Compacting the conversation…" status:WorkStatus::Running
        spinner slot:"leading" label:"Compacting" label_hidden
    activity_item @bordered label:"Switched to the “Brand” branch" detail:"main → brand"
    separator
        text "Today"
    col align:center gap:4 text_align:center
        glyph shape:Mark::Info size:ControlSize::Large
        text "Conversation compacted"
    separator
        button label:"Restore checkpoint" size:small variant:ghost tone:ink

[play]
canvas.expect(by_role(Role::Status).named("Compacting the conversation…"))?;
canvas.expect_described(by_text("Switched to the “Brand” branch"), "main → brand")?;
canvas.expect(by_text("Today"))?;
canvas.expect(by_text("Conversation compacted"))?;
canvas.expect(by_role(Role::Button).named("Restore checkpoint"))?;
canvas.expect_accessible()?;
