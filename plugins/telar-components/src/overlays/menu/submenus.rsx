[logic]
use std::rc::Rc;

use crate::overlays::menu::menu_panel::Menu;
use crate::overlays::menu::submenu_panel::{SubmenuPanelProps, submenu_panel};
use crate::shared::rows::RowKey;

/// The panels a menu's submenus open, one for each branch on the open path, built as its branch opens and dropped as it shuts. Laid over the menu beside it: inside the row they hang off, they would scroll with the panel and be cut off at its edge.
pub(crate) struct Props<K: RowKey> {
    /// The menu open.
    pub menu: Rc<Menu<K>>,
}

let menu = props.menu;
let branches = {
    let menu = Rc::clone(&menu);
    move || {
        menu.state
            .open_path()
            .into_iter()
            .enumerate()
            .collect::<Vec<_>>()
    }
};

[view]
if menu.config.stands.follows_width()
    // Over the whole window each sheet covers, letting a press where no panel is through to the menu's own.
    box absolute:fill input_transparent
        view panels
else
    // From the corner each panel beside its row is placed from.
    box absolute inset_top:0 inset_start:0
        view panels

[view "panels"]
for (level, branch) in branches() key (*level, branch.clone())
    submenu_panel menu:(Rc::clone(&menu)) level:(level.peek() + 1) branch:(branch.peek())
