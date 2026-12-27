[logic]
use std::rc::Rc;

use crate::LabelPlacement;
use crate::controls::control_label::control_label::{ControlLabelProps, control_label};
use crate::forms::control_card::context::ControlCardContext;
use crate::forms::field::context::said_together;
use crate::layout::control_part::control_part::PartMember;
use crate::layout::framed::framed::concentric;
use crate::shared::field_member::FieldMember;
use crate::shared::{self, Wash};
use telar::{
    AlignItems, Binding, Border, BorderRadius, ControlSize, Handler, LayoutError, RectStyle,
    StyledContainer, amend_surface, box_transform, children, use_direction_at, use_membership,
};

/// A switch's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every length is at the regular size and scaled with the switch's own, and every field left `None` follows the role named beside it, read when the switch paints. The track is sized from the knob: two knobs and an inset each side long, one knob and an inset each side tall, so the knob travels one diameter.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct SwitchTokens {
    /// Diameter of the knob. `None` is [`metrics::icon_size`](crate::metrics::icon_size).
    #[token(or = shared::icon_size, scaled)]
    pub knob: Option<f32>,
    /// Space between the knob and the track's edge. `None` is [`metrics::gap_xs`](crate::metrics::gap_xs).
    #[token(or = shared::gap_xs, scaled)]
    pub inset: Option<f32>,
    /// Corner radius of the track; the knob's follows it, less the inset. `None` is a pill.
    pub radius: Option<f32>,
}

impl SwitchTokens {
    /// The track's corner for a track laid out at `rect`.
    pub fn track_radius(&self, rect: telar::Rect) -> BorderRadius {
        self.radius
            .map_or_else(|| shared::pill(rect), BorderRadius::all)
    }

    /// The knob's corner for a knob laid out at `rect`, `inset` inside its track: concentric with the track's.
    pub fn knob_radius(&self, rect: telar::Rect, inset: f32) -> BorderRadius {
        self.radius.map_or_else(
            || shared::pill(rect),
            |radius| BorderRadius::all(concentric(radius, inset)),
        )
    }
}

/// The two lengths a switch is drawn from: the knob's diameter and the space round it inside the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SwitchSize {
    pub knob: f32,
    pub inset: f32,
}

impl SwitchSize {
    /// What a standalone switch of `size` is drawn from: the knob and inset its [`SwitchTokens`] name.
    pub(crate) fn control(size: ControlSize) -> Self {
        let tokens = SwitchTokens::current();
        Self {
            knob: tokens.knob(size),
            inset: tokens.inset(size),
        }
    }

    /// A switch at the end of a row of `size`: as tall as the tick column's icon, so a switch row stands as tall as a ticked one, with the knob taking what the inset leaves.
    pub(crate) fn row(size: ControlSize) -> Self {
        let inset = SwitchTokens::current().inset(size);
        Self {
            knob: (shared::icon_size(size) - inset * 2.0).max(0.0),
            inset,
        }
    }
}

fn knob_box(SwitchSize { knob, .. }: SwitchSize) -> LayoutStyle {
    LayoutStyle::new().width(knob).height(knob)
}

fn track_box(SwitchSize { knob, inset }: SwitchSize) -> LayoutStyle {
    LayoutStyle::row()
        .shrink(0.0)
        .width(knob * 2.0 + inset * 2.0)
        .height(knob + inset * 2.0)
        .pad(inset)
        .align(AlignItems::CENTER)
}

/// What a track is painted in: the tone it fills with while on, and whether it is disabled or invalid, each read as it changes.
#[derive(Clone)]
pub(crate) struct TrackInk {
    pub tone: Reactive<Tone>,
    pub disabled: Rc<dyn Fn() -> bool>,
    pub invalid: Rc<dyn Fn() -> bool>,
}

impl TrackInk {
    /// A track in the accent, never disabled nor invalid: a menu row's switch, whose row says the rest.
    pub(crate) fn plain() -> Self {
        Self {
            tone: Reactive::default(),
            disabled: Rc::new(|| false),
            invalid: Rc::new(|| false),
        }
    }

