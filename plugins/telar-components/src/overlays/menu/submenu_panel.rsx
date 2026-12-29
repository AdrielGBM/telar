[logic]
use std::rc::Rc;

use crate::overlays::menu::menu_list::{MenuListProps, menu_list};
use crate::overlays::menu::menu_panel::Menu;
use crate::shared::declared_rows::RowId;
use crate::shared::floating_panel::{FloatingPanelProps, floating_panel};
use crate::shared::opened_panel::{OpenedPanelProps, opened_panel};
use crate::shared::popup::PanelWidth;
use crate::shared::rows::RowKey;

/// The panel a branch of a menu opens, beside the row it opens from, or on a sheet stacked over its menu's.
pub(crate) struct Props<K: RowKey> {
    /// The menu the branch is in.
    pub menu: Rc<Menu<K>>,
    /// How many submenus deep the panel stands: 1 for a branch of the first panel.
    pub level: usize,
    /// The branch that opens it.
    pub branch: RowId<K>,
}

let (menu, level) = (props.menu, props.level);
let panel = menu.submenu(level, &props.branch);
let size = panel.size;
let anchored = menu.beside(level, &props.branch, size);
let wide = PanelWidth::AtLeast(menu.config.panel_width(size));
let paint = menu.config.paint();
let painted = panel.painted;
let shut = {
    let menu = Rc::clone(&menu);
    Handler::from(move || {
        while menu.state.open_path_now().len() >= level {
            menu.state.close_branch();
        }
    })
};

[view]
if menu.config.stands.follows_width()
    opened_panel size:size anchored:anchored wide:wide paint:paint dismiss:shut track_painted:painted
        menu_list menu:(Rc::clone(&menu)) panel:(Rc::clone(&panel))
else
    floating_panel anchored:anchored wide:wide paint:paint track_painted:painted
        menu_list menu:(Rc::clone(&menu)) panel:(Rc::clone(&panel))
