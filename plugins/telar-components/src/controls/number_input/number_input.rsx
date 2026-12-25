[logic]
use crate::LabelPlacement;
use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use crate::forms::form::context::FormContext;
use crate::layout::control_part::control_part::ControlPartContext;
use crate::shared::edit::write_through;
use crate::shared::field_member::FieldMember;
use crate::shared::{self, IconContent, Mark};
use crate::{ButtonProps, TextInputTokens, strings};
use telar::focus::Step;
use telar::{
    Container, ControlSize, FocusId, Key, ModifiersState, NamedKey, NumericValue, Scrub,
    TextAlign, TextKind, Tone, Transaction, Variant, step_factor, use_membership,
};

/// Turns the value into the text the input shows and starts typing from, before its unit.
pub type Format = Rc<dyn Fn(f32) -> String>;
/// Reads typed text, its unit already taken off, back into a value; `None` refuses it and leaves the value as it was.
pub type Parse = Rc<dyn Fn(&str) -> Option<f32>>;

/// Pointer travel per step of a drag, before Shift or Alt scale it: coarse, since a field is a few characters wide and a drag that crossed a whole value in that distance could not be aimed.
const PIXELS_PER_STEP: f32 = 4.0;

/// How many steps Page Up and Page Down take.
const PAGE: f32 = 10.0;

/// How far the other direction has to lead before a drag changes axis: wide enough that a steady hand near the diagonal never crosses it, narrow enough that a turn made on purpose is answered.
const AXIS_SWITCH: f32 = 12.0;

/// A number input's width in ems when the theme names none.
const WIDTH_EMS: f32 = 12.0;

/// A number input's own tokens, which an application's theme supplies through a `#[theme(extension)]` field. Its frame's paint and spacing are a text input's ([`TextInputTokens`]).
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct NumberInputTokens {
    /// The width a number input takes where what holds it leaves the room, at the regular size, scaled with its text: narrower where it does not, and as its call places it. `None` is 12 ems of the document's text, room for a four-digit number, a unit and its buttons.
    pub width: Option<f32>,
}

impl NumberInputTokens {
    /// The width a number input of `size` takes where what holds it leaves the room.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

/// Where a number input draws the buttons that step it, which the pointer presses and a reader finds by name; the keyboard steps it from the input itself. The number stands where the buttons leave it room to read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum NumberButtons {
    /// − before the number and + after it, the number centered between them.
    #[default]
    Sides,
    /// − and + side by side at the start of the line, the number at its end.
    Start,
    /// − and + side by side at the end of the line, the number at its start.
    End,
    /// No buttons: the number is stepped from the keyboard and by dragging it.
    None,
}

