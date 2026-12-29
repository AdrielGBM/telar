[logic]
use crate::feedback::notice::notice::{ActionPlacement, NoticeTokens};
use crate::shared::{self, Intent, Mark};
use telar::{AlignItems, ControlSize, Tone};

/// Whether what a notice holds is more than a line of words with what stands beside it: a title over its message, or an action under it. Reactive.
pub(crate) fn stacks(titled: bool, acts: bool) -> bool {
    titled || (acts && NoticeTokens::current().action_placement() == ActionPlacement::Under)
}

/// How a notice lines up what it holds: from their top where it [`stacks`] one thing over another, and centered on one line with its icon and its buttons where it says its message alone.
pub(crate) fn lined_up(stacked: bool) -> AlignItems {
    match stacked {
        true => AlignItems::START,
        false => AlignItems::CENTER,
    }
}

/// The size of a notice's Close: a step under the notice's, as a control set inside another is drawn.
fn close_size(size: ControlSize) -> ControlSize {
    match size {
        ControlSize::Large => ControlSize::Regular,
        ControlSize::Regular | ControlSize::Small => ControlSize::Small,
    }
}

/// The card a [`notice`](crate::notice) and a [`toaster`](crate::toaster)'s notices are drawn on, so the two look alike: the theme's surface inside its border, a stripe along its start edge for a tone that is a color and no status, what it says, and a Close at its end when it is closable.
pub(crate) struct Props {
    /// The tone the notice is drawn in, which decides whether the stripe runs along its start edge.
    #[props(into)]
    pub tone: Reactive<Tone>,
    /// Whether the notice [`stacks`] one thing over another, which lines what it holds up from their top.
    #[props(into)]
    pub stacked: Reactive<bool>,
    /// How large it is drawn: its padding, its text and its Close, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Runs when the Close is pressed. `None` (the default) draws no Close.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// The name of the Close.
    #[props(into)]
    pub close_label: Reactive<String>,
    /// Whether the Close is drawn; one not drawn keeps its room, and a reader and Tab still reach it.
    #[props(into)]
    pub close_shown: Reactive<bool> = Reactive::default_to(|| true),
    /// Amends the paint of the card.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What the notice says and offers.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let tokens = memo(NoticeTokens::current);
let stripe = {
    let tone = props.tone;
    move || {
        let tone = tone.get();
        Intent::of(tone).stripe.then_some(tone)
    }
};

[view]
row align:(lined_up($props.stacked)) gap:(shared::gap_md(size)) pad:($tokens.pad(size))
        fill:(shared::surface()) stroke:(shared::border()) stroke_width:(shared::border_width())
        radius:($tokens.radius()) surface:props.style font_size:(size.text_scale())em clip:(stripe().is_some())
    if let Some(tone) = stripe()
        box absolute inset_start:0 inset_top:0 inset_bottom:0 width:($tokens.stripe_width()) fill:(tone.color($text.ink)) a11y:hidden
    children props.children
    if let Some(on_close) = props.on_close
        row shrink:0 opacity:(if $props.close_shown { 1.0 } else { 0.0 }) reachable_when_faded
            button icon:Mark::Close label:$props.close_label variant:ghost tone:ink size:(close_size(size)) on_press:(move |_| on_close.run())
