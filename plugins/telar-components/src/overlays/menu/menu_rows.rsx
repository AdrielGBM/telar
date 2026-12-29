[logic]
use std::rc::Rc;

use crate::collections::list::list_heading::{ListHeadingProps, list_heading};
use crate::collections::list::row_rule::{RowRuleProps, row_rule};
use crate::overlays::menu::menu_panel::{Menu, Panel};
use crate::overlays::menu::menu_row::{MenuRowProps, menu_row};
use crate::shared::declared_rows::RowKind;
use crate::shared::rows::RowKey;

/// The rows of a panel of a menu, windowed in the scroll they are built in: only those on screen, and the one it points a reader at wherever the view is. The cursor is put on the first as the menu opens where it is.
pub(crate) struct Props<K: RowKey> {
    /// The menu open.
    pub menu: Rc<Menu<K>>,
    /// The panel whose rows they are.
    pub panel: Rc<Panel<K>>,
}

let (menu, panel) = (props.menu, props.panel);
let places = panel.places;
let listed = {
    let (menu, panel) = (Rc::clone(&menu), Rc::clone(&panel));
    Reactive::of(move || panel.rows.get().shown_for(menu.state.query_text()))
};
let pointed = {
    let (menu, panel) = (Rc::clone(&menu), Rc::clone(&panel));
    move || menu.pointed_row(&panel)
};
if panel.level == 0 {
    menu.lead(&panel);
}

[view]
for shown in $listed key shown.key() virtual over:(places.keyed()) overscan:(places.overscan()) group:(shown.group()) keep:(pointed())
    match shown.peek().row.kind
        RowKind::Heading
            let size = shown.peek().row.item().map_or(panel.size, |item| item.size)
            let lead = { let panel = Rc::clone(&panel); Reactive::of(move || panel.lead(size)) }
            list_heading row:shown size:size lead:lead
        RowKind::Rule
            row_rule row:shown
        RowKind::Item | RowKind::Branch
            menu_row menu:(Rc::clone(&menu)) panel:(Rc::clone(&panel)) row:shown
