[logic]
use std::rc::Rc;

use crate::overlays::menu::menu::MenuTokens;
use crate::overlays::menu::menu_panel::{Menu, MenuRowsProps, Panel, Stands, menu_rows};
use crate::shared;
use crate::shared::list_view::{ListViewProps, MenuFocus, list_view};
use crate::shared::panel_box::{PanelBoxProps, panel_box};
use crate::shared::rows::RowKey;
use crate::shared::search_field::{SearchFieldProps, search_field};
use crate::shared::search_status::{SearchStatusProps, search_status};
use telar::focus;

/// What a panel of a menu holds: its rows, under the field the menu is searched with on the first panel of one searched by typing, and what is said in their place while the search finds none.
pub(crate) struct Props<K: RowKey> {
    /// The menu open.
    pub menu: Rc<Menu<K>>,
    /// The panel, which receives where its parts stand as they are built.
    pub panel: Rc<Panel<K>>,
}

let (menu, panel) = (props.menu, props.panel);
let size = panel.size;
let (body, view, list, field, painted) = (
    panel.body,
    panel.view,
    panel.list,
    panel.field,
    panel.painted,
);
// A card has its own room round what it holds.
let on_card = match menu.config.stands {
    Stands::OnCard { max_height } if panel.level == 0 => Some(max_height),
    _ => None,
};
let pad = match on_card {
    Some(_) => 0.0,
    None => MenuTokens::current().pad(size),
};
let search = menu.search.clone().filter(|_| panel.level == 0);
let gap = match search {
    Some(_) => shared::gap_md(size),
    None => 0.0,
};
let matches = {
    let rows = panel.rows;
    Reactive::of(move || rows.with(|rows| rows.iter().any(|row| row.kind.is_stop())))
};
let searched = search.is_some();
let listed = move || !searched || matches.get();
let pointed = {
    let (menu, panel) = (Rc::clone(&menu), Rc::clone(&panel));
    Reactive::of(move || menu.pointed(&panel))
};
let cursor = Reactive::of(move || focus::node_of(pointed.get()?));
let keys = menu.keys();
let holds_keyboard = {
    let (menu, level) = (Rc::clone(&menu), panel.level);
    MenuFocus {
        pointed: Rc::new(move || pointed.get()),
        keys: Rc::clone(&keys),
        stop: Rc::new(move || menu.state.open_path().len() == level),
    }
};
let lead = {
    let panel = Rc::clone(&panel);
    Reactive::of(move || panel.lead(size))
};
let row_height = MenuTokens::current().row_height(size);
let paint = menu.config.paint();
let tallest = on_card;

[view]
panel_box pad:pad gap:gap floats:(on_card.is_none()) holds_stroke:(!menu.config.stands.follows_width()) track_node_id:body
    if let Some((query, searching)) = search.clone()
        search_field size:size query:query searching:searching matches:matches pointed:pointed list:list keys:(Rc::clone(&keys)) track_focus_id:field
    list_view size:size menu:(holds_keyboard) cursor:cursor paint:paint painted:painted listed:(listed())
            tallest:tallest track_viewport:view track_focus_id:list
        menu_rows menu:(Rc::clone(&menu)) panel:(Rc::clone(&panel))
    if let Some((_, searching)) = search
        col shown:(!matches.get())
            search_status size:size empty:(searching.empty) loading:(false) matches:matches lead:lead row_height:row_height
