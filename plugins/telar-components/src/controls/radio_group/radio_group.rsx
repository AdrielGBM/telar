[logic]
use std::cell::RefCell;
use std::rc::Rc;

use crate::forms::field::context::{FieldContext, said_together};
use crate::forms::field_group::context::FieldGroupContext;
use crate::{LabelPlacement, shared, strings};
use telar::{
    Axis, ControlSize, Handler, Membership, RovingAxis, RovingGroup, on_cleanup, use_membership,
};

/// What a [`radio`](crate::radio) learns from the [`radio_group`] it is built in: whether its value is the one chosen, how to choose it, its place among the group's keys, and how the group draws its radios.
pub(crate) struct Group<T: 'static> {
    value: RwSignal<Option<T>>,
    values: Rc<RefCell<Vec<Option<T>>>>,
    roving: RovingGroup,
    on_select: Option<Handler<fn(T)>>,
    pub(crate) size: ControlSize,
    pub(crate) tone: Reactive<Tone>,
    pub(crate) disabled: Rc<dyn Fn() -> bool>,
    pub(crate) invalid: Rc<dyn Fn() -> bool>,
}

/// The membership a [`radio_group`] gives its radios, found by the type of their value, so a radio whose value is not the group's type is no member of it.
pub(crate) struct RadioGroupContext<T: 'static>(pub(crate) Rc<Group<T>>);

impl<T> Clone for RadioGroupContext<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T: 'static> Membership for RadioGroupContext<T> {}

impl<T: Clone + PartialEq + 'static> RadioGroupContext<T> {
    /// Counts `value` among the radios until the radio is cleaned up, and answers the group the radio joins for the keys and its place in it.
    pub(crate) fn join(&self, value: &T) -> (RovingGroup, usize) {
        let at = {
            let mut values = self.0.values.borrow_mut();
            values.push(Some(value.clone()));
            values.len() - 1
        };
        let values = Rc::clone(&self.0.values);
        on_cleanup(move || {
            if let Some(slot) = values.borrow_mut().get_mut(at) {
                *slot = None;
            }
        });
        (self.0.roving.clone(), at)
    }

    /// Whether `value` is the one chosen now.
    pub(crate) fn chosen(&self, value: &T) -> bool {
        self.0.value.with(|chosen| chosen.as_ref() == Some(value))
    }

    /// Chooses `value`, reporting it to `on_select` unless it was already the one chosen.
    pub(crate) fn choose(&self, value: T) {
        choose(self.0.value, self.0.on_select.as_ref(), value);
    }
}

fn choose<T: Clone + PartialEq>(
    chosen: RwSignal<Option<T>>,
    on_select: Option<&Handler<fn(T)>>,
    value: T,
) {
    if chosen.with(|chosen| chosen.as_ref() == Some(&value)) {
        return;
    }
    chosen.set(Some(value.clone()));
    if let Some(on_select) = on_select {
        on_select.run(value);
    }
}

/// The space between the radios: a row of them stands apart as separate controls do, while a column already stands a control height to each.
fn radio_gap(orientation: Axis, size: ControlSize) -> f32 {
    match orientation {
        Axis::Horizontal => shared::gap_lg(size),
        Axis::Vertical => shared::gap_xs(size),
    }
}

