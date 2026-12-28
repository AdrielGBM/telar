[logic]
use crate::shared;
use telar::ControlSize;

/// A row's detail after its label: quiet, at a caption's share of the row's text, on one line and never cut, so the label gives up its room first.
pub(crate) struct Props {
    /// The words: a count, a duration, the value a setting holds.
    #[props(into)]
    pub text: Reactive<String>,
    /// The size of the row it is drawn in.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;

[view]
row align_self:stretch align:stretch shrink:0 color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
    text "{$props.text}" text_wrap:nowrap font_size:(size.text_scale() * shared::CAPTION_RATIO)em
