[logic]
use std::rc::Rc;

use crate::controls::date_input::parts::{localized, number_of, says_all};
use crate::controls::time_input::time_parts::{DIGITS, TimeParts};
use crate::{shared, strings};
use telar::focus::{self, Step};
use telar::{
    Characters, ControlSize, Direction, Key, ModifiersState, NamedKey, NodeId, NumericValue,
    TextKind, decimal_digit,
};
use telar_i18n::{Clock, HourCycle, Time, TimeField};

/// One numeric part of a [`time_input`](crate::time_input), its hour, its minute or its second: a spin button a reader hears by the part's name and its number, typed in digits, stepped with the arrows, and left for the next part once typed full.
pub(crate) struct Props {
    /// Which part it is.
    pub field: TimeField,
    /// What the time's parts hold.
    pub parts: TimeParts,
    /// The hours the clock counts, `None` for the locale's.
    pub cycle: Option<HourCycle>,
    /// The time an empty part steps from, `None` to step from the start or the end of its range.
    pub from: Option<Time>,
    /// Which way the parts run, which the left and right arrows walk.
    pub reads: Direction,
    /// Hands the keyboard to the part `by` places on from `field`, answering whether there was one.
    #[props(some, default)]
    pub walk: Option<Handler<fn(TimeField, isize) -> bool>>,
    /// Whether the time typed fails its checks.
    #[props(into, default)]
    pub invalid: Reactive<bool>,
    /// What describes the time, as its field's description.
    #[props(into, default)]
    pub described: Reactive<Option<String>>,
    /// The box holding what qualifies the field's caption, heard after what else describes the part.
    #[props(into, default)]
    pub described_by: Reactive<Option<NodeId>>,
    /// Whether the field must be filled in, which the part is announced as.
    #[props(into, default)]
    pub required: Reactive<bool>,
    /// What the field's color says, which the caret and the selection are, if it has one.
    #[props(default)]
    pub tone: Option<Reactive<Tone>>,
    /// How large the part is drawn.
    #[props(default)]
    pub size: ControlSize,
}

let field = props.field;
let parts = props.parts.clone();
let size = props.size;
let cycle = props.cycle;
let from = props.from;
let clock = move || Clock::current(cycle);
let draft = parts.draft(field);
let held = parts.held(field);
let walk = {
    let walk = props.walk;
    move |by: isize| walk.is_some_and(|walk| walk.run(field, by)) || true
};
effect({
    let (parts, walk) = (parts.clone(), walk.clone());
    move || {
        let text = draft.get();
        let clock = clock();
        let written = localized(&text, |digit| clock.number(digit));
        if written != text {
            draft.set(written);
            return;
        }
        if parts.take_set(field) {
            return;
        }
        let typing = untrack(|| held.get().is_some_and(focus::is_focused));
        if typing && says_all(DIGITS, &text, &TimeParts::range(&clock, field)) {
            walk(1);
        }
    }
});
let step = {
    let parts = parts.clone();
    move |by: i32| parts.step(&clock(), field, by, from)
};
let (back, on) = match props.reads {
    Direction::Ltr => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
    Direction::Rtl => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
};
let keys = {
    let (step, walk) = (step.clone(), walk.clone());
    move |key: &Key, modifiers: ModifiersState| match key {
        _ if shared::walk_chord(key, modifiers) => false,
        Key::Named(NamedKey::ArrowUp) => step(1) || true,
        Key::Named(NamedKey::ArrowDown) => step(-1) || true,
        Key::Named(named) if *named == back => walk(-1),
        Key::Named(named) if *named == on => walk(1),
        Key::Named(NamedKey::Backspace) if draft.peek().is_empty() => walk(-1),
        Key::Char(typed) if decimal_digit(*typed).is_none() && modifiers.is_plain() => {
            !draft.peek().is_empty() && walk(1)
        }
        _ => false,
    }
};
let reading = {
    let parts = parts.clone();
    move || {
        let now = parts.number(field)?;
        let range = TimeParts::range(&clock(), field);
        let (low, high) = ((*range.start()).min(now), (*range.end()).max(now));
        let reading =
            NumericValue::new(f64::from(low)..=f64::from(high), f64::from(now)).ok()?;
        Some(telar::Value::Number {
            reading,
            text: None,
        })
    }
};
let stepped = {
    let step = step.clone();
    move |direction: Step| match direction {
        Step::Increment => step(1),
        Step::Decrement => step(-1),
    }
};
let assigned = {
    let parts = parts.clone();
    move |value: &telar::Value| {
        let number = match value {
            telar::Value::Number { reading, .. } => Some(reading.now().round() as i32),
            telar::Value::Text(text) => number_of(text),
        };
        number.is_some_and(|number| parts.set(&clock(), field, number))
    }
};
let name = move || {
    strings::text(match field {
        TimeField::Hour => strings::HOUR,
        TimeField::Minute => strings::MINUTE,
        _ => strings::SECOND,
    })
};
let placeholder = "\u{2013}".repeat(DIGITS);
let width = (shared::control_height(size) * 0.3 * DIGITS as f32 + shared::gap_xs(size))
    .max(telar::MIN_TARGET);
let described = props.described.clone();
let invalid = props.invalid.clone();
let described_by = props.described_by.clone();
let required = props.required.clone();
let tone = props.tone.clone();

[view]
input value:draft placeholder:placeholder a11y_label:(name()) track_focus_id:held
        characters:(Characters::Digits) text_kind:(TextKind::Digits) max_chars:DIGITS overwrites_when_full select_on_focus select_on_press
        font_size:(size.text_scale())em text_align:center height:(shared::control_height(size)) width:width
        on_key:(|key, modifiers| keys(key, modifiers))
        role:spinbutton valued:(reading()) on_step:(|direction| stepped(direction)) on_assign:(|value| assigned(value))
        described:(described.get()) described_by:(described_by.get()) invalid:(invalid.get()) required:(required.get())
        accent:(shared::toned(tone.as_ref()))