    /// The track's fill: its tone while on, the theme's muted as a wash while on and disabled, else the strongest of the theme's washes.
    fn fill(&self, on: bool) -> Color {
        match (on, (self.disabled)()) {
            (true, false) => self.tone.get().color(telar::use_theme_tokens().ink()),
            (true, true) => Wash::Held.tint(shared::muted()),
            (false, _) => shared::pressed_wash(),
        }
    }

    /// The frame of an off track, since a wash alone does not tell it from the surface it sits on: muted while disabled, the danger ink while invalid, else the theme's `control_border`. An on track has none.
    fn frame(&self, on: bool) -> Option<Color> {
        match (on, (self.disabled)(), (self.invalid)()) {
            (true, _, _) => None,
            (false, true, _) => Some(shared::muted()),
            (false, false, true) => Some(shared::error_ink()),
            (false, false, false) => Some(shared::control_border()),
        }
    }
}

fn track_style(on: bool, ink: &TrackInk, radius: BorderRadius) -> RectStyle {
    let rest = RectStyle::default()
        .with_fill(ink.fill(on))
        .with_radius(radius);
    match ink.frame(on) {
        Some(frame) => rest.with_border(Border::uniform(frame, shared::border_width_strong())),
        None => rest,
    }
}

/// The drawing of a switch, shared by [`switch`] and a menu row's switch: a pill track whose knob sits at the start while `on` reads false and at the end while it reads true, painted as `ink` says.
pub(crate) fn switch_track(
    on: impl Fn() -> bool + Clone + 'static,
    ink: TrackInk,
    style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    size: impl Fn() -> SwitchSize + Copy + 'static,
) -> Result<StyledContainer, LayoutError> {
    let knob_on = on.clone();
    let knob_ink = ink.clone();
    let travel_on = on.clone();
    let knob = StyledContainer::new(
        knob_box(size()),
        move |r| {
            let track = knob_ink.fill(knob_on()).over(shared::surface());
            RectStyle::default()
                .with_fill(shared::thumb_on(track))
                .with_radius(SwitchTokens::current().knob_radius(r, size().inset))
        },
        vec![],
    )?;
    let node = knob.layout_node();
    let knob = knob
        .styled_by(move || knob_box(size()))
        .transform(move |r| {
            let travel = match (travel_on(), use_direction_at(node).is_rtl()) {
                (false, _) => 0.0,
                (true, false) => size().knob,
                (true, true) => -size().knob,
            };
            box_transform(r, 0.0, 1.0, 1.0, travel, 0.0)
        });

    Ok(StyledContainer::new(
        track_box(size()),
        move |r| {
            let rest = track_style(on(), &ink, SwitchTokens::current().track_radius(r));
            amend_surface(rest, r, &style)
        },
        children![knob],
    )?
    .styled_by(move || track_box(size())))
}

