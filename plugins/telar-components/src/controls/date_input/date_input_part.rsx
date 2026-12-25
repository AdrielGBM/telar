[logic]
use std::rc::Rc;

use crate::controls::date_input::parts::{Parts, localized, number_of, says_all};
use crate::{shared, strings};
use telar::focus::{self, Step};
use telar::{
    Characters, ControlSize, Direction, Key, ModifiersState, NamedKey, NodeId, NumericValue,
    TextKind, decimal_digit,
};
use telar_i18n::{Calendar, CalendarAlgorithm, Date, DateField, Iso};

/// One part of a [`date_input`](crate::date_input), its day, its month or its year: a spin button a reader hears by the part's name and its number, typed in digits, stepped with the arrows, and left for the next part once typed full.
pub(crate) struct Props {
    /// Which part it is.
    pub field: DateField,
    /// What the date's parts hold.
    pub parts: Parts,
    /// The calendar the date is counted in, `None` for the locale's.
    pub algorithm: Option<CalendarAlgorithm>,
    /// The day an empty part steps from.
    pub around: Rc<dyn Fn() -> Date<Iso>>,
    /// Which way the parts run, which the left and right arrows walk.
    pub reads: Direction,
    /// Hands the keyboard to the part `by` places on from `field`, answering whether there was one: the next or the one before, across every part the field holds.
    #[props(some, default)]
    pub walk: Option<Handler<fn(DateField, isize) -> bool>>,
    /// Whether the date typed fails its checks.
    #[props(into, default)]
    pub invalid: Reactive<bool>,
    /// What describes the date, as its field's description.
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
let algorithm = props.algorithm;
let calendar = move || Calendar::current(algorithm);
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
        let calendar = calendar();
        let written = localized(&text, |digit| calendar.number(digit));
        if written != text {
            draft.set(written);
            return;
        }
        if parts.take_set(field) {
            return;
        }
        let typing = untrack(|| held.get().is_some_and(focus::is_focused));
        if typing
            && says_all(
                field.digits(),
                &text,
                &untrack(|| parts.range(&calendar, field)),
            )
        {
            walk(1);
        }
    }
});
let step = {
    let (parts, around) = (parts.clone(), Rc::clone(&props.around));
    move |by: i32| parts.step(&calendar(), field, by, around())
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
    let (parts, around) = (parts.clone(), Rc::clone(&props.around));
    move || {
        let calendar = calendar();
        let now = parts.number(field)?;
        let range = parts.range(&calendar, field);
        let (low, high) = ((*range.start()).min(now), (*range.end()).max(now));
        let reading =
            NumericValue::new(f64::from(low)..=f64::from(high), f64::from(now)).ok()?;
        let month = (field == DateField::Month)
            .then(|| u8::try_from(now).ok())
            .flatten()
            .zip(Some(
                parts
                    .number(DateField::Year)
                    .unwrap_or_else(|| calendar.year(around())),
            ))
            .and_then(|(month, year)| calendar.date(year, month, 1))
            .map(|month| calendar.month_name(month).into());
        Some(telar::Value::Number {
            reading,
            text: month,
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
        number.is_some_and(|number| parts.set(&calendar(), field, number))
    }
};
let name = move || {
    strings::text(match field {
        DateField::Day => strings::DAY,
        DateField::Month => strings::MONTH,
        DateField::Year => strings::YEAR,
    })
};
let placeholder = "\u{2013}".repeat(field.digits());
let width = (shared::control_height(size) * 0.3 * field.digits() as f32 + shared::gap_xs(size))
    .max(telar::MIN_TARGET);
let described = props.described.clone();
let invalid = props.invalid.clone();
let described_by = props.described_by.clone();
let required = props.required.clone();
let tone = props.tone.clone();

[view]
input value:draft placeholder:placeholder a11y_label:(name()) track_focus_id:held
        characters:(Characters::Digits) text_kind:(TextKind::Digits) max_chars:(field.digits()) overwrites_when_full select_on_focus select_on_press
        font_size:(size.text_scale())em text_align:center height:(shared::control_height(size)) width:width
        on_key:(|key, modifiers| keys(key, modifiers))
        role:spinbutton valued:(reading()) on_step:(|direction| stepped(direction)) on_assign:(|value| assigned(value))
        described:(described.get()) described_by:(described_by.get()) invalid:(invalid.get()) required:(required.get())
        accent:(shared::toned(tone.as_ref()))
