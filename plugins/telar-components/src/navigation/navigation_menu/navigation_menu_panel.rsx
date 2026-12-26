[logic]
use crate::navigation::navigation_menu::context::{
    NavigationMenuContext, NavigationPanelContext,
};
use crate::navigation::navigation_menu::navigation_menu::NavigationMenuTokens;
use crate::shared;
use telar::motion::Animated;
use telar::{Axis, LinkWatch, MemberId, NodeId, focus};

/// What a navigation menu's panel holds while it belongs to one item: the item's content, which slides in from the item's side as the panel moves to it from another, and where the keyboard enters the panel.
pub(crate) struct Props {
    /// The menu the panel is drawn for.
    pub menu: NavigationMenuContext,
    /// The item it belongs to.
    pub item: MemberId,
    /// Which side its content comes in from, along the bar's run: `1.0` from the end, where the item stands after the one the panel left, `-1.0` from the start, `0.0` where the panel has just opened.
    pub from: f32,
}

let menu = props.menu.clone();
let item = props.item;
let size = menu.0.size;
let orientation = menu.0.orientation;
let tokens = memo(NavigationMenuTokens::current);
let Some(panel) = menu.0.items.get(item).and_then(|entry| entry.panel) else {
    return Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?));
};
let controls = panel.controls;
let content: RwSignal<Option<NodeId>> = signal(None);
let distance = untrack(|| tokens.get().slide(size));
let forward = match (orientation, use_direction().is_rtl()) {
    (Axis::Horizontal, true) => -1.0,
    _ => 1.0,
};
let offset = Animated::new(props.from * forward * distance, shared::motion::following());
offset.retarget(0.0);
let faded = move || match distance > 0.0 {
    true => 1.0 - (offset.get().abs() / distance).min(1.0),
    false => 1.0,
};
let (shift_x, shift_y) = (
    move || {
        if orientation == Axis::Horizontal {
            offset.get()
        } else {
            0.0
        }
    },
    move || {
        if orientation == Axis::Vertical {
            offset.get()
        } else {
            0.0
        }
    },
);
let reach = move || {
    if let Some(node) = content.peek() {
        focus::focus_first_in(node);
    }
};
effect({
    let menu = menu.clone();
    move || {
        let (Some(node), Some(wanted)) = (content.get(), menu.0.reach.get()) else {
            return;
        };
        if wanted == item {
            untrack(|| {
                menu.0.reach.set(None);
                focus::pass_to_first_in(node);
            });
        }
    }
});
let label = panel.label.clone();
let held = {
    let context = NavigationPanelContext {
        panel: panel.clone(),
    };
    let watch = {
        let panel = panel.clone();
        LinkWatch::new(move |_| panel.put_away())
    };
    let content = panel.content.clone();
    let content = Children::new(move || content.build_with(context.clone()));
    Children::new(move || content.build_with(watch))
};

[view]
col role:group a11y_label:$label track_focus_id:controls reached_by:reach track_node_id:content
        pad:($tokens.pad(size)) translate_x:(shift_x()) translate_y:(shift_y()) opacity:(faded())
    children held