/// A number typed in place, stepped from the keyboard, by its buttons or by dragging it: one spin button to a reader, with its reading, its range and its steps.
///
/// While it does not hold the keyboard, a drag on it steps the number, across toward the end or up, a step every few pixels, ten times as far with Shift held and a tenth with Alt, measured from where the drag began so going out and back leaves the number it started at; it turns to the other direction only when that clearly leads. A click focuses it with the whole number selected, for typing over; once it holds the keyboard the pointer puts the caret and selects as in any field. What is typed is read with `parse`, its `unit` with it or without, and kept when Enter is pressed or the input is left, and Escape puts back the number it held. The arrows step it once, Page Up and Page Down ten steps, and Home and End take it to the ends of a range that has them. Its buttons step it and leave the keyboard where it was. Every step is the same, and every change goes through its [`transaction`](Self::transaction). A phone raises its keyboard of digits for it, with a decimal separator where the range's start or the step has a fraction, and its full keyboard where the range reaches below zero, since a pad of digits may have no minus.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is. Inside a [`form`](crate::form), Enter takes what was typed and then submits the form.
pub struct Props {
    /// Bound value. `None` (the default) is uncontrolled: the input owns a signal starting at `0.0` kept in range. Ignored when [`transaction`](Self::transaction) is given: its signal is the value.
    #[props(some, into, default)]
    pub value: Option<Binding<f32>>,
    /// The transaction every change goes through, joining one a popover already opened on the same value. `None` makes one over the value.
    #[props(some, default)]
    pub transaction: Option<Transaction<f32>>,
    /// A small caption stacked above the input, outside its frame, and what a reader calls the number. With `label_hidden` it is not drawn and still names the number. Inside a [`field`](crate::field) the required mark follows it while the field is required.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the frame (the default) or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the frames line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line: a `tag` saying the field is recommended, or in beta. Not part of the name a reader calls it by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears, for a number whose meaning the place around it already shows: a color's red channel in a row of channels. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How large the input is drawn: its height, padding, text and buttons, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// The least the number may be. `None` (the default) lets it go as low as it goes. A `min` past [`max`](Self::max) is an error when the input is built.
    #[props(some, default)]
    pub min: Option<f32>,
    /// The most the number may be. `None` (the default) lets it go as high as it goes.
    #[props(some, default)]
    pub max: Option<f32>,
    /// One step, for the keys, the buttons and the drag, the same however far the number has gone. `None` (the default) is a hundredth of a range that has ends rounded up to 1, 2 or 5 times a power of ten, so its steps add up to whole numbers (0 to 1 steps by 0.01, 0 to 360 by 5), and 1 in a range that has none. A step that is not above zero is an error when the input is built.
    #[props(some, default)]
    pub step: Option<f32>,
    /// A unit shown right after the number in the same text, `1280 px`: typed with the number or left off, and heard with it. Empty (the default) shows none.
    #[props(into, default)]
    pub unit: Reactive<String>,
    /// `None` shows the number with up to three decimals and no trailing zeros, its decimals after the language's separator: the catalog's `decimal_separator`, which an application's catalog sets for a language as `telar_components.decimal_separator`.
    #[props(some, default)]
    pub format: Option<Format>,
    /// `None` accepts any finite decimal number, its decimals after the language's separator or after a point.
    #[props(some, default)]
    pub parse: Option<Parse>,
    /// Where the buttons that step it are drawn: both sides by default.
    #[props(default)]
    pub buttons: NumberButtons,
    /// What the button that steps down shows. `None` (the default) is the `Dash` mark.
    #[props(some, into, default)]
    pub decrement_icon: Option<IconContent>,
    /// What the button that steps up shows. `None` (the default) is the `Plus` mark.
    #[props(some, into, default)]
    pub increment_icon: Option<IconContent>,
    /// What sits in the frame before the number, inside the buttons drawn there: a mark or an `icon` saying what the number is.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the number, inside the buttons drawn there: a mark or an `icon`.
    #[props(default)]
    pub trailing: Children,
    /// What the input's color says: a named tone, or a color of the caller's (`tone:$theme.brand`), which its caret and selection are drawn in. The number keeps the ink of the region around it. Without one the caret takes the text's own color and the selection the theme's `selection` band, as static text's does.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// Whether the input is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, stepping, pointer or assistive press, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the new value whenever it changes, however it was changed.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(f32)>>,
    /// Amends the paint of the frame, the input's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Receives the id the number is typed into holds in the tab order, once the input exists, and is emptied when it goes.
    #[props(some, into, default)]
    pub track_focus_id: Option<RwSignal<Option<FocusId>>>,
}

/// Any finite decimal number, its decimals after `separator` or after a point, which a number pad types whatever the language.
fn decimal(text: &str, separator: &str) -> Option<f32> {
    text.trim()
        .replacen(separator, ".", 1)
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite())
}

/// `span` rounded up to 1, 2 or 5 times a power of ten.
fn round_step(span: f32) -> f32 {
    let power = 10f32.powf(span.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * power)
        .find(|step| *step >= span * (1.0 - f32::EPSILON))
        .unwrap_or(10.0 * power)
}

/// The step of a number input whose call names none: a hundredth of a range with ends rounded up to 1, 2 or 5 times a power of ten, else 1.
fn worked_out_step(min: f32, max: f32) -> f32 {
    match min.is_finite() && max.is_finite() && max > min {
        true => round_step((max - min) / 100.0),
        false => 1.0,
    }
}

/// The number as the input shows it: formatted, and its unit after it.
fn written(format: &Format, value: f32, unit: &str) -> String {
    match unit.is_empty() {
        true => format(value),
        false => format!("{} {unit}", format(value)),
    }
}

/// Which way a drag on the input is going.
#[derive(Clone, Copy, PartialEq)]
enum Axis {
    Across,
    Up,
}

