[logic]
use std::time::Duration;

use crate::ProgressTokens;
use crate::look::ToneLook;
use telar::motion::{Easing, Keyframes, Repeat};
use telar::{
    Direction, NodeId, SizeDimension, Tone, Variant, use_direction, use_direction_at,
    use_reduced_motion,
};

/// How much of the track the moving piece covers.
const COVERS: f32 = 0.4;

/// Where the piece stands in the middle of the track, before it and past its end, in widths of its own from the inline start.
const MIDDLE: f32 = 0.75;
const BEFORE: f32 = -1.0;
const PAST: f32 = 2.5;

/// How long the piece takes to cross the track.
const CROSSING: Duration = Duration::from_millis(1400);

/// The piece of a `progress` bar that moves along it, over and over, while its work cannot say how far it has come: still in the middle where less motion is asked for.
pub(crate) struct Props {
    #[props(into)]
    pub tone: Reactive<Tone>,
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let paint = ToneLook::shown(props.tone.clone(), Variant::Solid);
let tokens = memo(ProgressTokens::current);
let node = signal(None::<NodeId>);
let laid = signal(Rect::default());
let crossed = Keyframes::<f32>::new(BEFORE)
    .then(PAST, CROSSING, Easing::Linear)
    .start(Repeat::Loop);

let shift = move || {
    let along = match use_reduced_motion() {
        Some(true) => MIDDLE,
        _ => crossed.get(),
    };
    let forward = match node.get().map_or_else(use_direction, use_direction_at) {
        Direction::Ltr => 1.0,
        Direction::Rtl => -1.0,
    };
    along * laid.get().width * forward
};

[view]
box width:(SizeDimension::Percent(COVERS)) shrink:0 track_node_id:node track_rect:laid translate_x:(shift())
        radius:($tokens.radius()) fill:(paint.fill($text.ink)) surface:props.style
