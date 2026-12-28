[logic]
use crate::shared;
use telar::{ControlSize, Press, Role};

/// What a panel holds, laid out down it and kept off its edge: the same box whichever form the panel takes, giving way to the room the panel has.
pub(crate) struct Props {
    /// The space round what it holds.
    #[props(into)]
    pub pad: Reactive<f32>,
    /// The space between what it holds.
    pub gap: f32,
    /// Whether the panel floats over the page or stands on a sheet, rather than on a card of its caller's: a press on its own padding is then no press away from it.
    pub floats: bool,
    /// Whether a stroke that starts on it is its own: a menu's, but for one on a sheet, which a swipe down puts away.
    #[props(default)]
    pub holds_stroke: bool,
    /// The parts.
    #[props(default)]
    pub children: Children,
}

// Answering a press would make the box a button, so it says it is the group it is.
let role = props.floats.then_some(Role::Group);
let pressed = props.floats.then(|| Handler::from(|_: Press| {}));

[view]
col shrink:1 min_height:0 pad:$props.pad gap:props.gap role:(role.clone()) on_press:pressed holds_stroke:(props.holds_stroke)
    children props.children
