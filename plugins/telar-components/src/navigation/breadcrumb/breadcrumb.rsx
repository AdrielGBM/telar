[logic]
use crate::navigation::breadcrumb::context::BreadcrumbContext;
use crate::shared;
use crate::strings;
use telar::{ControlSize, NodeId, Rect, SizeDimension};

/// The path to the page shown, a level of it per crumb, each a [`breadcrumb_item`](crate::breadcrumb_item): the levels above the page link to their pages, and the last, the page shown, is heard as the current page and pressed nowhere.
///
/// A separator stands between two crumbs: a chevron pointing toward the end of the line, so it turns round right to left, or what `separator` holds, drawn in the quiet ink and never heard.
///
/// When the crumbs do not all fit the room the breadcrumb is given, or there are more than `max_items`, the first and as many of the last as fit stay, and a button in place of the others opens a menu of them; where only the first and the last fit, the last is cut short with an ellipsis, its words whole in a tooltip. It asks for the room every crumb takes, so it draws them all again as the room comes back.
///
/// Every crumb that goes somewhere is a stop in the tab order. A reader hears a region of navigation called by `label` holding a list of the crumbs, the page shown marked as the current one, and the button in place of those left out named "Show path".
pub struct Props {
    /// What a reader calls the region of navigation. `None` (the default) uses the localized `telar_components.breadcrumb` message.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// The most crumbs drawn, 2 or more: past it the first and the last `max_items - 1` stay, and a button in place of the others opens a menu of them. `None` (the default) draws every crumb that fits.
    #[props(some, default)]
    pub max_items: Option<usize>,
    /// How large the crumbs are drawn: their height, padding, words and separators, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What stands between two crumbs, never heard: a word, a slash, an icon. Not handed (the default), a chevron pointing toward the end of the line.
    #[props(default)]
    pub separator: Children,
    /// Amends the paint of the breadcrumb, its **principal surface**.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The crumbs, from the top of the path down to the page shown: [`breadcrumb_item`](crate::breadcrumb_item)s.
    #[props(default)]
    pub children: Children,
}

if props.max_items.is_some_and(|most| most < 2) {
    return Err(LayoutError::Engine(
    "a `breadcrumb` draws at least its first crumb and the page shown, so `max_items` is 2 or more".into(),
));
}
let size = props.size;
let list: RwSignal<Option<NodeId>> = signal(None);
let laid = signal(Rect::default());
let trail = BreadcrumbContext::new(list, laid, props.max_items, size, props.separator.clone());
let whole = {
    let trail = trail.clone();
    move || trail.whole().map_or(SizeDimension::Auto, SizeDimension::Px)
};
let label = {
    let label = props.label.clone();
    move || {
        label
            .as_ref()
            .map_or_else(|| strings::text(strings::BREADCRUMB), Reactive::get)
    }
};

[view]
row role:navigation a11y_label:(label()) align:center surface:props.style track_rect:laid
        width:(whole()) max_width:100% min_width:0
    row role:list track_node_id:list align:center shrink:1 min_width:0
        children props.children member_of:trail
