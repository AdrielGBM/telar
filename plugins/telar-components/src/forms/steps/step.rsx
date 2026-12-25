[logic]
use crate::forms::field::context::said_together;
use crate::forms::form::context::{ErrorsShown, FormContext};
use crate::forms::steps::context::{Joined, StepsContext};
use crate::shared;
use telar::focus::FocusId;
use telar::{ControlSize, Direction, HeadingLevel, NodeId, use_direction_at, use_membership};

/// One step of a [`steps`](crate::steps): a title over what it asks, a description under the title, and the fields, groups and controls the person answers it with, checked together when they press Next.
///
/// It is in view while it is the steps' step in view, and otherwise out of Tab's reach and unheard; what it holds is built with the steps and kept, so it keeps its state while another step is in view. Its fields and groups are checked by Next and Submit as a [`form`](crate::form)'s are when it is submitted: what is wrong with them shows once the person has left them, or once they pressed Next on the step. A message about the step as a whole, a check of its answers together, is its `error`, drawn under what it holds a line each in the danger tone and announced as it appears.
///
/// An `optional` step offers Skip. A step that does not `apply` to the answers given before it is left out of the order, the count and the checks, and keeps its answers for when it applies again.
///
/// A reader hears it as a group named by its title, described by its description and each error of its own it shows, invalid while anything in it shows an error, and its title as a heading. The keyboard lands on the step itself as it comes into view, and Tab goes on to what it holds.
///
/// Built outside a [`steps`](crate::steps), it is a step of nothing, never in view.
pub struct Props {
    /// What the step asks, drawn as its heading, and its name to assistive technology.
    #[props(into)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline, [`HeadingLevel::One`] the page's own title.
    pub heading_level: HeadingLevel = HeadingLevel::Three,
    /// Help drawn under the title in the quieter ink of a caption, and said to a reader after the step's name. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Each thing wrong with the step's answers taken together, one message to each, as "Pick a date after the start": drawn under what the step holds, a line each in the danger tone, and announced as it appears; said to a reader after the description; and making the step wrong, so Next holds on it. One message is written as it is, and an `Option` of one is that message or none. Empty (the default) adds nothing to what its fields find.
    #[props(into, default)]
    pub error: Reactive<Vec<String>>,
    /// Whether the person may leave the step unanswered: Skip passes it without checking it, and it is not checked when the steps are submitted.
    #[props(into, default)]
    pub optional: Reactive<bool>,
    /// Whether the step is asked, given the answers before it: while it reads false it is left out of the order, the count and the checks.
    #[props(into)]
    pub applies: Reactive<bool> = Reactive::default_to(|| true),
    /// The fields, groups and controls the step is answered with, which are checked when the person presses Next on it.
    #[props(default)]
    pub children: Children,
}

/// How far, along the line, the step in view stands from where it rests: `distance` toward the side it came from while `arrival` is under 1, toward the end of the line when it came `forward`, and its start otherwise, mirrored in a right-to-left surface.
fn shift(arrival: f32, forward: bool, direction: Direction, distance: f32) -> f32 {
    let toward_end = match direction {
        Direction::Rtl => -1.0,
        _ => 1.0,
    };
    let side = if forward { toward_end } else { -toward_end };
    side * distance * (1.0 - arrival)
}

let steps = use_membership::<StepsContext>().map(|joined| joined.steps);
let size = steps
    .as_ref()
    .map_or(ControlSize::default(), |steps| steps.size);
let node: RwSignal<Option<NodeId>> = signal(None);
let held: RwSignal<Option<FocusId>> = signal(None);
let id = steps.as_ref().map(|steps| steps.next_id());
let form = FormContext::new(Some(Handler::from({
    let steps = steps.clone();
    move || {
        if let Some((steps, id)) = steps.as_ref().zip(id) {
            steps.passed(id);
        }
    }
})));
if let Some((steps, id)) = steps.as_ref().zip(id) {
    steps.join(Joined::new(
        id,
        form.clone(),
        props.applies.clone(),
        props.optional.clone(),
        held,
    ));
}
let shown_errors = {
    let error = props.error.clone();
    let shown = ErrorsShown::follow_in(form.clone(), node, form.held().clone(), {
        let error = error.clone();
        move || !error.get().is_empty()
    });
    move || match shown.get() {
        true => error.get(),
        false => Vec::new(),
    }
};
let described = {
    let (description, shown_errors) = (props.description.clone(), shown_errors.clone());
    move || {
        said_together(
            std::iter::once(description.get()).chain(shown_errors().into_iter().map(Some)),
        )
    }
};
let in_view = {
    let steps = steps.clone();
    move || {
        steps
            .as_ref()
            .zip(id)
            .is_some_and(|(steps, id)| steps.shows(id))
    }
};
let arrival = {
    let steps = steps.clone();
    move || steps.as_ref().map_or(1.0, |steps| steps.arrival())
};
let offset = {
    let steps = steps.clone();
    move || {
        let (Some(steps), Some(at)) = (steps.as_ref(), node.get()) else {
            return 0.0;
        };
        shift(
            steps.arrival(),
            steps.came_forward(),
            use_direction_at(at),
            use_theme_tokens().motion_shift(),
        )
    }
};
let invalid = {
    let form = form.clone();
    move || form.shows_wrong()
};
let caption = size.text_scale() * shared::CAPTION_RATIO;
let heading_level = props.heading_level;

[view]
col track_node_id:node track_focus_id:held takes_focus role:namedgroup a11y_label:$props.title described:(described())
        invalid:(invalid()) shown:(in_view()) opacity:(arrival()) reachable_when_faded translate_x:(offset())
        gap:(shared::gap_md(size))
    col gap:(shared::gap_xs(size))
        heading text:props.title level:heading_level
        if let Some(description) = $props.description
            col font_size:(caption)em color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
                text "{$description}"
    col gap:(shared::gap_md(size))
        children props.children member_of:form
    // Always present, so a reader already follows it when an error arrives in it.
    col role:status font_size:(caption)em
        for error in shown_errors()
            text "{error}" margin_top:(shared::gap_xs(size)) color:(shared::error_ink())
