[logic]
use crate::shared::{self, GlyphProps, Mark, MarkBeside, glyph};
use telar::ControlSize;

/// The mark a control that shows and hides content in place draws after itself, as a member of a [`collapsible`](crate::collapsible)'s trigger does when [`TriggerMember::discloses`](crate::TriggerMember::discloses) says so: a chevron pointing down while what it opens is shut and up while it is open, in a quiet shade of the ink around it, centered on the control's first line. Hidden from readers, who hear whether the control is expanded instead.
///
/// The catalog's members draw it themselves, a `button`, a `tag`, a `list`'s rows and an accordion item's header, and a plugin's own member draws the same one, so every disclosure points alike.
pub struct Props {
    /// Whether what the control opens is open now.
    #[props(into)]
    pub open: Reactive<bool>,
    /// How large it is drawn: an icon of this size, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
    /// Which words it stands beside: a control's own (the default), or a caption's, as a tag's are, at whose smaller share of the icon size it is then drawn.
    #[props(default)]
    pub beside: MarkBeside,
}

let size = props.size;
let beside = props.beside;

[view]
row shrink:0 min_height:1lh align:center color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
    if $props.open
        glyph shape:Mark::ChevronUp size:size beside:beside
    else
        glyph shape:Mark::ChevronDown size:size beside:beside
