[logic]
use crate::shared;
use telar::focus::FocusId;
use telar::{Paint, Rect, RectStyle};

/// The box round a card pressed as a whole, a [`card`](crate::card) handed `to` or `on_press`, a [`notice`](crate::notice) handed `on_press` or a [`control_card`](crate::control_card): a press anywhere on it that nothing inside it takes is a press on the one control the card is, it draws that control's focus ring round itself, and it writes whether the pointer rests on it, which the card's paint lays the hover wash by ([`washed`]).
pub(crate) struct Props {
    /// The id the card's control holds focus by, which the press is passed to and whose focus the box rings.
    pub focus: RwSignal<Option<FocusId>>,
    /// Written true while the pointer rests on the box, false once it leaves.
    pub hovered: RwSignal<bool>,
    /// Whether the control is unavailable now, so the box takes no press either.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Corner radius of the card before the caller's amendment, which the ring follows.
    pub radius: Reactive<f32>,
    /// The caller's amendment of the card's paint, whose corner the ring follows.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The card.
    #[props(default)]
    pub children: Children,
}

/// `rest`, a card's paint, with the hover wash laid over its fill while `lit`: the pointer rests on a card pressed as a whole that is available.
pub(crate) fn washed(rest: RectStyle, lit: bool) -> RectStyle {
    if !lit {
        return rest;
    }
    let wash = shared::hover_wash();
    let fill = match rest.fill.clone() {
        Some(Paint::Solid(fill)) => Paint::Solid(wash.over(fill)),
        Some(gradient) => gradient,
        None => Paint::Solid(wash),
    };
    rest.with_fill(fill)
}

let focus = props.focus;
let hovered = props.hovered;
let laid = signal(Rect::default());
let corner = {
    let (radius, style) = (props.radius.clone(), props.style.clone());
    move || shared::painted_corner(radius.get(), laid.get(), &style)
};

[view]
col radius:(corner()) track_rect:laid cursor:pointer frames_focus_of:(focus.get()) presses:(focus.get())
        on_hover:(move |inside| hovered.set(inside)) disabled:($props.disabled)
    children props.children