/// A drag on the input under way: the number it measures from, the last it put, which way it goes, and where on the pointer's path its measuring began.
#[derive(Clone, Copy)]
struct Dragged {
    base: f32,
    last: f32,
    axis: Option<Axis>,
    from: (f32, f32),
}

/// A button the number steps by, built as a part of the input ([`ControlPartContext`]): a shortcut for the pointer and no Tab stop, which a reader finds by `name`.
fn step_button(
    picture: IconContent,
    name: &'static str,
    press: Rc<dyn Fn()>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let built = Children::one(move || {
        let press = Rc::clone(&press);
        crate::button(
            ButtonProps::props()
                .label(Reactive::of(move || strings::text(name)))
                .icon(picture.clone())
                .size(ControlSize::Small)
                .variant(Variant::Ghost)
                .tone(Tone::Ink)
                .on_press(move |_| press())
                .build(),
        )
    })
    .build_with_membership(ControlPartContext)?;
    Ok(built.into_iter().next().expect("a button builds one item"))
}

/// What one slot of the input holds: the caller's `own` and the step `buttons`, the buttons at the frame's edge, those side by side `gap` apart.
fn slot(
    own: Children,
    buttons: Vec<Rc<dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>>>,
    outer_first: bool,
    gap: f32,
) -> Children {
    if buttons.is_empty() {
        return own;
    }
    Children::new(move || {
        let built: Vec<Box<dyn LayoutItem>> = buttons
            .iter()
            .map(|build| build())
            .collect::<Result<_, _>>()?;
        let pair = Container::new(
            LayoutStyle::row().align(telar::AlignItems::CENTER).gap(gap),
            built,
        )?;
        let pair = box_item(pair);
        let mut own = own.build()?;
        match outer_first {
            true => own.insert(0, pair),
            false => own.push(pair),
        }
        Ok(own)
    })
}

if let Some(step) = props.step {
    shared::positive_step("number_input", step)?;
}
let (min, max) = shared::ordered(
    "number_input",
    props.min.unwrap_or(f32::NEG_INFINITY),
    props.max.unwrap_or(f32::INFINITY),
)?;
let size = props.size;
let label_note: RwSignal<Option<telar::NodeId>> = signal(None);
let transaction = props.transaction.clone().unwrap_or_else(|| {
    Transaction::new(
        props
            .value
            .unwrap_or_else(|| signal(0.0_f32.clamp(min, max)).into()),
    )
});
let format: Format = props
    .format
    .clone()
    .unwrap_or_else(|| Rc::new(shared::plain_number));
