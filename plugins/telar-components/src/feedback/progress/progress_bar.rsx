[logic]
use std::sync::Arc;

use crate::feedback::progress::progress_moving::{ProgressMovingProps, progress_moving};
use crate::look::ToneLook;
use crate::{CaptionedProps, ProgressTokens, captioned};
use telar::{ControlSize, NumericValue, SizeDimension, Tone, Value, Variant};

/// How far `value` stands from `min` to `max`, from 0.0 to 1.0: the nearer end outside them, and 0.0 where they hold nothing between them.
pub(crate) fn share_of(value: f32, min: f32, max: f32) -> f32 {
    match max > min && !value.is_nan() {
        true => ((value - min) / (max - min)).clamp(0.0, 1.0),
        false => 0.0,
    }
}

/// What a reader hears for a bar at `share` of the way, where `value` stands: the share out of 100, said in the words of `format` where there is one.
pub(crate) fn reading(
    share: f32,
    value: f32,
    format: Option<&Handler<fn(f32) -> String>>,
) -> Option<Value> {
    let reading = NumericValue::new(0.0..=100.0, f64::from(share) * 100.0).ok()?;
    Some(Value::Number {
        reading,
        text: format.map(|format| Arc::from(format.run(value))),
    })
}

/// What a `progress` and a `meter` draw: the caption, and under it the track filled as far as `share` says, or with a piece moving along it while it says nothing.
pub(crate) struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    pub label_hidden: bool,
    #[props(into)]
    pub share: Reactive<Option<f32>>,
    pub size: ControlSize,
    #[props(into)]
    pub tone: Reactive<Tone>,
    #[props(some, default)]
    pub fill_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let reached = ToneLook::shown(props.tone.clone(), Variant::Solid);
let rail = ToneLook::shown(props.tone.clone(), Variant::Soft);
let share = props.share.clone();
let fill_style = props.fill_style.clone();

let tokens = memo(ProgressTokens::current);
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};

[view]
captioned size:size label:caption a11y:hidden
    row clip surface:props.style height:($tokens.height(size)) radius:($tokens.radius()) fill:(rail.fill($text.ink))
        if $share.is_some()
            box width:(SizeDimension::Percent($share.unwrap_or_default())) shrink:0
                    radius:($tokens.radius()) fill:(reached.fill($text.ink)) surface:(fill_style.clone())
        else
            progress_moving tone:(props.tone.clone()) style:(fill_style.clone())
