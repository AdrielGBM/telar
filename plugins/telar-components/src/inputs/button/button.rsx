[logic]
use crate::look::ToneLook;
use crate::shared;
use telar::{ControlSize, Handler, Tone, Variant};

/// A button's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the button paints, so a theme that moves the role still moves every button it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ButtonTokens {
    /// Corner radius. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
    /// Space between the edge and the label at the regular size, scaled with the button's own. `None` is [`metrics::control_pad_x`](crate::metrics::control_pad_x).
    #[token(or = shared::control_pad_x, scaled)]
    pub pad_x: Option<f32>,
    /// Width of the outline variant's frame. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub border_width: Option<f32>,
}

/// A labelled control that acts when pressed, by pointer, by Enter or Space, or by a reader.
///
/// Drawn in its tone and variant: a solid one is filled and steps its fill away from its ink under the pointer, a soft or outline one deepens a wash of its colour, and a ghost one has no surface until the pointer rests on it. The label never wraps: a button names one action, so the layout around it gives way instead. It has no vertical padding, its line centred in the control height of its size, so it stands level with a field beside it.
///
/// While `loading`, a spinner takes the place of what `leading` holds, a press does nothing, and a reader hears it busy; it keeps its focus, so the person who pressed it is not moved.
pub struct Props {
    /// The words on the button, which also name it to assistive technology.
    #[props(into, default)]
    pub label: Reactive<String>,
    /// What the button's colour says: a named tone, or a colour of the caller's (`tone:$theme.brand`, `tone:#ff8800`), from which every state and the ink are worked out alike. `ink` is the ink of the text around it, for a button that reads as part of what it sits in, as a toolbar's do.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the button is drawn: its height, padding, gaps and label, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// How the button carries its colour.
    #[props(default)]
    pub variant: Variant,
    /// What sits before the label, in the label's ink: an `icon`. A spinner stands in its place while the button is loading.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label, in the label's ink: an `icon`, a `kbd`.
    #[props(default)]
    pub trailing: Children,
    /// Whether the button is at work on its last press: a spinner in place of `leading`, no press taken, and a reader told it is busy.
    #[props(into, default)]
    pub loading: Reactive<bool>,
    /// Whether the button is unavailable. While true it takes no pointer, key or assistive press, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs when the button is pressed, unless it is loading.
    #[props(default = Handler::from(|| {}))]
    pub on_press: Handler,
    /// Amends the paint of the button's box — its **principal surface** — at rest, hovered, pressed and disabled. See [`telar::SurfaceStyle`] for when a theme token or [`ButtonTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

/// What a disabled button shows in place of its tone: the theme's `muted`, as a wash where the variant is filled and as the frame where it is outlined, so it reads as present but out of reach.
fn disabled_fill(variant: Variant) -> Option<Color> {
    match variant {
        Variant::Solid | Variant::Soft => {
            Some(shared::muted().with_alpha(shared::held_wash().a))
        }
        Variant::Outline | Variant::Ghost => None,
    }
}

fn disabled_frame(variant: Variant) -> Option<Color> {
    match variant {
        Variant::Outline => Some(shared::muted()),
        Variant::Solid | Variant::Soft | Variant::Ghost => None,
    }
}

let size = props.size;
let variant = props.variant;
let loading = props.loading.clone();
let press = props.on_press.clone();
let look = ToneLook {
    tone: props.tone.clone(),
    variant,
    selected: None,
    interactive: true,
};
let tokens = memo(ButtonTokens::current);

[view]
row align:center justify:center gap:(shared::gap_sm(size)) pad_x:($tokens.pad_x(size)) min_height:(shared::control_height(size))
        text_wrap:nowrap font_size:(size.text_scale())em
        look:look radius:($tokens.radius()) stroke_width:($tokens.border_width())
        color:(if $props.disabled { shared::muted() } else { look.ink($text.ink) })
        disabled_style(fill:(disabled_fill(variant)) stroke:(disabled_frame(variant)))
        role:button disabled:$props.disabled busy:$props.loading surface:props.style
        on_press:(move || if !loading.get() { press.run() })
    if $props.loading
        spinner size:size a11y:hidden
    else
        children props.leading
    text "{$props.label}"
    children props.trailing