/// A track and the words that name it, which a press on either turns on or off: by pointer, by Space or Enter, or by a reader. For a setting that applies at once, where a checkbox is one confirmed with a button.
///
/// Off, the knob sits at the track's start on the theme's wash, framed in the control frame; on, it sits at the end and the track fills in its tone.
///
/// The track and its words are one control, so a press on the label or on the description under it flips it too, and the focus ring goes round all of them. With `label_hidden` the track is drawn alone, the label still its name and the description still what describes it.
///
/// Inside a [`field`](crate::field), it is described by its own description, then the field's description and error, announced invalid while there is an error and required while the field is, with the required mark after its label unless the label is hidden, and its track's frame is drawn in the danger tone while off and invalid; the field's texts line up with its label. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
///
/// In the `action` of a list's or a tree's row it is a cell of the grid the rows make, reached with the grid's arrows rather than Tab and flipped by its Enter or Space ([`PartMember`](crate::PartMember)).
#[props(former(checked = selected, color = tone))]
pub struct Props {
    /// What the switch is called: the words drawn beside the track, and its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Leaves the label undrawn while it stays the name a reader hears, for a control whose meaning the place around it already shows. The track alone is then the visible control, its pointer target grown to the smallest one. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// Where the label stands as a caption, muted and at a caption's share of the text as a [`text_input`](crate::text_input)'s is: above the track or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), it takes the width of the group's widest such caption, so the track stands in one column with the other controls, and a description goes under the track. `None` (the default) draws the label after the track as the words of the control.
    #[props(some, default)]
    pub label_placement: Option<LabelPlacement>,
    /// What the switch says of its setting: drawn under the label, or under the track where the label is a caption, in the quieter ink of a caption, wrapping in the room the row leaves it, and what a reader hears it described by, before what a [`control_card`](crate::control_card) or a [`field`](crate::field) around it says. While the label is hidden it is not drawn and still heard. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Binds the switch to this state, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a press flips: its knob at the end and its track filled while on. `None` (the default) is a switch that keeps its own state, starting off.
    #[props(some, into, default)]
    pub selected: Option<Binding<bool>>,
    /// What the track's color says while on: a named tone, or a color of the caller's (`tone:$theme.brand`, `tone:#ff8800`), from which the knob's color is worked out.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the switch is drawn: its knob, track and label, and the control height its row stands at, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the switch is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no pointer, key or assistive press, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the new state on every toggle.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
    /// Amends the paint of the track — the switch's **principal surface** — on and off. See [`telar::amend_surface`] for when a theme token or [`SwitchTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let selected: Binding<bool> = props
    .selected
    .clone()
    .unwrap_or_else(|| signal(false).into());
let member = FieldMember::find();
{
    let selected = selected.clone();
    member.holds(move || selected.get());
}
let has_caption = !props.label_hidden && props.label_placement.is_some();
let placement = props.label_placement.unwrap_or_default();
let label_follows = !props.label_hidden && !has_caption;
let caption_mark = member.caption_mark();
let disabled: Rc<dyn Fn() -> bool> = Rc::new(member.disabled(props.disabled.clone()));
let invalid: Rc<dyn Fn() -> bool> = Rc::new(member.invalid());
let card = use_membership::<ControlCardContext>();
let described = {
    let (own, field, card) = (
        props.description.clone(),
        member.description(),
        card.clone(),
    );
    move || {
        said_together([
            own.get(),
            card.as_ref().and_then(ControlCardContext::description),
            field(),
        ])
    }
};
let required = member.required();
let unavailable = Rc::clone(&disabled);
let unavailable = move || unavailable();
let wrong = Rc::clone(&invalid);
let wrong = move || wrong();
if let Some(card) = &card {
    let (on, off) = (selected.clone(), Rc::clone(&disabled));
    card.holds(move || on.get(), move || off(), props.tone.clone());
    if label_follows {
        card.label_starts_at(move || {
            let SwitchSize { knob, inset } = SwitchSize::control(size);
            knob * 2.0 + inset * 2.0 + shared::gap_md(size)
        });
    }
}
let held = card
    .as_ref()
    .map_or_else(|| signal(None), ControlCardContext::focus);
let carded = card.is_some();
let part = PartMember::find();
let reach = part.reached_by(held, {
    let disabled = Rc::clone(&disabled);
    move || !disabled()
});
if label_follows {
    member.label_starts_at(move || {
        let SwitchSize { knob, inset } = SwitchSize::control(size);
        knob * 2.0 + inset * 2.0 + shared::gap_md(size)
    });
}
let track = {
    let (selected, style) = (selected.clone(), props.style.clone());
    let ink = TrackInk {
        tone: props.tone.clone(),
        disabled,
        invalid,
    };
    Children::one(move || {
        let selected = selected.clone();
        let track = switch_track(
            move || selected.get(),
            ink.clone(),
            style.clone(),
            move || SwitchSize::control(size),
        )?;
        Ok(box_item(track))
    })
};
let press = {
    let (selected, on_toggle) = (selected.clone(), props.on_toggle.clone());
    move || {
        part.pressed();
        shared::flip(&selected, on_toggle.as_ref());
    }
};

[view]
if has_caption
    captioned size:size label:props.label placement:placement required:caption_mark focus:held activates
        row
            view control
else
    view control

[view "control"]
// Named by the label itself rather than by the text it draws, so a hidden label still names it.
col font_size:(size.text_scale())em color:(if unavailable() { shared::muted() } else { $text.ink })
        role:switch toggled:(selected.get()) disabled:(unavailable()) a11y_label:$props.label on_press:(move |_| press())
        described:(described()) invalid:(wrong()) required:(required()) ringed_by_frame:(carded) track_focus_id:held reached_by:reach
    control_label label:props.label label_hidden:props.label_hidden captioned:has_caption required:(required())
            description:props.description size:size children:track
