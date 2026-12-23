[logic]
use crate::{StepStatus, StepsProgress, strings};
use telar::preview::by_role;
use telar::{ControlSize, HeadingLevel, Key, NamedKey, Role, Tone, Variant};

const TOOLS: [&str; 3] = ["Sketches", "Prototypes", "Spreadsheets"];
const CHOOSE_A_TOOL: &str = "Choose at least one";
const NAME_TAKEN: &str = "That workspace name is taken";

fn no_tool(tools: &Vec<&'static str>) -> Option<String> {
    tools.is_empty().then(|| String::from(CHOOSE_A_TOOL))
}

fn question(progress: &StepsProgress) -> String {
    format!("Question {} of {}", progress.number, progress.total)
}

fn said(status: &StepStatus) -> &'static str {
    match status {
        StepStatus::NotReached => "To do",
        StepStatus::Answered => "Done",
        StepStatus::Skipped => "Skipped",
        StepStatus::Invalid => "Needs an answer",
        StepStatus::LeftOut => "Not needed",
    }
}

fn status_of(progress: &StepsProgress, index: usize) -> String {
    progress.steps.get(index).map_or("", said).to_string()
}

fn tone_of(progress: &StepsProgress, index: usize) -> Tone {
    match progress.steps.get(index) {
        Some(StepStatus::Answered) => Tone::Success,
        Some(StepStatus::Invalid) => Tone::Danger,
        _ => Tone::Ink,
    }
}

[previews "Forms/Steps" layout:centered]
A form answered a step at a time, its steps shown one at a time in the order they are written, with Previous, Skip on an optional step, Next, and Submit on the last. Next checks only the step in view, and moves the keyboard onto the next step, or onto the first control in error; Submit checks the rest and returns to a step still wrong. A progress bar over the steps says how far along the person is. The steps draw no frame of their own: a card, a dialog or a drawer holds them and owns closing them and keeping the answers.

