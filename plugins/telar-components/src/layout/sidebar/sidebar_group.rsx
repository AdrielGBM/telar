[logic]
use crate::layout::sidebar::context::SidebarContext;
use crate::layout::sidebar::sidebar_heading::{SidebarHeadingProps, sidebar_heading};
use crate::shared;
use crate::shared::trigger::TriggerContext;
use telar::{ControlSize, NodeId, focus};

/// [`sidebar_item`](crate::sidebar_item)s under one heading: its `label`, with what counts them in `trailing`, a [`tag`](crate::tag) with a name of its own, and an `action` at its end, a small [`button`](crate::button) with an icon that adds one, say, and what it holds under both.
///
/// `collapsible`, its heading is the button that opens and shuts it, its chevron, or what its `open_mark` holds, after the words. In a sidebar folded to icons the heading and what stands beside it are out of sight, and an open group shows its items' icons.
///
/// A reader hears a group named by its `label`, holding its items, and the heading of a collapsible one as a button, expanded or not and pointing at them. A `label_hidden` group is named so and draws no heading.
pub struct Props {
    /// What the group is of: its heading, and its name to a reader.
    #[props(into)]
    pub label: Reactive<String>,
    /// Draw no heading, for a group its items speak for. Off by default.
    #[props(default)]
    pub label_hidden: bool,
    /// Whether the heading opens and shuts the group. Off by default.
    #[props(default, excludes(label_hidden))]
    pub collapsible: bool,
    /// Whether a collapsible group is open, bound to a signal or a part of a value one holds. `None` (the default) keeps its own, starting open.
    #[props(some, into, default)]
    pub open: Option<Binding<bool>>,
    /// Runs with whether a collapsible group is open each time the person opens or shuts it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(bool)>>,
    /// How large its heading and gaps are drawn, as [`ControlSize`] works them out. Its items are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the box round the heading and the items, the group's **principal surface**.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What stands after the heading: a count in a `tag`. Nothing by default.
    #[props(default, excludes(label_hidden))]
    pub trailing: Children,
    /// A control at the end of the heading: a `button` with an icon, named for what it does to the group. Nothing by default.
    #[props(default, excludes(label_hidden))]
    pub action: Children,
    /// What stands in place of the mark saying a collapsible group opens, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Its items.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let collapsible = props.collapsible;
let context = SidebarContext::find();
let headed = !props.label_hidden;
let icons = memo(move || context.is_some_and(|context| context.shows_icons()));
let kept_open: Binding<bool> = props.open.unwrap_or_else(|| signal(true).into());
let open = match props.on_change {
    Some(on_change) => kept_open.on_set(move |open| on_change.run(*open)),
    None => kept_open,
};
let opener = TriggerContext::disclosure(open, Reactive::default());
let content = opener.controls();
let content_node: RwSignal<Option<NodeId>> = signal(None);
let reach = move || {
    if let Some(node) = content_node.peek() {
        focus::focus_first_in(node);
    }
};
let ever_open = signal(false);
effect(move || {
    if open.get() {
        ever_open.set_if_changed(true);
    }
});
let end = match (props.action.is_handed(), props.trailing.is_handed()) {
    (true, _) => shared::gap_xs(size),
    (false, true) => shared::gap_md(size),
    (false, false) => 0.0,
};
let heading = {
    let label = props.label.clone();
    Children::one(move || {
        sidebar_heading(
            SidebarHeadingProps::props()
                .label(label.clone())
                .size(size)
                .open_mark(props.open_mark)
                .build(),
        )
    })
};

[view]
if collapsible
    col min_width:0 gap:(shared::gap_xs(size)) surface:props.style
        view top
        col shown:$open role:group a11y_label:$props.label reached_by:reach track_focus_id:content track_node_id:content_node
                presence:(shared::motion::collapsing()) gap:(shared::gap_xs(size)) min_width:0
            if $ever_open
                children props.children
else
    col role:namedgroup a11y_label:$props.label min_width:0 gap:(shared::gap_xs(size)) surface:props.style
        if headed
            view top
        children props.children

[view "top"]
row align:center min_width:0 shown:(!$icons) gap:(shared::gap_xs(size)) pad_end:end
    if collapsible
        children heading member_of:opener
    else
        children heading
    children props.trailing
    children props.action