/// A set of [`radio`](crate::radio)s choosing one value among them, or none yet: a format to export in, a plan, a size. Its radios are the ones built in it whose value is a `T`, each standing for its value.
///
/// One stop in the tab order, landing on the chosen radio, or the first while none is: the arrows move focus from radio to radio and choose the one they reach, wrapping at either end, with Left and Right following the writing direction, and Home and End go to the first and the last, passing over a disabled radio. A press on a radio, or on its label, chooses it; a chosen radio stays chosen when pressed again. A reader hears the set as a radio group called by its `label`, and each radio as checked or not.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, then announced invalid while there is an error, each radio not chosen drawn with its ring in the danger tone; while the field is required, the mark stands after its caption and a reader hears "Required" first in what describes it, since a group is not filled in itself. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props<T: Clone + PartialEq + 'static> {
    /// The value chosen, `None` inside the signal while none is. Leaving it out keeps its own state, starting with none chosen.
    #[props(some, into, default)]
    pub value: Option<RwSignal<Option<T>>>,
    /// A small caption stacked above the radios, and what a reader calls the group.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the radios (the default) or beside them, at their start.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line. Not part of the name a reader calls the group by.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears: a group under a [`field_group`](crate::field_group)'s legend that already names it. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How large the radios are drawn: their rings, dots and labels, the control height each stands at, and the space between them, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What the chosen radio's color says: a named tone, or a color of the caller's (`tone:$theme.brand`, `tone:#ff8800`), which its ring and dot are drawn in.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// The way the radios run: one under the other (`vertical`, the default), or side by side from the inline start, wrapping where the width runs out (`horizontal`).
    #[props(default = Axis::Vertical)]
    pub orientation: Axis,
    /// Whether every radio is unavailable, whatever its own `disabled` says. While true, or while a [`field_group`](crate::field_group) it is in is disabled, none takes a press, the group is skipped by Tab, and every radio is announced as disabled and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the value a press or a key chose, when it is not the one already chosen.
    #[props(some, default)]
    pub on_select: Option<Handler<fn(T)>>,
    /// The radios: [`radio`](crate::radio)s whose value is a `T`, each by itself or inside a [`control_card`](crate::control_card).
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let field = use_membership::<FieldContext>();
let group_of = use_membership::<FieldGroupContext>();
let disabled: Rc<dyn Fn() -> bool> = {
    let (own, group_of) = (props.disabled.clone(), group_of.clone());
    Rc::new(move || own.get() || group_of.as_ref().is_some_and(FieldGroupContext::disabled))
};
let invalid: Rc<dyn Fn() -> bool> = {
    let field = field.clone();
    Rc::new(move || field.as_ref().is_some_and(FieldContext::invalid))
};
let required = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::required)
};
let described = {
    let (field, required) = (field.clone(), required.clone());
    move || {
        said_together([
            required().then(|| strings::text(strings::REQUIRED)),
            field.as_ref().and_then(FieldContext::description),
        ])
    }
};
let wrong = Rc::clone(&invalid);
let value = props.value.unwrap_or_else(|| signal(None));
let values: Rc<RefCell<Vec<Option<T>>>> = Rc::default();
let on_select = props.on_select.clone();
let roving = {
    let (chosen_in, chosen_values) = (value, Rc::clone(&values));
    let (choosing_values, on_select) = (Rc::clone(&values), on_select.clone());
    RovingGroup::new(
        RovingAxis::Both,
        move || {
            let chosen = chosen_in.get()?;
            chosen_values
                .borrow()
                .iter()
                .position(|held| held.as_ref() == Some(&chosen))
        },
        move |at| {
            // Read out before choosing, which may build radios again and count them in.
            let reached = choosing_values.borrow().get(at).cloned().flatten();
            if let Some(reached) = reached {
                choose(value, on_select.as_ref(), reached);
            }
        },
    )
};
let context = RadioGroupContext(Rc::new(Group {
    value,
    values,
    roving,
    on_select,
    size,
    tone: props.tone.clone(),
    disabled,
    invalid,
}));
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};
let caption_mark = field.is_some().then(|| Reactive::of(required.clone()));
let orientation = props.orientation;

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) required:caption_mark
    // Only a horizontal group wraps: lines of wrapped radios are as wide as their widest radio, where one column of them is as wide as the group, so a description wraps in the group's width.
    if orientation == Axis::Horizontal
        row role:radiogroup a11y_label:$props.label described:(described()) invalid:(wrong()) gap:(radio_gap(orientation, size)) wrap
            children props.children member_of:context
    else
        col role:radiogroup a11y_label:$props.label described:(described()) invalid:(wrong()) gap:(radio_gap(orientation, size))
            children props.children member_of:context
