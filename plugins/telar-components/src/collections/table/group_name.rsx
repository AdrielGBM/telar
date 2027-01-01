[logic]
use crate::shared;

/// What the row over a group of a table's rows says of it: what its rows hold, and how many they are beside it.
pub(crate) struct Props {
    pub size: ControlSize,
    /// What they hold.
    pub name: Reactive<String>,
    /// How many they are.
    pub count: Reactive<String>,
}

let (size, name, count) = (props.size, props.name, props.count);

[view]
row align:center gap:(shared::gap_sm(size)) min_width:0
    text "{name.get()}" shrink:1 min_width:0 text_wrap:nowrap clip:(Clip::both()) font_size:(size.text_scale())em font_weight:$theme.font_weight_strong
    text "{count.get()}" shrink:0 text_wrap:nowrap font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::muted())
