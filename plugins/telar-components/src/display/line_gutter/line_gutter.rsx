[logic]
use crate::shared;
use telar::ControlSize;

/// The line numbers of a text of several lines, one under the other, each on the line it numbers: the margin of an editor.
///
/// Placed beside an `input` of several lines whose text is of the same `size`, at the top of a row inside the scroll they share, its numbers stand on the input's lines and scroll with them. It numbers lines as the text breaks them, so the input beside it does not wrap. It is as wide as its widest number and stands at the top of its row however tall the row is, and follows `line_count` as the text grows and shrinks. A reader does not hear the numbers: the input says where its caret is.
pub struct Props {
    /// How many lines the text holds.
    #[props(into)]
    pub line_count: Reactive<u32>,
    /// The number of the first line, for an excerpt numbered as its file is.
    #[props(into)]
    pub first_line: Reactive<u32> = Reactive::default_to(|| 1),
    /// How large the numbers are drawn, as text of the same size is.
    #[props(default)]
    pub size: ControlSize,
}

/// The numbers of `count` lines from `first`, a line each, never fewer than one.
fn numbers(first: u32, count: u32) -> String {
    let first = first.max(1);
    (first..first + count.max(1))
        .map(|number| number.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

let size = props.size;

[view]
text "{numbers($props.first_line, $props.line_count)}" align_self:start shrink:0 a11y:hidden text_align:end
        text_wrap:nowrap color:(shared::muted()) font_size:(size.text_scale())em
