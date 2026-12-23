[logic]
use std::rc::Rc;

use crate::forms::steps::context::{Handlers, Steps, StepsContext, StepsProgress};
use crate::shared::{self, Mark};
use crate::strings;
use telar::{ControlSize, Press, Tone, Variant};

/// A form answered a step at a time: an onboarding, a checkout, a questionnaire. It holds [`step`](crate::step)s, shown one at a time in the order they are written, and under them the actions that move between them: Previous, back to the step before; Skip, on an optional step; Next, on to the step after; and Submit in Next's place on the last.
///
/// Next checks the step in view alone, as a [`form`](crate::form) checks what it holds when submitted: while anything in it is wrong, what a control finds itself (a required one holding nothing) and what each `error` says, every error of the step shows and the keyboard goes to its first control in error; with nothing wrong, the next step comes into view and the keyboard goes onto it, where a reader hears its title and description. Enter in a one-line text input of a step does what Next does. Previous and Skip check nothing; a skipped step is left unanswered on purpose, told apart from one not reached, and not checked when the steps are submitted. Submit checks the step in view, then every other step not skipped: one still wrong is returned to, its errors shown and the keyboard on its first control in error; with none, `on_submit` runs. An error found after that, by the work behind `on_submit` or a check of the answers as a whole, is handed back to the `error` of its field or of its step, and the first step it makes wrong is returned to in the same way.
///
/// The step in view comes in from the side the person is heading, from the end of the line going forward and from its start going back, fading in as it moves; the progress and the actions stay where they are, and under reduced motion nothing moves. The others are out of Tab's reach and unheard. A step that does not `apply` to the answers given before it is left out of the order, the count and the checks. A caller that holds the step in view in `value` returns to a step or resumes at one saved; the steps reached before the one they open at count as answered, and Reset, with `on_reset`, goes back to it, after the person's answers are put back.
///
/// Over the steps a `progress` bar says how far along the person is, named "Step 2 of 5" in the locale's words, or by `progress_label`; a caller drawing a progress of its own hides it with `progress_hidden` and reads where the person is from the signal handed to `track_progress`, which also says each step's status. The actions are `button`s of the steps' `size`: Next and Submit in its `variant` and `tone`, Previous, Skip and Reset in `ghost` and the ink of the text around them, Previous at the start of the line and the others at its end, so in a right-to-left surface Previous stands on the right and Next on the left, each chevron pointing the way it goes.
///
/// A reader hears the steps as a form named by its `label`, a landmark to move to, and each step as a group named by its title and described by its description and the errors it shows of its own, invalid while anything in it shows an error. It draws nothing of its own around them: a [`card`](crate::card), a [`dialog`](crate::dialog) or a [`drawer`](crate::drawer) holds it, and owns closing it and keeping the answers.
pub struct Props {
    /// What the steps are called: the form's name to assistive technology, never drawn, since a heading over them says it to everyone else.
    #[props(into)]
    pub label: Reactive<String>,
    /// The steps: [`step`](crate::step)s, written in the order they are answered in.
    #[props(default)]
    pub children: Children,
    /// The step in view, counted among every `step` written in the steps from 0, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which the actions write as the person moves; a step that does not apply shows the next one that does. What it holds as the steps are built is where they open, and where Reset returns. `None` (the default) holds its own, opening at the first step.
    #[props(some, into, default)]
    pub value: Option<Binding<usize>>,
    /// Fires with the step the actions moved to, counted as `value` counts it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(usize)>>,
    /// Runs when the steps are submitted with nothing wrong in any step not skipped.
    #[props(some, default)]
    pub on_submit: Option<Handler>,
    /// Shows Reset among the actions, which starts the steps over at the step they opened at, nothing skipped and no error shown, then runs this, which puts the person's answers back to the ones the steps were opened with.
    #[props(some, default)]
    pub on_reset: Option<Handler>,
    /// A signal the steps keep up to date with where the person is, what a caller drawing a progress of its own or holding Next reads: the step in view, its number among the steps that apply, how many apply, and each step's [`StepStatus`](crate::StepStatus). Whatever else is written into it is written over.
    #[props(some, default)]
    pub track_progress: Option<RwSignal<StepsProgress>>,
    /// The name of the progress bar over the steps, drawn as its caption and heard as its name. `None` (the default) is "Step 2 of 5" in the locale's words, the localized `telar_components.step_of` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub progress_label: Option<Reactive<String>>,
    /// Leaves the progress bar out, for a caller drawing a progress of its own from what `track_progress` holds.
    #[props(default)]
    pub progress_hidden: bool,
    /// Holds Next, and Submit on the last step, while it reads true: they take no press, Enter in a step does nothing, and a reader hears them disabled, as a caller holding the person on a step until it is answered wants. Previous and Skip stay.
    #[props(into, default)]
    pub next_disabled: Reactive<bool>,
    /// Whether the steps are being sent: Submit shows a spinner and is heard busy, and nothing submits them again until it reads false.
    #[props(into, default)]
    pub loading: Reactive<bool>,
    /// How large the actions and the progress bar are drawn, and the space between the steps' parts, as [`ControlSize`] works them out. What a step holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// How Next and Submit carry their color: `solid` (the default) for the action that moves the person on.
    #[props(default)]
    pub variant: Variant,
    /// What Next's and Submit's color says, and the progress bar's: a named tone, or a color of the caller's.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// The words of Previous. `None` (the default) uses the localized `telar_components.previous` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub previous_label: Option<Reactive<String>>,
    /// The words of Next. `None` (the default) uses the localized `telar_components.next` message.
    #[props(some, into, default)]
    pub next_label: Option<Reactive<String>>,
    /// The words of Skip. `None` (the default) uses the localized `telar_components.skip` message.
    #[props(some, into, default)]
    pub skip_label: Option<Reactive<String>>,
    /// The words of Submit. `None` (the default) uses the localized `telar_components.submit` message.
    #[props(some, into, default)]
    pub submit_label: Option<Reactive<String>>,
    /// The words of Reset. `None` (the default) uses the localized `telar_components.reset` message.
    #[props(some, into, default)]
    pub reset_label: Option<Reactive<String>>,
}