[preview "Default" values(size:ControlSize::Regular) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
steps label:"Steps" size:size progress_hidden:false on_submit:(|| {}) on_change:(|_| {}) width:360
    step title:"Steps"
        text "Answered one at a time, in order."
    step title:"Second step" description:"Next checks the step in view."
        text "Previous goes back without checking."
    step title:"Last step"
        text "Submit sends every answer."

[play]
let first = by_role(Role::NamedGroup).named("Steps");
let second = by_role(Role::NamedGroup).named("Second step");
let last = by_role(Role::NamedGroup).named("Last step");
let [next, previous, submit] = [strings::NEXT, strings::PREVIOUS, strings::SUBMIT]
    .map(|key| by_role(Role::Button).named(canvas.within(|| strings::text(key))));
let [step_one, step_two] = ["1", "2"].map(|position| {
    canvas.within(|| {
        strings::text_with(strings::STEP_OF, &[("position", position), ("count", "3")])
    })
});
canvas.expect(by_role(Role::Form).named("Steps"))?;
canvas.expect(first.clone())?;
canvas.expect_inside(
    by_role(Role::Heading(HeadingLevel::Three)).named("Steps"),
    first.clone(),
)?;
canvas.expect_value(by_role(Role::ProgressBar).named(step_one), 100.0 / 3.0)?;
canvas.expect_absent(second.clone())?;
canvas.expect_no_text("Previous goes back without checking.")?;
canvas.expect_absent(previous.clone())?;
canvas.click(next.clone())?;
canvas.expect_focused(second.clone())?;
canvas.expect_described(second.clone(), "Next checks the step in view.")?;
canvas.expect_absent(first.clone())?;
canvas.expect(by_role(Role::ProgressBar).named(step_two))?;
canvas.expect_action("on_change", 1)?;
canvas.click(previous.clone())?;
canvas.expect_focused(first.clone())?;
canvas.tab()?;
canvas.expect_focused(next.clone())?;
canvas.click(next.clone())?;
canvas.click(next.clone())?;
canvas.expect_focused(last.clone())?;
canvas.expect_absent(next)?;
canvas.click(submit)?;
canvas.expect_action("on_submit", 1)?;
canvas.click(previous.clone())?;
canvas.expect_focused(second)?;
canvas.expect_accessible()?;

[preview "A questionnaire" values(progress:signal(StepsProgress::default()), role:signal(None::<&'static str>), tools:signal(Vec::<&'static str>::new()), often:signal(None::<&'static str>)) tags:[stateful] matrix:themes snapshot:start]
card title:"Team survey" description:"Five questions about how your team works." width:440
    steps label:"Team survey" track_progress:progress progress_label:(question(&progress.get())) on_submit:(|| {})
        step title:"Your role"
            field required
                radio_group label:"Role" value:role
                    control_card description:"Layouts, flows and the details of each screen"
                        radio value:"design" label:"Design"
                    control_card description:"Building and shipping what is designed"
                        radio value:"engineering" label:"Engineering"
                    control_card description:"Deciding what is built next"
                        radio value:"product" label:"Product"
        step title:"What you work with" description:"Choose every one you use in a week."
            field_group label:"Tools" required error:(tools.with(no_tool))
                for index in 0..TOOLS.len()
                    checkbox label:"{TOOLS[index]}" selected:(tools.holds(TOOLS[index]))
        step title:"How often you meet"
            field required
                radio_group label:"Meetings" value:often
                    radio value:"daily" label:"Every day"
                    radio value:"weekly" label:"Every week"
                    radio value:"monthly" label:"Every month"
        step title:"Anything else" description:"Optional." optional
            field description:"What would make your week easier"
                text_input label:"Comments" multiline rows:3
        step title:"Stay in touch"
            field
                checkbox label:"Email me the results"

[play]
let next = by_role(Role::Button).named("Next");
let role = by_role(Role::RadioGroup).named("Role");
let tools = by_role(Role::NamedGroup).named("Tools");
canvas.expect(by_role(Role::Section).named("Team survey"))?;
canvas.expect(by_role(Role::ProgressBar).named("Question 1 of 5"))?;
canvas.expect_invalid(role.clone(), false)?;
canvas.click(next.clone())?;
canvas.expect_focused(by_role(Role::Radio).named("Design"))?;
canvas.expect_invalid(role.clone(), true)?;
canvas.expect_invalid(by_role(Role::NamedGroup).named("Your role"), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_toggled(by_role(Role::Radio).named("Engineering"), true)?;
canvas.expect_invalid(role, false)?;
canvas.click(next.clone())?;
canvas.expect_focused(by_role(Role::NamedGroup).named("What you work with"))?;
canvas.expect(by_role(Role::ProgressBar).named("Question 2 of 5"))?;
canvas.expect_no_text(CHOOSE_A_TOOL)?;
canvas.click(next.clone())?;
canvas.expect_focused(by_role(Role::CheckBox).named("Sketches"))?;
canvas.expect_invalid(tools.clone(), true)?;
canvas.expect_text(CHOOSE_A_TOOL)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_invalid(tools, false)?;
canvas.click(next.clone())?;
canvas.click(by_role(Role::Radio).named("Every week"))?;
canvas.click(next.clone())?;
canvas.expect_focused(by_role(Role::NamedGroup).named("Anything else"))?;
canvas.click(by_role(Role::Button).named("Skip"))?;
canvas.expect(by_role(Role::ProgressBar).named("Question 5 of 5"))?;
canvas.click(by_role(Role::Button).named("Submit"))?;
canvas.expect_action("on_submit", 1)?;
canvas.expect_accessible()?;

[preview "In a dialog, in its own words" values(open:signal(true)) tags:[stateful] matrix:themes]
dialog control:open title:"Export frames" description:"Three steps, then the files are written."
    button slot:"trigger" label:"Export…"
    steps label:"Export frames" size:ControlSize::Large variant:Variant::Outline tone:Tone::Accent previous_label:"Back" next_label:"Continue" skip_label:"Not now" submit_label:"Export" on_submit:(move || open.set(false))
        step title:"Frames"
            field_group label:"Which frames"
                checkbox label:"Selected frames only" selected:(signal(true))
        step title:"Format"
            field required
                radio_group label:"Format" value:(signal(Some("png")))
                    radio value:"png" label:"PNG"
                    radio value:"svg" label:"SVG"
        step title:"A name for the files" optional
            field
                text_input label:"File name"

[play]
let dialog = by_role(Role::Dialog).named("Export frames");
canvas.expect(dialog.clone())?;
canvas.expect_inside(by_role(Role::Form).named("Export frames"), dialog.clone())?;
canvas.expect_absent(by_role(Role::Button).named("Next"))?;
canvas.click(by_role(Role::Button).named("Continue"))?;
canvas.expect(by_role(Role::Button).named("Back"))?;
canvas.click(by_role(Role::Button).named("Continue"))?;
canvas.expect(by_role(Role::Button).named("Not now"))?;
canvas.click(by_role(Role::Button).named("Export"))?;
canvas.expect_action("on_submit", 1)?;
canvas.expect_absent(dialog.clone())?;
canvas.click(by_role(Role::Button).named("Export…"))?;
canvas.click(by_role(Role::Button).named("Continue"))?;
canvas.click(by_role(Role::Button).named("Continue"))?;
canvas.expect_focused(by_role(Role::NamedGroup).named("A name for the files"))?;

[preview "Errors found on sending" values(taken:signal(None::<String>)) tags:[stateful] matrix:themes]
card title:"New workspace" width:400
    steps label:"New workspace" value:(signal(1usize)) on_submit:(move || taken.set(Some(String::from(NAME_TAKEN))))
        step title:"Name"
            field required error:(taken.get())
                text_input label:"Workspace name" value:(signal(String::from("studio"))) on_change:(move |_| taken.set(None))
        step title:"Members"
            field description:"Invite them now or later"
                text_input label:"Emails"

[play]
let name = by_role(Role::TextInput).named("Workspace name");
canvas.expect(by_role(Role::NamedGroup).named("Members"))?;
canvas.click(by_role(Role::Button).named("Submit"))?;
canvas.expect_action("on_submit", 1)?;
canvas.expect_focused(name.clone())?;
canvas.expect_invalid(name.clone(), true)?;
canvas.expect_described(name.clone(), NAME_TAKEN)?;
canvas.expect(by_role(Role::ProgressBar).named("Step 1 of 2"))?;
canvas.type_text(name.clone(), "-2")?;
canvas.expect_invalid(name.clone(), false)?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_focused(by_role(Role::NamedGroup).named("Members"))?;
canvas.click(by_role(Role::Button).named("Submit"))?;
canvas.expect_action("on_submit", 2)?;
canvas.expect_focused(name)?;

[preview "A progress of its own" values(progress:signal(StepsProgress::default()), agreed:signal(false)) tags:[stateful] matrix:themes]
card title:"Set up billing" width:440
    col gap:16
        row gap:8 wrap
            for index in 0..3
                tag label:"{index + 1}. {status_of(&progress.get(), index)}" variant:Variant::Soft tone:(tone_of(&progress.get(), index))
        steps label:"Set up billing" track_progress:progress progress_hidden next_disabled:(!agreed.get()) on_submit:(|| {})
            step title:"Terms"
                checkbox label:"I agree to the terms" selected:agreed
            step title:"Plan"
                field required
                    radio_group label:"Plan" value:(signal(None::<&'static str>))
                        radio value:"monthly" label:"Monthly"
                        radio value:"yearly" label:"Yearly"
            step title:"Receipts" optional
                field
                    text_input label:"Send receipts to"

[play]
let next = by_role(Role::Button).named("Next");
canvas.expect_absent(by_role(Role::ProgressBar))?;
canvas.expect_text("1. Done")?;
canvas.expect_text("2. To do")?;
canvas.expect_disabled(next.clone(), true)?;
canvas.click(by_role(Role::CheckBox).named("I agree to the terms"))?;
canvas.expect_disabled(next.clone(), false)?;
canvas.click(next.clone())?;
canvas.expect_text("2. Done")?;
canvas.click(next.clone())?;
canvas.expect_focused(by_role(Role::Radio).named("Monthly"))?;
canvas.expect_text("2. Needs an answer")?;

[preview "Resumed, and reset" values(name:signal(String::from("Mira Okafor")), at:signal(1usize)) tags:[stateful] matrix:themes]
card title:"Profile" width:400
    steps label:"Profile" value:at on_change:(|_| {}) on_reset:(move || name.set(String::from("Mira Okafor"))) on_submit:(|| {})
        step title:"Photo"
            text "A picture of you, or none."
        step title:"Name"
            field required
                text_input label:"Full name" value:name
        step title:"About you" optional
            field
                text_input label:"Bio" multiline rows:3

[play]
let full_name = by_role(Role::TextInput).named("Full name");
canvas.expect(by_role(Role::ProgressBar).named("Step 2 of 3"))?;
canvas.expect_value(full_name.clone(), "Mira Okafor")?;
canvas.type_text(full_name.clone(), " Jr")?;
canvas.click(by_role(Role::Button).named("Previous"))?;
canvas.click(by_role(Role::Button).named("Reset"))?;
canvas.expect_action("on_reset", 1)?;
canvas.expect_focused(by_role(Role::NamedGroup).named("Name"))?;
canvas.expect_value(full_name, "Mira Okafor")?;

[preview "Steps that apply to earlier answers" values(team:signal(false)) tags:[stateful] matrix:themes]
card title:"New project" width:400
    steps label:"New project" on_submit:(|| {})
        step title:"Who it is for"
            field
                switch label:"Shared with a team" selected:team
        step title:"Team" applies:team
            field description:"Everyone invited can edit"
                text_input label:"Invite by email"
        step title:"Name"
            field required
                text_input label:"Project name"

[play]
canvas.expect(by_role(Role::ProgressBar).named("Step 1 of 2"))?;
canvas.click(by_role(Role::Switch).named("Shared with a team"))?;
canvas.expect(by_role(Role::ProgressBar).named("Step 1 of 3"))?;
canvas.click(by_role(Role::Button).named("Next"))?;
canvas.expect_focused(by_role(Role::NamedGroup).named("Team"))?;

[preview "Locales" values(at:signal(1usize)) tags:[stateful] matrix:[(locale:[en es]) (locale:[ar] dir:[rtl])]]
steps label:"Steps" value:at on_reset:(|| {}) on_submit:(|| {}) width:400
    step title:"Account"
        text "…"
    step title:"Photo" optional
        text "…"
    step title:"Done"
        text "…"
