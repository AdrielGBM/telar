[logic]
use crate::shared;
use telar::ControlSize;

/// What a [`radio`](crate::radio), a [`checkbox`](crate::checkbox) and a [`switch`](crate::switch) draw: the mark, then the words that name it, with what describes it under them.
///
/// The mark and the label's first line stand centered in a control's height, and a description stands right under that line, so adding one leaves the label and the mark where they are. The label is followed by the required mark while `required` reads true; the description stands under it at a caption's share of its size, in a quieter shade of its ink, lined up with it and wrapping in the room left to it.
///
/// It is drawn and not heard: the control around it is what a reader hears, named by its label and described by its description.
pub(crate) struct Props {
    /// The mark: a radio's ring, a checkbox's box, a switch's track.
    #[props(default)]
    pub children: Children,
    /// The words drawn after the mark.
    #[props(into)]
    pub label: Reactive<String>,
    /// Draws the mark alone: neither the label, nor its required mark, nor the description.
    #[props(default)]
    pub label_hidden: bool,
    /// Draws neither the label nor its required mark, which a caption away from the mark holds, and the description under the mark.
    #[props(default)]
    pub captioned: bool,
    /// Whether the required mark follows the label.
    #[props(into, default)]
    pub required: Reactive<bool>,
    /// Drawn under the label. `None` (the default) draws nothing there.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// How large the gaps and the line the mark is centered on are, as [`ControlSize`] works them out; the text takes the size its control declares.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;

[view]
if props.captioned
    col
        col min_height:(shared::control_height(size)) justify:center align:start
            children props.children
        if let Some(description) = $props.description
            col margin_top:(shared::gap_xs(size)) a11y:hidden
                view described
else
    row gap:(shared::gap_md(size)) align:start
        col shrink:0 min_height:(shared::control_height(size)) justify:center
            children props.children
        if !props.label_hidden
            col shrink:1 min_width:0
                row min_height:(shared::control_height(size)) align:center
                    // The mark and its row are built only while required, so any other control draws its label alone.
                    if $props.required
                        row gap:(shared::gap_xs(size))
                            text "{$props.label}"
                            text "{shared::REQUIRED_MARK}" color:(shared::error_ink()) a11y:hidden
                    else
                        text "{$props.label}"
                if let Some(description) = $props.description
                    // Hidden from a reader, whom the control's own description already tells.
                    col margin_top:(shared::gap_xs(size) - ((shared::control_height(size) - 1lh) / 2.0).max(0.0)) a11y:hidden
                        view described

[view "described"]
col font_size:(shared::CAPTION_RATIO)em color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
    text "{$description}"
