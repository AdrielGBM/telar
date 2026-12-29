[logic]
use crate::overlays::menu::bar::MenubarContext;
use crate::shared;
use crate::strings;
use telar::{Axis, CommandScope, Commands, ControlSize, NodeId, commands};

/// A bar of [`menu`](crate::menu)s, File, Edit and View, whose triggers are its items: a [`button`](crate::button) in each menu's `trigger` slot, written as a toolbar's are (`variant:ghost tone:ink`).
///
/// The bar is one stop in the tab order, and the cursor walks its items as a [`toolbar`](crate::toolbar)'s: the arrows along the bar, following the way it reads, Home and End to the first and the last, past a disabled one. Down, Enter or Space open the menu under the cursor, Down with the cursor on its first row, and Escape shuts it, the keyboard going back to its item. With a menu open, Left and Right move to the menu beside it, wrapping at either end, except on a row that opens a submenu, which they open and shut as in a lone menu; and the pointer reaching another item opens that one's menu at once, unless it is on its way into the menu open. One menu shows at a time. F10 brings the keyboard to the bar's first item from anywhere on the surface, shutting the menu open.
///
/// A reader hears a menu bar called by its `label`, its items as menu items that open a menu, each expanded while its menu shows and that menu called what it is; the item whose menu shows is drawn held, as a ghost toggle that is on.
pub struct Props {
    /// What the bar is for, the name a reader hears it by: "Editor", "Main".
    #[props(into)]
    pub label: Reactive<String>,
    /// Amends the paint of the bar — this component's **principal surface**: a band behind it, say. See [`telar::amend_surface`] for when a theme token is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The menus, laid out along the bar: [`menu`](crate::menu)s, each with a [`button`](crate::button) in its `trigger` slot.
    #[props(default)]
    pub children: Children,
}

/// What the keyboard asks of a bar from anywhere on the surface.
#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "menubar")]
enum BarCommand {
    #[command(label = strings::text(strings::MENU_BAR), keys("F10"))]
    Enter,
}

let node: RwSignal<Option<NodeId>> = signal(None);
let bar = MenubarContext::new(Axis::Horizontal, move || node.get());
let cursor = bar.cursor();
shared::acts_on_what_was_focused(node);
let enters = {
    let bar = bar.clone();
    commands(
        CommandScope::Surface,
        move |BarCommand::Enter: BarCommand| bar.enter(),
    )
};

[view]
col commands:enters
    box role:menubar walks:cursor track_node_id:node a11y_label:$props.label align:center surface:props.style
        row gap:(shared::gap_xs(ControlSize::Regular)) align:center
            children props.children member_of:bar
