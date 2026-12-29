[logic]
use telar::ControlSize;

use super::said::{SaidProps, said};
use super::told::Fact;
use crate::workbench::WORKBENCH_GRID;

/// Values by name, one a line, each written whole.
pub(crate) struct Props {
    pub facts: Memo<Vec<Fact>>,
}

let facts = props.facts;

[style]
use crate::styles::muted;

[view]
col gap:(WORKBENCH_GRID / 2.0) min_width:0
    for fact in facts.get().into_iter().enumerate() key fact.0
        row gap:WORKBENCH_GRID min_width:0
            text @muted "{$fact.1.label}" font_size:(ControlSize::Small.text_scale())em width:42% shrink:0 text_wrap:wrap
            said value:(memo(move || $fact.1.value)) whole:true grow:1
