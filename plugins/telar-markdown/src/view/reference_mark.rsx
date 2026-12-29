[logic]
use crate::strings;
use crate::view::drawing::{Drawing, MarkdownTokens, link_ink};
use telar::{ControlSize, page_anchor};
use telar_components::metrics;

/// How far over its line the number stands, as a share of its own size.
const RISE: f32 = 0.45;

/// The number of a footnote among the words that refer to it: a link to the note, small and over the line.
pub(crate) struct Props {
    pub number: usize,
    /// Whether the note goes back to this one of its references.
    #[props(into)]
    pub is_first: Reactive<bool>,
    pub drawing: Drawing,
}

let number = props.number;
let drawing = props.drawing.clone();

[view]
row kept_with_word to:(page_anchor(&drawing.note_name(number))) a11y_label:(strings::with_number(strings::FOOTNOTE, number)) copies:""
        pad_x:(metrics::gap_xs(ControlSize::Small)) font_size:(MarkdownTokens::current().reference_scale())em translate_y:(-RISE * $text.em)
        color:(link_ink())
    if $props.is_first && !drawing.in_rows
        box absolute inset_top:0 inset_start:0 page_anchor:(props.drawing.reference_name(number))
    text "{number}"
