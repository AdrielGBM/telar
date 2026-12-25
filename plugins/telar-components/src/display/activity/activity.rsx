[logic]
use crate::shared;
use telar::{ControlSize, Membership, Role, on_cleanup, use_membership};

/// The membership an [`activity`] builds what it holds with, which each of its [`activity_item`](crate::activity_item)s joins: whether any of them has something before its label, so every one keeps that column and their labels line up, and, for an activity built inside one of its items, that it is nested.
#[derive(Clone, Membership)]
pub(crate) struct ActivityContext(RwSignal<usize>);

impl ActivityContext {
    /// Counts an item that has something before its label among the activity's, until the item is dropped.
    pub(crate) fn leads(&self) {
        let led = self.0;
        led.update(|count| *count += 1);
        on_cleanup(move || {
            if led.is_alive() {
                led.update(|count| *count -= 1);
            }
        });
    }

    /// Whether any item of the activity has something before its label now.
    pub(crate) fn led(&self) -> bool {
        self.0.get() > 0
    }
}

/// What happened, is happening or will, an [`activity_item`](crate::activity_item) each, in a column: an agent's steps, an audit log, a deploy's progress.
///
/// It has no role of its own: a reader hears its items in turn, as they would be read without it. Every item keeps the column before its label once one of them has something there, an icon or a spinner, so their labels line up. An activity set inside one of its items, in the `collapsible` that item opens, is indented by that column, so a summary opens into its steps and a step into its output, each step's icon under the label above it.
///
/// One that grows as the work happens sets `announced`, and is then a log, whose new items a reader hears once each as they are added, without moving where they are; a running item is heard as it changes whether or not the activity is announced.
pub struct Props {
    /// The items, in the order the work went: [`activity_item`](crate::activity_item)s, the [`collapsible`](crate::collapsible)s round those that open into more, and [`separator`](crate::separator)s.
    #[props(default)]
    pub children: Children,
    /// Whether the activity is a log that a reader hears each new item of once as it is added, for one that grows as work happens. Off (the default), it is read in its place.
    #[props(default)]
    pub announced: bool,
    /// How large the activity's own spacing is drawn: the gap between its items and, nested, its indent, as [`ControlSize`] works them out. Each item is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the column the items stand in, its **principal surface**: a frame round them, a rule along its start edge.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let nested = use_membership::<ActivityContext>().is_some();
let indent = move || match nested {
    true => shared::icon_size(size) + shared::gap_md(size),
    false => 0.0,
};
let role = props.announced.then_some(Role::Log);
let items = {
    let (children, context) = (props.children.clone(), ActivityContext(signal(0)));
    Children::new(move || children.build_with_membership(context.clone()))
};

[view]
col role:(role) gap:(shared::gap_xs(size)) pad_start:(indent()) surface:props.style
    children items
