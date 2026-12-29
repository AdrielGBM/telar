[logic]
use telar::ControlSize;

use super::told::Said;
use crate::workbench::WORKBENCH_GRID;

/// A value as its words, after a dot in its color where it is a state.
pub(crate) struct Props {
    pub value: Memo<Said>,
    /// Whether it runs onto as many lines as it needs, rather than being cut where its room ends.
    pub whole: bool,
}

let value = props.value;
let tone = memo(move || value.with(|value| value.tone));

[view]
row min_width:0 shrink:1 align:center gap:(WORKBENCH_GRID / 2.0)
    if let Some(tone) = $tone
        box width:WORKBENCH_GRID height:WORKBENCH_GRID shrink:0 radius:full fill:($tone.color($theme.ink))
    if props.whole
        text "{$value.text}" min_width:0 shrink:1 text_wrap:wrap font_size:(ControlSize::Small.text_scale())em
    else
        text "{$value.text}" min_width:0 shrink:1 max_lines:1 ellipsis text_wrap:nowrap font_size:(ControlSize::Small.text_scale())em
