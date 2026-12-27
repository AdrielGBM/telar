[logic]
use crate::controls::checkbox::checkbox::CheckboxTokens;
use crate::layout::framed::framed::{FramedContext, corner_in};
use crate::look::ToneLook;
use crate::shared::{self, FittedMarkProps, Mark, Wash, fitted_mark};
use telar::{ControlSize, Look, Toggled, Tone, Variant, use_membership};

/// The box a [`checkbox`](crate::checkbox) draws, and a [`tree_view`](crate::tree_view)'s row while it carries a check: off, the surface in the theme's control frame; on, filled in its tone and marked with a check, and mixed, filled the same and marked with a dash, each mark in an ink worked out to read on that fill.
///
/// Set at the edge of a framed box ([`FramedContext`]), it is rounded concentric with the frame. It is drawn and not heard: the control it stands in says its state.
pub(crate) struct Props {
    /// Whether it is off, on, or on for only some of what it stands for.
    #[props(into)]
    pub state: Reactive<Toggled>,
    /// What the filled box's color says, from which its fill and the ink of its mark are worked out.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the box and its mark are drawn, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the control it stands in is unavailable: the box and its mark are then drawn muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Whether what the control holds fails its checks: the frame of an empty box is then drawn in the danger tone.
    #[props(into, default)]
    pub invalid: Reactive<bool>,
    /// Amends the paint of the box, checked and unchecked.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// The side of the square the mark is drawn in inside a box of side `side`: inset from the box's edge by half the gap between the parts of a control, an icon having air of its own round its drawing.
fn mark_side(side: f32, size: ControlSize) -> f32 {
    (side - shared::gap_sm(size)).max(0.0)
}

/// What a disabled box is filled with while on: the theme's `muted` as a wash, as a disabled filled button is.
fn disabled_fill() -> Color {
    Wash::Held.tint(shared::muted())
}

fn box_fill(look: &ToneLook, around: Color, lit: bool, disabled: bool) -> Color {
    match (lit, disabled) {
        (true, false) => look.fill(around),
        (true, true) => disabled_fill(),
        (false, _) => shared::surface(),
    }
}

fn box_frame(
    look: &ToneLook,
    around: Color,
    lit: bool,
    disabled: bool,
    invalid: bool,
) -> Color {
    match (lit, disabled, invalid) {
        (true, _, _) => look.frame(around),
        (false, true, _) => shared::muted(),
        (false, false, true) => shared::error_ink(),
        (false, false, false) => shared::control_border(),
    }
}

fn mark_ink(look: &ToneLook, around: Color, lit: bool, disabled: bool) -> Color {
    match (lit, disabled) {
        (true, false) => look.ink(around),
        (true, true) => shared::muted(),
        (false, _) => Color::TRANSPARENT,
    }
}

let size = props.size;
let look = ToneLook::shown(props.tone.clone(), Variant::Solid);
let lit = {
    let state = props.state.clone();
    move || state.get() != Toggled::Off
};
let tokens = memo(CheckboxTokens::current);
let framed = use_membership::<FramedContext>();

[view]
row width:($tokens.size(size)) height:($tokens.size(size)) align:center justify:center
        fill:(box_fill(&look, $text.ink, lit(), $props.disabled)) stroke:(box_frame(&look, $text.ink, lit(), $props.disabled, $props.invalid))
        color:(mark_ink(&look, $text.ink, lit(), $props.disabled))
        stroke_width:($tokens.border_width()) radius:(corner_in(framed.as_ref(), $tokens.radius(size), $tokens.size(size))) surface:props.style
    // The mark is always laid out and only inked while lit, so toggling never reflows.
    if $props.state == Toggled::Mixed
        fitted_mark name:Mark::Dash width:(mark_side($tokens.size(size), size)) height:(mark_side($tokens.size(size), size))
    else
        fitted_mark name:Mark::Check width:(mark_side($tokens.size(size), size)) height:(mark_side($tokens.size(size), size))
