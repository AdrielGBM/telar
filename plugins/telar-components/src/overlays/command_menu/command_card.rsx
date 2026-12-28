[logic]
use std::rc::Rc;

use crate::overlays::command_menu::command_menu::CommandMenuTokens;
use crate::overlays::menu::menu_list::{MenuListProps, menu_list};
use crate::overlays::menu::menu_panel::{Config, Menu, Spec};
use crate::overlays::menu::submenus::{SubmenusProps, submenus};
use crate::shared;
use crate::shared::rows::RowKey;
use crate::shared::scrim::{Clear, Room};
use telar::{ControlSize, NodeId};

/// What a command menu shows while it is open: its card over the dimmed page, holding the field and the rows, and the panels its submenus open over it.
pub(crate) struct Props<K: RowKey> {
    /// The menu on the card.
    pub spec: Spec<K>,
    /// What its panels are drawn and closed with.
    pub config: Rc<Config>,
    /// What a reader calls the dialog.
    pub label: Reactive<String>,
    /// The width of the card its caller names, else the tokens'.
    #[props(some, default)]
    pub panel_width: Option<f32>,
    /// Amends the card's paint.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size: ControlSize = props.spec.size;
let panel_width = props.panel_width;
let tokens = memo(CommandMenuTokens::current);
let pad = shared::gap_md(size);
let room = Room::new();
let backdrop = room.backdrop();
let kept = memo(move || Clear::kept(backdrop.get()));
let width = move || {
    panel_width
        .unwrap_or_else(|| tokens.get().width(size))
        .min(room.inside(pad).width)
};
let menu = Menu::open(props.spec, props.config)?;
let root = menu.root();
let (body, card, corner): (_, _, RwSignal<Option<NodeId>>) =
    (root.body, root.painted, signal(None));
menu.keep_keyboard(move || Some(vec![body.get()?, corner.get()?]));

[view]
box absolute:fill
    col absolute:fill align:center justify:start track_node_id:backdrop
            pad_top:($kept.top + $tokens.inset_top(size)) pad_bottom:($kept.bottom + pad)
            pad_start:($kept.start + pad) pad_end:($kept.end + pad)
        col absolute:fill fill:(shared::overlay()) input_transparent presence:fade
        col width:(width()) min_height:0 pad:(pad) fill:(shared::surface()) stroke:(shared::border())
                stroke_width:(shared::border_width()) radius:($tokens.radius()) surface:(props.style.clone())
                role:dialog a11y_label:$props.label input_opaque track_node_id:card presence:(shared::motion::zooming())
            menu_list menu:(Rc::clone(&menu)) panel:(Rc::clone(&root))
    // No bigger than the corner it hangs from, so a press on the card under it reaches the card rather than landing on a layer that would take it for a press away.
    box absolute inset_top:0 inset_start:0 track_node_id:corner
        submenus menu:(Rc::clone(&menu))
