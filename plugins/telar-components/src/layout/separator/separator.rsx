[logic]
use crate::ListTokens;
use crate::layout::list::list::ListContext;
use crate::shared;
use telar::{Axis, ControlSize, use_context};

/// A rule dividing what is shown into parts: the groups of a menu, the sections of a panel, two ways to do one thing.
///
/// Drawn in the theme's hairline at its width, the rule runs across what holds it, or down a row with `orientation:vertical`, the whole way whatever the row or column holding it aligns its parts to, and stands the smallest step clear of the parts either side. A reader is told a part ends there, as a separator that runs the way it does, and never stops on it.
///
/// With content, the words stand in the rule's middle, as "Or continue with" between two ways to sign in, in the quieter ink of a caption, and the rule runs on either side of them; a reader reads the words as they are, rather than being told of a rule.
///
/// Inside a list, as a menu's, it takes a position among the rows that the keyboard passes straight over, and stands as far from them as the panel's padding, its ends drawn in by a row's corner so it runs as far as a row's straight edge.
///
/// In a list searched by typing, it stands only between rows the search shows: none before the first of them or after the last, and one where several would meet.
pub struct Props {
    /// What stands in the rule's middle: words, or an icon beside them. With none, the rule is drawn whole.
    #[props(default)]
    pub children: Children,
    /// Which way the rule runs: across (`horizontal`, the default), between parts stacked one over the other, or down (`vertical`), between parts side by side, as tall as the row holding it.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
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

let list = use_context::<ListContext>();
let rule = list.as_ref().map(|list| (list.clone(), list.claim_rule()));
let kept = move || rule.as_ref().is_none_or(|(list, at)| list.is_rule_shown(*at));
let size = props.size;
let along = props.orientation;
let caption = size.text_scale() * shared::CAPTION_RATIO;
let clearance = match list.is_some() {
    true => shared::panel_pad(size),
    false => shared::gap_xs(size),
};
let in_list = list.is_some();
let ends = move || match in_list {
    true => ListTokens::current().radius(),
    false => 0.0,
};

[view]
if props.children.is_handed()
    col axis:(along) self:stretch align:center gap:(shared::gap_md(size)) font_size:(caption)em shown:(kept())
            color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
            margin_top:(across(along, Axis::Horizontal, clearance)) margin_bottom:(across(along, Axis::Horizontal, clearance))
            margin_start:(across(along, Axis::Vertical, clearance)) margin_end:(across(along, Axis::Vertical, clearance))
        box grow:1 fill:(shared::border())
                min_height:(across(along, Axis::Horizontal, shared::border_width())) min_width:(across(along, Axis::Vertical, shared::border_width()))
        children props.children
        box grow:1 fill:(shared::border())
                min_height:(across(along, Axis::Horizontal, shared::border_width())) min_width:(across(along, Axis::Vertical, shared::border_width()))
else
    box role:separator oriented:(along) self:stretch fill:(shared::border()) shown:(kept())
            min_height:(across(along, Axis::Horizontal, shared::border_width())) min_width:(across(along, Axis::Vertical, shared::border_width()))
            margin_top:(across(along, Axis::Horizontal, clearance)) margin_bottom:(across(along, Axis::Horizontal, clearance))
            margin_start:(across(along, Axis::Vertical, clearance) + across(along, Axis::Horizontal, ends())) margin_end:(across(along, Axis::Vertical, clearance) + across(along, Axis::Horizontal, ends()))