let parse: Parse = props.parse.clone().unwrap_or_else(|| {
    Rc::new(|text| decimal(text, &strings::text(strings::DECIMAL_SEPARATOR)))
});
let unit = props.unit.clone();
let step = props.step.unwrap_or_else(|| worked_out_step(min, max));
let kind = match (min < 0.0, min.fract() == 0.0 && step.fract() == 0.0) {
    (true, _) => TextKind::Number,
    (false, true) => TextKind::Digits,
    (false, false) => TextKind::Decimal,
};
let member = FieldMember::find();
{
    let value = transaction.target().clone();
    member.holds(move || value.get());
}
let disabled = member.disabled(props.disabled.clone());
let invalid = member.invalid();
let described = member.description();
let required = member.required();
member.prefers_width(move || NumberInputTokens::current().width(size));
let has_caption = !props.label_hidden;
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};
let preferred = || Reactive::of(move || NumberInputTokens::current().width(size));
let caption_width = (!member.in_field() && has_caption).then(preferred);
let frame_width = (!member.in_field() && !has_caption).then(preferred);
let caption_mark = member.caption_mark();
let line: RwSignal<Option<FocusId>> = props.track_focus_id.unwrap_or_else(|| signal(None));
let shown = {
    let (format, unit) = (format.clone(), unit.clone());
    move |now: f32| written(&format, now, &unit.get())
};
let draft = signal(shown(transaction.target().peek()));
let on_change = props.on_change.clone();
let set: Rc<dyn Fn(f32)> = Rc::new(move |next: f32| {
    let before = transaction.target().peek();
    write_through(transaction, next.clamp(min, max));
    if transaction.target().peek() != before
        && let Some(on_change) = &on_change
    {
        on_change.run(transaction.target().peek());
    }
});
let show = {
    let shown = shown.clone();
    move || draft.set(shown(transaction.target().peek()))
};
let read = {
    let (parse, unit) = (parse.clone(), unit.clone());
    move |typed: &str| {
        let unit = unit.get();
        let typed = typed.trim();
        let number = match unit.is_empty() {
            true => typed,
            false => typed.strip_suffix(unit.as_str()).unwrap_or(typed),
        };
        parse(number)
    }
};
let commit_draft: Rc<dyn Fn()> = {
    let (read, set, show) = (read.clone(), Rc::clone(&set), show.clone());
    Rc::new(move || {
        if let Some(typed) = read(&draft.peek()) {
            set(typed);
        }
        show();
    })
};
let enter = {
    let (commit_draft, form) = (Rc::clone(&commit_draft), use_membership::<FormContext>());
    move || {
        commit_draft();
        if let Some(form) = &form {
            form.submit();
        }
    }
};
let step_by: Rc<dyn Fn(f32) -> bool> = {
    let (commit_draft, set, show) = (Rc::clone(&commit_draft), Rc::clone(&set), show.clone());
    Rc::new(move |steps: f32| {
        commit_draft();
        let before = transaction.target().peek();
        set(shared::landed(before + steps * step, before, step));
        show();
        transaction.target().peek() != before
    })
};
let go_to: Rc<dyn Fn(f32)> = {
    let (set, show) = (Rc::clone(&set), show.clone());
    Rc::new(move |end: f32| {
        if end.is_finite() {
            set(end);
            show();
        }
    })
};
{
    let shown = shown.clone();
    effect(move || {
        let now = transaction.target().get();
        let typing = line.get().is_some_and(telar::focus::is_focused);
        if !typing {
            draft.set(shown(now));
        }
    });
}
{
    let commit_draft = Rc::clone(&commit_draft);
    let had = Cell::new(false);
    effect(move || {
        let has = line.get().is_some_and(telar::focus::is_focused);
        if had.replace(has) && !has {
            commit_draft();
        }
    });
}
let keys = {
    let (step_by, go_to) = (Rc::clone(&step_by), Rc::clone(&go_to));
    move |key: &Key, modifiers: ModifiersState| match key {
        _ if shared::walk_chord(key, modifiers) => false,
        Key::Named(NamedKey::ArrowUp) => step_by(1.0) || true,
        Key::Named(NamedKey::ArrowDown) => step_by(-1.0) || true,
        Key::Named(NamedKey::PageUp) => step_by(PAGE) || true,
        Key::Named(NamedKey::PageDown) => step_by(-PAGE) || true,
        Key::Named(NamedKey::Home) if min.is_finite() => {
            go_to(min);
            true
        }
        Key::Named(NamedKey::End) if max.is_finite() => {
            go_to(max);
            true
        }
        _ => false,
    }
};
let reading = {
    let shown = shown.clone();
    let unit = unit.clone();
    move || {
        let now = transaction.target().get();
        NumericValue::new(f64::from(min)..=f64::from(max), f64::from(now))
            .ok()
            .map(|reading| telar::Value::Number {
                reading,
                text: (!unit.get().is_empty()).then(|| shown(now).into()),
            })
    }
};
let stepped = {
    let step_by = Rc::clone(&step_by);
    move |direction: Step| match direction {
        Step::Increment => step_by(1.0),
        Step::Decrement => step_by(-1.0),
    }
};
let assigned = {
    let (set, show) = (Rc::clone(&set), show.clone());
    move |assigned: &telar::Value| {
        assigned.reading().is_some_and(|reading| {
            set(reading.now() as f32);
            show();
            true
        })
    }
};
let scrub = {
    let (set, show) = (Rc::clone(&set), show.clone());
    let dragged = Rc::new(Cell::new(None::<Dragged>));
    let opened = Rc::new(Cell::new(false));
    move |event: Scrub| match event {
        Scrub::Moved {
            across,
            up,
            modifiers,
        } => {
            if !transaction.is_open() && transaction.begin().is_ok() {
                opened.set(true);
            }
            let mut held = dragged.get().unwrap_or(Dragged {
                base: transaction.target().peek(),
                last: transaction.target().peek(),
                axis: None,
                from: (0.0, 0.0),
            });
            let (dx, dy) = (across - held.from.0, up - held.from.1);
            match held.axis {
                None => {
                    held.axis = Some(match dy.abs() > dx.abs() {
                        true => Axis::Up,
                        false => Axis::Across,
                    });
                }
                Some(axis) => {
                    let (along, other) = match axis {
                        Axis::Up => (dy.abs(), dx.abs()),
                        Axis::Across => (dx.abs(), dy.abs()),
                    };
                    if other > along + AXIS_SWITCH {
                        held = Dragged {
                            base: held.last,
                            last: held.last,
                            axis: Some(match axis {
                                Axis::Up => Axis::Across,
                                Axis::Across => Axis::Up,
                            }),
                            from: (across, up),
                        };
                        dragged.set(Some(held));
                        return;
                    }
                }
            }
            let travel = match held.axis {
                Some(Axis::Up) => dy,
                _ => dx,
            };
            let delta = (travel / PIXELS_PER_STEP).trunc() * step * step_factor(modifiers);
            let next =
                shared::landed(held.base + delta, held.base, step * step_factor(modifiers))
                    .clamp(min, max);
            held.last = next;
            dragged.set(Some(held));
            set(next);
            show();
        }
        Scrub::Ended => {
            dragged.set(None);
            if opened.replace(false) {
                let _ = transaction.commit();
            }
        }
    }
};
let press = |steps: f32| -> Rc<dyn Fn()> {
    let step_by = Rc::clone(&step_by);
    Rc::new(move || {
        step_by(steps);
    })
};
let down = props
    .decrement_icon
    .clone()
    .unwrap_or(IconContent::Mark(Mark::Dash));
