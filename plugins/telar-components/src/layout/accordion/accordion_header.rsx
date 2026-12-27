[logic]
use crate::layout::accordion::accordion_item::AccordionTokens;
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, MarkBeside};
use telar::focus::FocusId;
use telar::{Binding, ControlSize, Handler, HeadingLevel, MemberId, Role, RovingGroup};

/// The header of an [`accordion_item`](crate::accordion_item), the trigger of the collapsible the item is built on: a heading holding the disclosure that opens and shuts the item.
///
/// It draws what is `leading` it, the title with its `description` quiet under it, and a chevron pointing down while the item is shut and up while it is open; the title is underlined while the pointer is over it. It is muted and takes no press while the collapsible is disabled.
pub(crate) struct Props {
    /// What it says, and the name a reader hears it by.
    #[props(into)]
    pub title: Reactive<String>,
    /// A line on what the item holds, under the title, and what a reader hears the header described by.
    #[props(into)]
    pub description: Reactive<Option<String>>,
    /// Where its heading sits in the page's outline.
    pub heading_level: HeadingLevel,
    /// How large it is drawn.
    pub size: ControlSize,
    /// Whether a rule stands above it, as above every item but the first.
    #[props(into)]
    pub ruled: Reactive<bool>,
    /// The signal it writes its focus id into, which the accordion walks with the arrows.
    pub held: RwSignal<Option<FocusId>>,
    /// Its place among the headers the arrows walk, `None` outside an accordion.
    pub roving: Option<(RovingGroup<Binding<bool>>, MemberId)>,
    /// Runs as a press opens the item, before it opens. Nothing by default.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// What stands before the title.
    #[props(default)]
    pub leading: Children,
    /// What stands in place of its chevron, as [`accordion_item`](crate::accordion_item) says.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Amends the paint of the header.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let opener = TriggerMember::find();
let leading = TriggerMember::slot(&props.leading);
assert!(
    opener.opens(),
    "an accordion item's header is built as its collapsible's trigger"
);
let held = props.held;
opener.claim(held);
let size = props.size;
let open = {
    let opener = opener.clone();
    memo(move || opener.is_open())
};
let unavailable = opener.disabled(Reactive::default());
let open_mark = opener.mark(props.open_mark, size, MarkBeside::Control);
let press = {
    let on_open = props.on_open.clone();
    move || {
        if !open.get()
            && let Some(on_open) = &on_open
        {
            on_open.run();
        }
        opener.press();
    }
};
let hovered = signal(false);
let tokens = memo(AccordionTokens::current);

[view]
col role:(Role::Heading(props.heading_level)) stroke:(shared::border()) stroke_width_top:(if $props.ruled { $tokens.border_width() } else { 0.0 })
    row role:disclosure disabled:(unavailable()) a11y_label:$props.title described:($props.description)
            on_press:(move |_| press()) on_hover:(move |inside| hovered.set(inside)) roving:(props.roving.clone()) track_focus_id:held
            align:start gap:(shared::gap_md(size)) pad_y:($tokens.pad_y(size))
            font_size:(size.text_scale())em color:(if unavailable() { shared::muted() } else { $text.ink }) surface:props.style
        if props.leading.is_handed()
            row shrink:0 min_height:1lh align:center
                children leading
        col grow:1 shrink:1 min_width:0 gap:(shared::gap_xs(size))
            text "{$props.title}" font_weight:$theme.font_weight_strong underline:(hovered.get() && !unavailable())
            if let Some(description) = $props.description
                col font_size:(shared::CAPTION_RATIO)em color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA)) a11y:hidden
                    text "{$description}"
        children open_mark
