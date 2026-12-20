[logic]
use crate::shared::{self, GlyphProps, Mark, glyph};
use telar::ControlSize;

/// The mark a control that shows and hides content in place draws after itself, the trigger of a [`collapsible`](crate::collapsible): a chevron pointing down while what it opens is shut and up while it is open, in a quiet shade of the ink around it, centered on the control's first line. Hidden from readers, who hear whether the control is expanded instead.
pub(crate) struct Props {
    /// Whether what the control opens is open now.
    #[props(into)]
    pub open: Reactive<bool>,
    /// How large it is drawn: an icon of this size, as [`ControlSize`] works it out.
    pub size: ControlSize,
}

let size = props.size;

[view]
row shrink:0 min_height:1lh align:center color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
    if $props.open
        glyph shape:Mark::ChevronUp size:size
    else
        glyph shape:Mark::ChevronDown size:size
