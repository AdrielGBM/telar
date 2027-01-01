[logic]
use crate::view::drawing::MarkdownTokens;
use telar::{ControlSize, ImageSource, Role, SizeDimension};
use telar_components::metrics;

/// A picture as large as it is, or as wide as there is room for, or the place it will take with its words while it is on its way.
pub(crate) struct Props {
    #[props(into)]
    pub source: Reactive<ImageSource>,
    /// What it is called.
    #[props(into)]
    pub name: Reactive<String>,
    #[props(default)]
    pub among_words: bool,
}

/// How wide the picture `source` holds is for each pixel it is tall, for one that is here.
fn shape(source: &ImageSource) -> Option<f32> {
    match source {
        ImageSource::Ready(data) => {
            Some(data.width().max(1) as f32 / data.height().max(1) as f32)
        }
        _ => None,
    }
}

let among_words = props.among_words;
let tokens = memo(MarkdownTokens::current);
let shaped = {
    let source = props.source.clone();
    memo(move || shape(&source.get()))
};
let pad = metrics::gap_sm(ControlSize::Small);

[view]
row align:start shrink:1 min_width:0 max_width:100% width:(if among_words { SizeDimension::Auto } else { SizeDimension::Percent(1.0) })
    if let Some(shape) = $shaped
        image src:$props.source alt:"{$props.name}" aspect:$shape shrink:1 min_width:0 max_width:100%
    else
        row role:(Role::Drawing) a11y_label:$props.name align:center justify:center grow:1 shrink:1 min_width:0 max_width:100% pad_x:pad
                min_height:(if among_words { 0.0 } else { $tokens.picture_height() })
            box absolute:fill skeleton
            text "{$props.name}" min_width:0 shrink:1 max_lines:3 ellipsis text_align:center color:$theme.muted