let up = props
    .increment_icon
    .clone()
    .unwrap_or(IconContent::Mark(Mark::Plus));
type Build = Rc<dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>>;
let minus: Build = {
    let (down, press) = (down.clone(), press(-1.0));
    Rc::new(move || step_button(down.clone(), strings::DECREASE, Rc::clone(&press)))
};
let plus: Build = {
    let (up, press) = (up.clone(), press(1.0));
    Rc::new(move || step_button(up.clone(), strings::INCREASE, Rc::clone(&press)))
};
let gap = shared::gap_xs(size);
let (leading, trailing) = match props.buttons {
    NumberButtons::Sides => (
        slot(props.leading.clone(), vec![minus], true, gap),
        slot(props.trailing.clone(), vec![plus], false, gap),
    ),
    NumberButtons::Start => (
        slot(props.leading.clone(), vec![minus, plus], true, gap),
        props.trailing.clone(),
    ),
    NumberButtons::End => (
        props.leading.clone(),
        slot(props.trailing.clone(), vec![minus, plus], false, gap),
    ),
    NumberButtons::None => (props.leading.clone(), props.trailing.clone()),
};
let (leading, trailing) = (FieldMember::slot(&leading), FieldMember::slot(&trailing));
let align = match props.buttons {
    NumberButtons::Sides => TextAlign::Center,
    NumberButtons::Start => TextAlign::End,
    NumberButtons::End | NumberButtons::None => TextAlign::Start,
};
let name = {
    let label = props.label.clone();
    move || label.get()
};

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) track_note_id:label_note required:caption_mark preferred_width:caption_width focus:line
    input_frame size:size leading:(leading.clone()) trailing:(trailing.clone()) focus:line
            disabled:(disabled()) invalid:(invalid()) preferred_width:frame_width style:props.style
        input value:draft placeholder:"" a11y_label:(name()) font_size:(size.text_scale())em text_align:(align) track_focus_id:line
                text_kind:kind
                accent:(shared::toned(props.tone.as_ref()))
                height:(shared::control_height(size)) grow:1 min_width:0
                on_submit:(|| enter()) on_cancel:(|| show())
                on_key:(|key, modifiers| keys(key, modifiers)) consumes_keys:paging
                role:spinbutton valued:(reading()) on_step:(|direction| stepped(direction)) on_assign:(|value| assigned(value))
                on_scrub:(|event| scrub(event))
                described:(described()) described_by:(label_note.get()) invalid:(invalid()) required:(required())
