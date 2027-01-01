[logic]
use crate::shared;

/// What a row of a table's own says it is over: what the rows of a group hold, and how many they are beside it, or that it is the total of every one.
pub(crate) struct Props {
    pub size: ControlSize,
    /// What they hold.
    pub name: Reactive<String>,
    /// How many they are, `None` where it does not say.
    pub count: Option<Reactive<String>>,
}

let (size, name, count) = (props.size, props.name, props.count);

[view]
row align:center gap:(shared::gap_sm(size)) min_width:0
    text "{name.get()}" shrink:1 min_width:0 text_wrap:nowrap clip:(Clip::both()) font_size:(size.text_scale())em font_weight:$theme.font_weight_strong
    if let Some(count) = count
        text "{count.get()}" shrink:0 text_wrap:nowrap font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::muted())
