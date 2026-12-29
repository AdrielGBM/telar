[logic]
use crate::forms::field::field::FieldTokens;
use crate::shared::{self, Mark, MarkBeside, MarkProps, mark};
use telar::ControlSize;

/// What is wrong with a field, a group or a step, under it: each error on a line of its own in the danger tone, at the size of the text around it, after the mark of what failed unless the theme leaves it out. The region that announces an error as it appears, so it stands there while there is none.
pub(crate) struct Props {
    /// The errors that show now.
    #[props(into)]
    pub errors: Reactive<Vec<String>>,
    /// How large the marks and the room between the lines are, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let tokens = memo(FieldTokens::current);

[view]
col role:status color:(shared::error_ink())
    for error in $props.errors
        row margin_top:(shared::gap_xs(size)) gap:(shared::gap_sm(size)) align:start
            if !$tokens.error_mark_hidden()
                row shrink:0 height:$text.line align:center a11y:hidden
                    mark name:Mark::Danger size:size beside:(MarkBeside::Caption)
            text "{$error}" shrink:1 min_width:0