/// The words of an action: the caller's, or the locale's under `key`.
fn words(own: &Option<Reactive<String>>, key: &'static str) -> Reactive<String> {
    match own {
        Some(own) => own.clone(),
        None => Reactive::of(move || strings::text(key)),
    }
}

let size = props.size;
let current = props.value.clone().unwrap_or_else(|| signal(0).into());
let steps = Steps::new(
    current,
    size,
    Handlers {
        on_change: props.on_change.clone(),
        on_submit: props.on_submit.clone(),
        on_reset: props.on_reset.clone(),
        next_disabled: props.next_disabled.clone(),
        loading: props.loading.clone(),
    },
);
if let Some(out) = props.track_progress {
    let steps = Rc::clone(&steps);
    effect(move || out.set(steps.progress()));
}
let joined = StepsContext {
    steps: Rc::clone(&steps),
};
let progress_label = {
    let (own, steps) = (props.progress_label.clone(), Rc::clone(&steps));
    move || match &own {
        Some(own) => own.get(),
        None => {
            let progress = steps.progress();
            strings::text_with(
                strings::STEP_OF,
                &[
                    ("position", &progress.number.to_string()),
                    ("count", &progress.total.to_string()),
                ],
            )
        }
    }
};
let reached = {
    let steps = Rc::clone(&steps);
    move || {
        let progress = steps.progress();
        match progress.total {
            0 => 0.0,
            total => progress.number as f32 / total as f32,
        }
    }
};
let previous = words(&props.previous_label, strings::PREVIOUS);
let next = words(&props.next_label, strings::NEXT);
let skip = words(&props.skip_label, strings::SKIP);
let submit = words(&props.submit_label, strings::SUBMIT);
let reset = words(&props.reset_label, strings::RESET);
let resets = props.on_reset.is_some();
let variant = props.variant;
let go_back = {
    let steps = Rc::clone(&steps);
    move |_: Press| steps.previous()
};
let go_on = {
    let steps = Rc::clone(&steps);
    move |_: Press| steps.next()
};
let leave = {
    let steps = Rc::clone(&steps);
    move |_: Press| steps.skip()
};
let start_over = {
    let steps = Rc::clone(&steps);
    move |_: Press| steps.reset()
};

[view]
col role:form a11y_label:$props.label gap:(shared::gap_lg(size))
    if !props.progress_hidden
        progress label:(progress_label()) value:(reached()) size:size tone:(props.tone.clone()) width:100%
    col
        children props.children member_of:joined
    if steps.in_view().is_some()
        row justify:between align:center wrap gap:(shared::gap_md(size))
            row align:center gap:(shared::gap_sm(size))
                if steps.has_previous()
                    button label:(previous.clone()) variant:ghost tone:Tone::Ink size:size on_press:(go_back.clone())
                        glyph slot:"leading" shape:Mark::ChevronBack size:size
                if resets
                    button label:(reset.clone()) variant:ghost tone:Tone::Ink size:size on_press:(start_over.clone())
            row align:center gap:(shared::gap_sm(size))
                if steps.may_skip()
                    button label:(skip.clone()) variant:ghost tone:Tone::Ink size:size on_press:(leave.clone())
                if steps.at_last()
                    button label:(submit.clone()) variant:variant tone:(props.tone.clone()) size:size
                            disabled:(props.next_disabled.clone()) loading:(props.loading.clone()) on_press:(go_on.clone())
                else
                    button label:(next.clone()) variant:variant tone:(props.tone.clone()) size:size
                            disabled:(props.next_disabled.clone()) on_press:(go_on.clone())
                        glyph slot:"trailing" shape:Mark::ChevronForward size:size
