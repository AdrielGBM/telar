[logic]
use crate::ListTokens;
use crate::shared;
use crate::shared::declared_rows::AmongRows;
use telar::{Axis, ControlSize, ItemCursor, Joined, use_context, use_membership};

/// A rule dividing what is shown into parts: the groups of a menu, the sections of a panel, two ways to do one thing.
///
/// Drawn in the theme's hairline at its width, the rule runs across what holds it, down a row with `orientation:vertical`, and across the way the controls of a [`joined`](crate::joined), or the items of a toolbar or another group walked by a cursor, run, as tall as the controls beside it, the whole way whatever the row or column holding it aligns its parts to, and stands the smallest step clear of the parts either side. A reader is told a part ends there, as a separator that runs the way it does, and never stops on it.
///
/// With content, the words stand in the rule's middle, as "Or continue with" between two ways to sign in, in the quieter ink of a caption, and the rule runs on either side of them; a reader reads the words as they are, rather than being told of a rule.
///
/// Written among the rows of a list, a select or a menu, it is one of them, which the keyboard passes straight over: it stands as far from the rows as the panel's padding, its ends drawn in by a row's corner so it runs as far as a row's straight edge, and only between rows the host shows, never before the first of them nor after the last, and once where several would meet.
pub struct Props {
    /// What stands in the rule's middle: words, or an icon beside them. With none, the rule is drawn whole.
    #[props(default)]
    pub children: Children,
    /// Which way the rule runs: across (`horizontal`), between parts stacked one over the other, or down (`vertical`), between parts side by side, as tall as the row holding it. `None` (the default) runs it across the controls of the joined, toolbar or group it is written in, and across otherwise.
    #[props(some, default)]
    pub orientation: Option<Axis>,
    /// How far the rule stands from the parts either side, and how large its words are drawn, as [`ControlSize`] works them out: the size of what it divides.
    #[props(default)]
    pub size: ControlSize,
}

/// `value` when the rule runs along `wanted`, and nothing otherwise: a rule takes its thickness and its clearance from the parts on the axis across the way it runs, and none along it.
fn across(along: Axis, wanted: Axis, value: f32) -> f32 {
    match along == wanted {
        true => value,
        false => 0.0,
    }
}

let in_list = use_context::<AmongRows>().is_some();
let size = props.size;
let along = props.orientation.unwrap_or_else(|| {
    use_membership::<Joined>()
        .map(Joined::axis)
        .or_else(|| use_membership::<ItemCursor>().map(|group| group.axis()))
        .map_or(Axis::Horizontal, Axis::across)
});
let caption = size.text_scale() * shared::CAPTION_RATIO;
let clearance = match in_list {
    true => shared::panel_pad(size),
    false => shared::gap_xs(size),
};
let ends = move || match in_list {
    true => ListTokens::current().radius(),
    false => 0.0,
};

[view]
if props.children.is_handed()
    col axis:(along) align_self:stretch align:center gap:(shared::gap_md(size)) font_size:(caption)em
            color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
            margin_top:(across(along, Axis::Horizontal, clearance)) margin_bottom:(across(along, Axis::Horizontal, clearance))
            margin_start:(across(along, Axis::Vertical, clearance)) margin_end:(across(along, Axis::Vertical, clearance))
        box grow:1 fill:(shared::border())
                min_height:(across(along, Axis::Horizontal, shared::border_width())) min_width:(across(along, Axis::Vertical, shared::border_width()))
        children props.children
        box grow:1 fill:(shared::border())
                min_height:(across(along, Axis::Horizontal, shared::border_width())) min_width:(across(along, Axis::Vertical, shared::border_width()))
else
    box role:separator oriented:(along) align_self:stretch fill:(shared::border())
            min_height:(across(along, Axis::Horizontal, shared::border_width())) min_width:(across(along, Axis::Vertical, shared::border_width()))
            margin_top:(across(along, Axis::Horizontal, clearance)) margin_bottom:(across(along, Axis::Horizontal, clearance))
            margin_start:(across(along, Axis::Vertical, clearance) + across(along, Axis::Horizontal, ends())) margin_end:(across(along, Axis::Vertical, clearance) + across(along, Axis::Horizontal, ends()))
