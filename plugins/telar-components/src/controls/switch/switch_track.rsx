[logic]
use crate::SwitchTokens;
use crate::layout::framed::framed::concentric;
use crate::shared::{self, Wash};
use telar::{Color, ControlSize, Handler, NodeId, Rect, RectStyle, use_direction_at};

/// The lengths a switch is drawn from: the knob's diameter, the space round it inside the track, and how tall the track stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SwitchSize {
    pub knob: f32,
    pub inset: f32,
    pub height: f32,
}

impl SwitchSize {
    /// What a standalone switch of `size` is drawn from: the knob and inset its [`SwitchTokens`] name.
    pub(crate) fn control(size: ControlSize) -> Self {
        let tokens = SwitchTokens::current();
        Self::around(tokens.knob(size), tokens.inset(size), size)
    }

    /// A switch at the end of a row of `size`: as tall as the tick column's icon, so a switch row stands as tall as a ticked one, with the knob taking what the inset leaves.
    pub(crate) fn row(size: ControlSize) -> Self {
        let inset = SwitchTokens::current().inset(size);
        let knob = (shared::icon_size(size) - inset * 2.0).max(0.0);
        Self::around(knob, inset, size)
    }

    fn around(knob: f32, inset: f32, size: ControlSize) -> Self {
        Self {
            knob,
            inset,
            height: shared::mark_height(knob + inset * 2.0, size),
        }
    }
}

/// The drawing of a switch, shared by [`switch`](crate::switch) and a menu row's switch: a pill track whose knob sits at the start while `on` reads false and at the end while it reads true.
pub(crate) struct Props {
    /// Whether the switch is on.
    #[props(into)]
    pub on: Reactive<bool>,
    /// What the track fills with while on.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// Whether it is drawn as unavailable.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Whether its frame says that what it holds is refused.
    #[props(into, default)]
    pub invalid: Reactive<bool>,
    /// The lengths it is drawn from.
    #[props(into)]
    pub measures: Reactive<SwitchSize>,
    /// Amends the paint of the track.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let (on, tone, disabled, invalid) = (props.on, props.tone, props.disabled, props.invalid);
let tokens = memo(SwitchTokens::current);
let node = signal(None::<NodeId>);
let fill = move || match (on.get(), disabled.get()) {
    (true, false) => tone.get().color(use_theme_tokens().ink()),
    (true, true) => Wash::Held.tint(shared::muted()),
    (false, _) => shared::pressed_wash(),
};
// An off track is framed, since a wash alone does not tell it from the surface it sits on.
let frame = move || match (on.get(), disabled.get(), invalid.get()) {
    (true, _, _) => None,
    (false, true, _) => Some(shared::muted()),
    (false, false, true) => Some(shared::error_ink()),
    (false, false, false) => Some(shared::control_border()),
};
let travel = move || {
    let knob = props.measures.get().knob;
    match (
        on.get(),
        node.get()
            .is_some_and(|node| use_direction_at(node).is_rtl()),
    ) {
        (false, _) => 0.0,
        (true, false) => knob,
        (true, true) => -knob,
    }
};
let track_radius = move || {
    let SwitchSize { knob, inset, .. } = props.measures.get();
    tokens.get().radius.unwrap_or(knob / 2.0 + inset)
};
let knob_radius = move || {
    let SwitchSize { knob, inset, .. } = props.measures.get();
    tokens
        .get()
        .radius
        .map_or(knob / 2.0, |radius| concentric(radius, inset))
};

[view]
row shrink:0 align:center pad:($props.measures.inset)
        width:($props.measures.knob * 2.0 + $props.measures.inset * 2.0) height:$props.measures.height
        fill:(fill()) stroke:(frame()) stroke_width:(shared::border_width_strong()) surface:props.style
        radius:(track_radius())
    box track_node_id:node width:($props.measures.knob) height:($props.measures.knob.min($props.measures.height)) translate_x:(travel())
            fill:(shared::thumb_on(fill().over(shared::surface())))
            radius:(knob_radius())
