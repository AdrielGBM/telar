[logic]
use std::rc::Rc;

use crate::controls::control_label::control_label::{ControlLabelProps, control_label};
use crate::controls::radio_group::radio_group::RadioGroupContext;
use crate::forms::control_card::context::ControlCardContext;
use crate::forms::field::context::said_together;
use crate::layout::control_part::control_part::PartMember;
use crate::shared;
use telar::{ControlSize, Tone, use_membership};

/// A radio's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the radio paints. The ring and its dot are round at whatever size they are laid out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct RadioTokens {
    /// Diameter of the ring at the regular size, scaled with the radio's own. `None` is [`metrics::icon_size`](crate::metrics::icon_size).
    #[token(or = shared::icon_size, scaled)]
    pub size: Option<f32>,
    /// Width of the ring. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub border_width: Option<f32>,
}

/// The side of the dot in a ring of side `side`: inset from the ring by the gap between the parts of a control, as a checkbox's mark is inside its box.
fn dot_side(side: f32, size: ControlSize) -> f32 {
    (side - shared::gap_sm(size) * 2.0).max(0.0)
}

fn ring_frame(tone: &Tone, ink: Color, chosen: bool, disabled: bool, invalid: bool) -> Color {
    match (chosen, disabled, invalid) {
        (_, true, _) => shared::muted(),
        (true, false, _) => tone.color(ink),
        (false, false, true) => shared::error_ink(),
        (false, false, false) => shared::control_border(),
    }
}

fn dot_fill(tone: &Tone, ink: Color, chosen: bool, disabled: bool) -> Color {
    match (chosen, disabled) {
        (true, false) => tone.color(ink),
        (true, true) => shared::muted(),
        (false, _) => Color::TRANSPARENT,
    }
}

/// One choice of a [`radio_group`](crate::radio_group): a ring and the words that name it, standing for `value`, its dot filled while the group holds that value. Built outside a group of its value's type, it keeps its own state, chosen once pressed.
///
/// The ring and its words are one control, so a press on the label or on the description under it chooses it too, and the focus ring goes round all of them. With `label_hidden` the ring is drawn alone, the label still its name and the description still what describes it. Drawn in the group's size and tone; while not chosen and the group is invalid, its ring is drawn in the danger tone.
///
/// Inside a [`control_card`](crate::control_card), the card is its frame: the card takes its presses and draws its focus ring, and the card's description describes it after the radio's own.
pub struct Props<T: Clone + PartialEq + 'static> {
    /// The value the radio stands for, which the group holds while it is chosen.
    pub value: T,
    /// What the radio is called: the words drawn beside the ring, and its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the label undrawn while it stays the name a reader hears, for a radio whose meaning the place around it already shows. The ring alone is then the visible control, its pointer target grown to the smallest one. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// What the radio says of its choice: drawn under the label in the quieter ink of a caption, wrapping in the room the row leaves it, and what a reader hears it described by, before what a [`control_card`](crate::control_card) around it says. While the label is hidden it is not drawn and still heard. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Whether it cannot be chosen now, besides while its group cannot: it takes no press, the arrows pass over it, it is announced as disabled, and it draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of the ring — the radio's **principal surface** — chosen and not. See [`telar::amend_surface`] for when a theme token or [`RadioTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let group = use_membership::<RadioGroupContext<T>>();
let card = use_membership::<ControlCardContext>();
let size = group
    .as_ref()
    .map_or(ControlSize::default(), |group| group.0.size);
let tone = group
    .as_ref()
    .map(|group| group.0.tone.clone())
    .unwrap_or_default();
let own = signal(false);
let chosen: Rc<dyn Fn() -> bool> = match &group {
    Some(group) => {
        let (group, value) = (group.clone(), props.value.clone());
        Rc::new(move || group.chosen(&value))
    }
    None => Rc::new(move || own.get()),
};
let press = {
    let (group, value) = (group.clone(), props.value.clone());
    move || match &group {
        Some(group) => group.choose(value.clone()),
        None => own.set(true),
    }
};
let disabled: Rc<dyn Fn() -> bool> = {
    let (own, group) = (props.disabled.clone(), group.clone());
    Rc::new(move || own.get() || group.as_ref().is_some_and(|group| (group.0.disabled)()))
};
let invalid = {
    let group = group.clone();
    move || group.as_ref().is_some_and(|group| (group.0.invalid)())
};
let tokens = memo(RadioTokens::current);
if let Some(card) = &card {
    let (chosen, disabled) = (Rc::clone(&chosen), Rc::clone(&disabled));
    card.holds(move || chosen(), move || disabled(), tone.clone());
    if !props.label_hidden {
        card.label_starts_at(move || tokens.get().size(size) + shared::gap_md(size));
    }
}
let described = {
    let (description, card) = (props.description.clone(), card.clone());
    move || {
        said_together([
            description.get(),
            card.as_ref().and_then(ControlCardContext::description),
        ])
    }
};
let held = card
    .as_ref()
    .map_or_else(|| signal(None), ControlCardContext::focus);
let part = PartMember::find();
// A toolbar's own cursor walks the radios, which chooses none it passes, so the group keeps no keys there.
let walked = part.axis().is_some();
let roving = group
    .as_ref()
    .filter(|_| !walked)
    .map(|group| group.join(held, &props.value));
let reach = match roving.is_some() {
    true => None,
    false => {
        let disabled = Rc::clone(&disabled);
        part.reached_by(held, move || !disabled())
    }
};
let carded = card.is_some();
let is_chosen = Rc::clone(&chosen);
let is_chosen = move || is_chosen();
let unavailable = Rc::clone(&disabled);
let unavailable = move || unavailable();

[view]
// Named by the label itself rather than by the text it draws, so a hidden label still names it.
col font_size:(size.text_scale())em color:(if unavailable() { shared::muted() } else { $text.ink })
        role:radio toggled:(is_chosen()) disabled:(unavailable()) a11y_label:$props.label on_press:(move |_| { part.pressed(); press() })
        described:(described()) roving:(roving.clone()) reached_by:reach ringed_by_frame:(carded) track_focus_id:held
    control_label label:props.label label_hidden:props.label_hidden description:props.description size:size
        row width:($tokens.size(size)) height:($tokens.size(size)) align:center justify:center
                fill:(shared::surface()) stroke:(ring_frame(&tone.get(), $text.ink, is_chosen(), unavailable(), invalid()))
                stroke_width:($tokens.border_width()) radius:($tokens.size(size) / 2.0) surface:props.style
            box width:(dot_side($tokens.size(size), size)) height:(dot_side($tokens.size(size), size))
                    radius:(dot_side($tokens.size(size), size) / 2.0) fill:(dot_fill(&tone.get(), $text.ink, is_chosen(), unavailable()))
