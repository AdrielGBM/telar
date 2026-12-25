[logic]
use crate::navigation::navigation_menu::context;
use crate::shared::{self, Mark};
use telar::ControlSize;

/// A link in a [`navigation_menu`](crate::navigation_menu)'s panel: its `label` in the theme's strong weight, with a line on where it goes under it, and what is `leading` it, an icon or a picture, beside both.
///
/// Followed on a press or Enter, it puts the panel it stands in away, and every panel that one stands in. The pointer resting on it lays the theme's wash over it. A reader hears a link called by its label, and described by its description; one that leaves the application is marked so, and called so.
pub struct Props {
    /// What it says, and the name a reader hears it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// A line on where it goes, under the label, in the quieter ink of a caption, and what a reader hears it described by. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Where it goes: a route, an anchor on this page, or an address outside the application, which it marks.
    #[props(into)]
    pub to: LinkTarget,
    /// Marks it as the page shown, so it is drawn in the theme's held wash and announced as current. Off by default.
    #[props(into, default)]
    pub current: Reactive<bool>,
    /// How large it is drawn: its padding and words, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What stands before the label, level with its first line: an `icon` or a `picture`. Nothing by default.
    #[props(default)]
    pub leading: Children,
    /// Amends the paint of the link, its **principal surface**, at rest and hovered.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let leaves = {
    let to = props.to.clone();
    move || to.leaves()
};
let follow = context::link_followed();

[view]
row role:link to:props.to current:$props.current on_press:(move |_| follow()) described:($props.description)
        a11y_label:(shared::link_name($props.label, leaves()))
        align:start gap:(shared::gap_md(size)) pad:(shared::gap_md(size)) radius:(shared::radius_item())
        fill:(if $props.current { shared::held_wash() } else { Color::TRANSPARENT })
        hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
        font_size:(size.text_scale())em color:$text.ink surface:props.style
    if props.leading.is_handed()
        row shrink:0 min_height:1lh align:center
            children props.leading
    col grow:1 shrink:1 min_width:0 gap:(shared::gap_xs(size))
        row align:center gap:(shared::gap_sm(size))
            text "{$props.label}" font_weight:$theme.font_weight_strong
            if leaves()
                mark name:Mark::External size:size
        if let Some(description) = $props.description
            col font_size:(shared::CAPTION_RATIO)em color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA)) a11y:hidden
                text "{$description}"
