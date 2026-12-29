[logic]
use std::rc::Rc;

use crate::overlays::menu::menu_list::{MenuListProps, menu_list};
use crate::overlays::menu::menu_panel::{Config, Menu, Placed, Spec, Spread};
use crate::overlays::menu::submenus::{SubmenusProps, submenus};
use crate::shared::opened_panel::{OpenedPanelProps, opened_panel};
use crate::shared::popup::PanelWidth;
use crate::shared::rows::RowKey;
use telar::NodeId;

/// A menu's panels as the overlay it opens in holds them: the first beside what it opened from or on a sheet, and the ones its submenus open over it, the keyboard taken onto the first, with its ring when the keyboard opened the menu, and kept on the deepest panel open, whose list answers the keys.
pub(crate) struct Props<K: RowKey> {
    /// The menu to open.
    pub spec: Spec<K>,
    /// What every panel of it is drawn and closed with.
    pub config: Rc<Config>,
    /// Where the first panel floats.
    pub anchored: Placed,
    /// How wide the first panel is while it floats.
    pub wide: PanelWidth,
    /// How much of the surface the layer spreads over.
    #[props(default = Spread::Surface)]
    pub spread: Spread,
    /// Receives the layer.
    #[props(default = signal(None))]
    pub track_panels: RwSignal<Option<NodeId>>,
}

let menu = Menu::open(props.spec, Rc::clone(&props.config))?;
let root = menu.root();
let (size, painted, panels) = (root.size, root.painted, props.track_panels);
menu.keep_keyboard(move || Some(vec![panels.get()?]));
let (anchored, wide) = (props.anchored, props.wide);
let (paint, close) = (props.config.paint(), props.config.close.clone());

[view]
box absolute:fill input_transparent:(props.spread == Spread::Panels) track_node_id:panels
    opened_panel size:size anchored:anchored wide:wide paint:paint dismiss:close track_painted:painted
        menu_list menu:(Rc::clone(&menu)) panel:(Rc::clone(&root))
    submenus menu:(Rc::clone(&menu))
