[logic]
use std::rc::Rc;
use std::time::Duration;

use crate::collections::list::item::{DETAIL_RATIO, ItemProps, ItemToggle, ListTokens, tint};
use crate::collections::list::options::{marked, place};
use crate::controls::switch::switch_track::{SwitchSize, SwitchTrackProps, switch_track};
use crate::overlays::menu::menu::MenuTokens;
use crate::overlays::menu::menu_panel::{Menu, Panel};
use crate::shared::declared_rows::{RowKind, ShownRow};
use crate::shared::hover::{HoverIntent, HoverTokens};
use crate::shared::row_leading::{RowLeadingProps, row_leading};
use crate::shared::rows::{RowKey, cursor_ring};
use crate::shared::sheet::Presentation;
use crate::shared::{self, Mark, MarkProps, mark, shown_chord};
use telar::focus::{self, FocusId};
use telar::{AnyCommand, HasPopup, NodeId, Press, ReadSignal, Role, untrack};

/// A row of a menu that runs a command, flips a state or opens a submenu, drawn from what its markup declares.
pub(crate) struct Props<K: RowKey> {
    /// The menu it is a row of.
    pub menu: Rc<Menu<K>>,
    /// The panel it stands in.
    pub panel: Rc<Panel<K>>,
    /// The row, an item or a branch.
    pub row: ReadSignal<ShownRow<K>>,
}

let (menu, panel, shown) = (props.menu, props.panel, props.row);
let row = shown.peek().row;
let item = row.item().ok_or_else(|| {
    telar::LayoutError::Engine(format!(
        "the row \"{}\" of a menu declares nothing a menu draws a row from: write it as an `item` or a `submenu`",
        row.text
    ))
})?;
let id = row.id.clone();
let level = panel.level;
let branch = row.kind == RowKind::Branch;
let toggle = menu.toggle_of(&id, &item);
let ItemProps {
    label,
    size,
    tone,
    leading,
    trailing,
    toggle: drawn_as,
    detail,
    command,
    ..
} = item;
let disabled = memo(move || shown.get().row.disabled);
let role = match (&toggle, drawn_as) {
    (None, _) => Role::MenuItem,
    (Some(_), ItemToggle::Radio) => Role::MenuItemRadio,
    (Some(_), _) => Role::MenuItemCheckBox,
};
let (switched, ticked) = match drawn_as {
    ItemToggle::Switch => (toggle, None),
    _ => (None, toggle),
};
let found_inside = level == 0 && row.parent.is_some();
let path = {
    let menu = Rc::clone(&menu);
    Reactive::of(move || menu.path_of(&shown.get().row))
};
let keys = command
    .clone()
    .map(|command| memo(move || command.shown_keys().map(|keys| shown_chord(&keys))));
let tokens = memo(ListTokens::current);
let ticks = panel.ticked;
let leads = panel.led;
let opens = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move || menu.state.open_path().contains(&id)
};
let expanded = branch.then(|| Reactive::of(opens.clone()));
let submenu = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move || branch.then(|| menu.submenu_list(level, &id)).flatten()
};
let wash = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move || {
        let lit = menu.state.is_cursor(&id) || (branch && opens());
        lit.then(|| menu.highlight(&tone))
    }
};
let ring = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move || {
        (menu.state.is_cursor(&id) && menu.shows_focus())
            .then(|| cursor_ring(&menu.config.tone))
    }
};
// The ink its label and what sits beside it are drawn in, `None` for the one the row inherits.
let ink = move || match disabled.get() {
    true => Some(shared::muted()),
    false => tint(&tone),
};
let matched = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move || {
        let color = tint(&menu.config.tone).unwrap_or_else(shared::accent);
        marked(menu.marks(&id), color)
    }
};
let node: RwSignal<Option<NodeId>> = signal(None);
let pointer = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    HoverIntent::new(
        Rc::clone(&panel.hover),
        |_: &HoverTokens| Duration::ZERO,
        move || node.peek(),
        move || menu.submenu_of(level, &id),
    )
};
let rested = pointer.shown_when(move |rested| rested && !disabled.get());
let pointed = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move || {
        untrack(|| {
            if !rested.get() || !menu.trail.moved() {
                return;
            }
            focus::pointer_took_over();
            menu.state.put_cursor(&id);
            // A submenu on a sheet would cover the row the pointer rests on, so there a branch opens only as it is pressed.
            if menu.presentation() != Presentation::Floating {
                return;
            }
            match branch {
                true => menu.state.shut_others_from(level, &id),
                false => menu.state.open_branch(level, &id),
            }
        });
    }
};
effect({
    let pointed = pointed.clone();
    move || {
        if rested.get() {
            pointed();
        }
    }
});
if branch {
    let lingered = pointer.held_for(rested, HoverTokens::submenu_delay);
    let (menu, id) = (Rc::clone(&menu), id.clone());
    effect(move || {
        if !lingered.get() {
            return;
        }
        untrack(|| {
            if menu.state.is_cursor(&id) && menu.presentation() == Presentation::Floating {
                menu.state.open_branch(level, &id);
            }
        });
    });
}
let hovered = {
    let pointer = Rc::clone(&pointer);
    move |over: bool| pointer.over_trigger(over)
};
let moved = move |_x: f32, _y: f32| {
    pointer.moved();
    pointed();
};
let press = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move |press: Press| menu.commit(level, &id, press.by)
};
let reach = {
    let (menu, id) = (Rc::clone(&menu), id.clone());
    move || menu.state.put_cursor(&id)
};
let held: RwSignal<Option<FocusId>> = signal(None);
menu.state.built().track(id.clone(), held);

// Announced without becoming a Tab stop: the menu is driven by arrows, so a reader can describe the open panel while Tab keeps treating it as one control.

[view]
row role:(role) reached_by:reach toggled:toggle expanded:expanded has_popup:(branch.then_some(HasPopup::Menu))
        controls:(submenu()) command:(command.clone()) positioned:(place(shown)) disabled:(disabled.get())
        keyboard_cursor:(ring()) track_node_id:node track_focus_id:held
        on_press:press on_hover:hovered on_pointer_move:moved
        align:center height:(MenuTokens::current().row_height(size)) pad_x:($tokens.pad_x(size)) gap:(shared::gap_md(size))
        fill:(wash()) radius:($tokens.radius()) color:(ink())
    // The tick is drawn for the eye; a reader hears the state instead, and the row keeps one name whether it is ticked or not.
    row width:(shared::icon_size(size)) shown:$ticks shrink:0 align:center justify:center a11y:hidden
        if let Some(on) = ticked
            if on.get()
                mark name:Mark::Check size:size
    row_leading kept:leads size:size
        children leading
    if found_inside
        view quiet with:(path)
    text "{label.get()}" spans:(matched()) grow:1 shrink:1 min_width:0 text_wrap:nowrap max_lines:1 ellipsis font_size:(size.text_scale())em
    if let Some(detail) = detail
        view quiet with:(detail)
    if let Some(keys) = keys
        if keys.with(Option::is_some)
            row dir:ltr shrink:0
                view quiet with:(Reactive::of(move || keys.get().unwrap_or_default()))
    children trailing
    if let Some(on) = switched
        row a11y:hidden
            switch_track on:(on.get()) measures:(SwitchSize::row(size))
    if branch
        row color:(shared::muted())
            mark name:Mark::ChevronForward size:size

[view "quiet" with:(words: Reactive<String>)]
text "{words.get()}" shrink:0 text_wrap:nowrap font_size:(size.text_scale() * DETAIL_RATIO)em color:(shared::muted())
