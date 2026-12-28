[logic]
use std::rc::Rc;

use crate::shared;
use crate::shared::list_edge::{End, ListEdgeProps, edge_height, list_edge};
use crate::shared::popup::PanelPaint;
use telar::focus::{FocusId, Role};
use telar::{ControlSize, Key, NodeId, RwSignal, ScrollViewport, layout_signal, untrack};

/// How a menu's list holds the keyboard.
#[derive(Clone)]
pub(crate) struct MenuFocus {
    /// The row its cursor is on, which it points a reader at.
    pub(crate) pointed: Rc<dyn Fn() -> Option<FocusId>>,
    /// Answers a key, and says whether it did.
    pub(crate) keys: Rc<dyn Fn(&Key) -> bool>,
    /// Whether it is a Tab stop, read reactively: of a menu and the submenus open from it only the panel holding the keyboard is one.
    pub(crate) stop: Rc<dyn Fn() -> bool>,
}

/// The list in a panel, scrolling inside it as one control whose rows are not Tab stops, a strip over either end while there is more of it that way.
///
/// With `menu`, it is a menu, which takes the keyboard as it opens unless a search field over it does. It is called what the control opening it is, a menu button or a submenu row, which controls it, a context menu opened by none staying unnamed. Without one, it is a list box, announced and no Tab stop: focus stays on the control that opened it, which names it as what it controls and points into it itself.
pub(crate) struct Props {
    /// How large the list is drawn.
    pub size: ControlSize,
    /// How a menu's list holds the keyboard. `None` for a list box.
    #[props(some, default)]
    pub menu: Option<MenuFocus>,
    /// Whether a list box takes several of its options.
    #[props(default)]
    pub multiselectable: bool,
    /// Where the row the keyboard is on is drawn, while it is built: kept scrolled into view.
    pub cursor: Reactive<Option<NodeId>>,
    /// The panel's paint, which the strips at its ends are drawn in.
    pub paint: PanelPaint,
    /// The box that paint is painted on now.
    pub painted: RwSignal<Option<NodeId>>,
    /// Whether the list is in the panel: one searched by typing is taken out while the search finds none of its rows, and with it out of a reader's way and the order Tab walks.
    pub listed: Reactive<bool>,
    /// How tall it stands at most, past which it scrolls. `None` for as tall as the room its panel has.
    #[props(some, default)]
    pub tallest: Option<f32>,
    /// Receives the view the rows scroll in, before they are built.
    pub track_viewport: RwSignal<Option<ScrollViewport>>,
    /// Receives the list's own control.
    pub track_focus_id: RwSignal<Option<FocusId>>,
    /// The rows.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let (view, list, painted) = (props.track_viewport, props.track_focus_id, props.painted);
// Rows come and go as the list scrolls, and only the cursor's row moving to another is a reason to bring it back into view.
let cursor = memo(move || props.cursor.get());
effect(move || {
    let Some(view) = view.get() else {
        return;
    };
    view.rect().get();
    if let Some(node) = cursor.get() {
        // Clear of the strip an end wears while there is more that way, and never past the end, where that strip is gone.
        // Not followed: rows arriving are no reason to bring the cursor back into view.
        let max = untrack(|| view.max_offset_y()).unwrap_or(0.0);
        let margin = if max > 0.0 { edge_height(size) } else { 0.0 };
        view.reveal(node, margin);
        let (x, y) = view.peek_offset();
        if y > max {
            view.scroll_to(x, max);
        }
    }
});
let fill = {
    let paint = props.paint;
    Reactive::of(move || layout_signal(painted.get()?).map(|rect| paint.fill(rect.get())))
};
let max_height = props.tallest.map_or(SizeDimension::Auto, SizeDimension::Px);

[view]
col shrink:1 min_height:0 max_height:max_height shown:$props.listed
    if let Some(MenuFocus { pointed, keys, stop }) = props.menu.clone()
        // On top of its role's keys, a menu's list keeps Left and Right, which open a submenu and go back from one, Escape, which closes one or the menu, and the characters it finds a row by.
        // The cursor's row wears the ring while there is one, so the menu wears it only while its cursor rests on no row.
        scroll role:menu shrink:1 reserve_bar stop_while:(stop()) consumes_keys:(left right escape tab characters) on_key:(move |key: &Key| keys(key))
                focus_ring:(pointed().is_none().then(shared::focus_ring)) active_descendant:(pointed())
                track_viewport:view track_focus_id:list
            children props.children
    else
        scroll role:listbox presented shrink:1 reserve_bar multiselectable:(props.multiselectable)
                track_viewport:view track_focus_id:list
            children props.children
    list_edge view:view end:End::Top size:size fill:fill inset_top:0
    list_edge view:view end:End::Bottom size:size fill:fill inset_bottom:0
