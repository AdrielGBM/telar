[logic]
use std::rc::Rc;

use crate::layout::accordion::accordion::AccordionContext;
use crate::shared::{self, GlyphProps, Mark, glyph};
use telar::focus::FocusId;
use telar::{ControlSize, HeadingLevel, Role, use_membership};

/// An accordion's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme measure named beside it, read when an item lays out and paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct AccordionTokens {
    /// Space above and below a header's title, and under what an open item holds, at the regular size, scaled with the accordion's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_y: Option<f32>,
    /// Width of the rule between one item and the next. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// One item of an [`accordion`](crate::accordion): a header holding its `title`, which a press, Enter or Space opens and closes, and its `children` under it while it is open. A rule stands above every item but the first. Built outside an accordion, it opens and closes by itself, at the regular size, its title a third-level heading.
///
/// The header draws what is `leading` it, the title with its `description` quiet under it, and at its end a chevron that points down while it is shut and up while it is open; the title is underlined while the pointer is over it. A reader meets it as a heading of the accordion's `heading_level` holding the disclosure that opens the item, named by the title, described by the description, and expanded or not.
pub struct Props {
    /// What the header says, and the name a reader hears it by.
    #[props(into)]
    pub title: Reactive<String>,
    /// A line on what the item holds, drawn under the title in the quieter ink of a caption, and what a reader hears the header described by. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Whether it is open. Leaving it out keeps its own state, starting shut.
    #[props(some, into, default)]
    pub open: Option<RwSignal<bool>>,
    /// Whether it cannot be opened or shut now: its header takes no press, is passed over by Tab and the arrows, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// What stands before the title, level with its first line: an [`icon`](crate::icon) or a [`picture`](crate::picture). Nothing by default.
    #[props(default)]
    pub leading: Children,
    /// Amends the paint of the header, the item's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`AccordionTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What the item holds, under its header while it is open.
    #[props(default)]
    pub children: Children,
}

let group = use_membership::<AccordionContext>();
let size = group.as_ref().map_or(ControlSize::default(), |group| group.0.size);
let level = HeadingLevel::nearest(group.as_ref().map_or(3, |group| group.0.heading_level));
let open = props.open.unwrap_or_else(|| signal(false));
let header = signal(None::<FocusId>);
let joined = group.as_ref().map(|group| group.join(header, open));
let roving = joined.as_ref().map(|(_, roving)| roving.clone());
let member = joined.map(|(member, _)| member);
let ruled = {
    let group = group.clone();
    move || group.as_ref().zip(member).is_some_and(|(group, member)| !group.leads(member))
};
let press = move || match (&group, member) {
    (Some(group), Some(member)) => group.toggle(member, open),
    _ => open.update(|open| *open = !*open),
};
let disabled: Rc<dyn Fn() -> bool> = {
    let disabled = props.disabled.clone();
    Rc::new(move || disabled.get())
};
let unavailable = Rc::clone(&disabled);
let unavailable = move || unavailable();
let hovered = signal(false);
let tokens = memo(AccordionTokens::current);

[view]
col stroke:(shared::border()) stroke_top:(if ruled() { $tokens.border_width() } else { 0.0 })
    col role:(Role::Heading(level))
        row role:disclosure toggled:($open) disabled:(unavailable()) a11y_label:$props.title described:($props.description)
                on_press:press on_hover:(move |inside| hovered.set(inside)) roving:(roving.clone()) focus_id:header
                align:start gap:(shared::gap_md(size)) pad_y:($tokens.pad_y(size))
                font_size:(size.text_scale())em color:(if unavailable() { shared::muted() } else { $text.ink }) surface:props.style
            if props.leading.is_handed()
                row shrink:0 min_height:1lh align:center
                    children props.leading
            col grow:1 shrink:1 min_width:0 gap:(shared::gap_xs(size))
                text "{$props.title}" font_weight:$theme.font_weight_strong underline:(hovered.get() && !unavailable())
                if let Some(description) = $props.description
                    col font_size:(shared::CAPTION_RATIO)em color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA)) a11y:hidden
                        text "{description}"
            row shrink:0 min_height:1lh align:center color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
                if $open
                    glyph shape:Mark::ChevronUp size:size
                else
                    glyph shape:Mark::ChevronDown size:size
    col shown:($open) pad_bottom:($tokens.pad_y(size))
        children props.children
