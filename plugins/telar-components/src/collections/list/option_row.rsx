[logic]
use crate::collections::list::item::{ItemProps, ListTokens, row_tone, tint};
use crate::collections::list::options::{
    Host, Options, PointerWatch, Shape, grid_place, place,
};
use crate::shared;
use crate::shared::collection::RowCell;
use crate::shared::declared_rows::ShownRow;
use crate::shared::row_cells::action_cells;
use crate::shared::row_detail::{RowDetailProps, row_detail};
use crate::shared::row_leading::{RowLeadingProps, row_leading};
use crate::shared::rows::RowKey;
use crate::shared::trigger::TriggerMember;
use crate::shared::{Mark, MarkProps, mark};
use telar::focus::{self, AccessAction, FocusId, ReachedBy};
use telar::{AlignItems, Clip, LayoutStyle, LinkTarget, Press, ReadSignal, Role};

/// The row of an item of a list, drawn and heard as the list's [`Shape`] says: an option of a list box, a button of a list in a `trigger` slot, or a row of a grid.
///
/// An option is named by its item's label and described by its detail, chosen by a press, placed among the rows of its group and said chosen; a button is said the current one of its set. A grid's row is named by the label too and says whether it is chosen and where it stands among the grid's rows, and holds the cell of its content, which the cursor chooses the row from, disabled with the item and holding the link of an item with a `to`, then, where the item has one, a cell for each control of its action, which a disabled item leaves as they are.
///
/// What it draws of its item is at the list's size, in the color its `tone` names where that is not `ink`: its leading column, its label taking the room the row has and broken as the list wraps, muted while it is disabled, the characters a search matched drawn strong, its detail after it, quiet, its trailing, the mark that says it drops something in a list set in a menu's trigger, and the arrow of a link that leaves the application. A reader hears the row by its label and detail, so none of it is heard.
pub(crate) struct Props<K: RowKey> {
    /// The list it is a row of.
    pub options: Options<K>,
    /// The row, an item.
    pub row: ReadSignal<ShownRow<K>>,
}

let (options, shown) = (props.options, props.row);
let row = shown.peek().row;
let id = row.id.clone();
let stop = RowCell::content(id.clone());
let ItemProps {
    label,
    detail,
    disabled,
    tone,
    leading,
    trailing,
    to,
    action,
    ..
} = options.item_of(&row)?;
let shape = options.shape;
let places = options.state.places();
let size = places.size();
let (leading, trailing) = (
    TriggerMember::slot(&leading),
    TriggerMember::slot(&trailing),
);
let (led, open_mark) = (options.led, options.open_mark(size));
let leaves = shape == Shape::Cells && to.as_ref().is_some_and(LinkTarget::leaves);
let acted = action.is_handed();
let actions = {
    let (id, action) = (id.clone(), TriggerMember::slot(&action));
    let beside = move || {
        LayoutStyle::row()
            .align(AlignItems::STRETCH)
            .shrink(0.0)
            .gap(shared::gap_sm(size))
            .pad_start(shared::gap_md(size))
            .pad_end(ListTokens::current().pad_x(size))
    };
    Children::one(move || {
        action_cells(options, &id, beside, |part| {
            action.build_with_membership(part)
        })
    })
};
let button = shape == Shape::Buttons;
let role = match button {
    true => Role::Button,
    false => Role::Option,
};
let wash = {
    let (id, tint) = (id.clone(), row_tone(tone, options.tone));
    move |hovered: bool| options.wash(&id, &tint, &disabled, hovered)
};
let chosen = {
    let id = id.clone();
    move || options.state.selection().is_selected(&id)
};
let toggled = (!button).then(|| Reactive::of(chosen.clone()));
let ring = {
    let stop = stop.clone();
    move || options.ring(&stop)
};
let reach = {
    let stop = stop.clone();
    move || options.state.reach(&stop)
};
let press = {
    let id = id.clone();
    move |press: Press| options.press(&id, press)
};
let double_press = {
    let stop = stop.clone();
    move || options.state.double_press(&stop)
};
let PointerWatch { hovered, moved } = options.follows_pointer(&stop);
let matched = {
    let id = id.clone();
    move || options.marks(&id)
};
// `None` for the ink the row inherits.
let ink = move || match disabled.get() {
    true => Some(shared::muted()),
    false => tint(&tone),
};
let link: RwSignal<Option<FocusId>> = signal(None);
let press_cell = {
    let press = press.clone();
    let links = to.is_some();
    move |by: Press| match link.peek().filter(|_| links) {
        Some(link) => {
            focus::perform(link, AccessAction::Activate);
        }
        None => press(by),
    }
};
let held: RwSignal<Option<FocusId>> = signal(None);
if let Host::List(opener, _) = options.host {
    opener.claim(held);
}
effect({
    let stop = stop.clone();
    move || {
        if let Some(control) = held.get() {
            options.state.built().track(stop.clone(), control);
        }
    }
});

[view]
if shape == Shape::Cells
    view cells
else
    view whole

[view "whole"]
row role:(role.clone()) reached_by:reach a11y_label:(label.get()) described:(detail.as_ref().map(Reactive::get)) positioned:((!button).then(|| place(shown))) toggled:toggled current:(button && chosen())
        disabled:(disabled.get()) keyboard_cursor:(ring()) track_focus_id:held
        on_press:press on_double_press:double_press on_hover:hovered on_pointer_move:moved
        align:center shrink:0 height:(places.height()) min_height:(places.min_height()) pad_x:(ListTokens::current().pad_x(size)) pad_y:(places.pad_y())
        fill:(wash(false)) radius:(ListTokens::current().radius()) hover_style(fill:(wash(true)))
    view content

[view "cells"]
row role:row reached_by:(reach.clone()) a11y_label:(label.get()) positioned:(grid_place(shown)) toggled:(chosen()) on_hover:hovered on_pointer_move:moved
        align:stretch shrink:0 height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
        fill:(wash(false)) radius:(ListTokens::current().radius()) hover_style(fill:(wash(true)))
    row role:gridcell reached_by:reach a11y_label:(label.get()) described:(detail.as_ref().map(Reactive::get))
            disabled:(disabled.get()) keyboard_cursor:(ring()) track_focus_id:held on_press:press_cell on_double_press:(double_press.clone())
            align:center grow:1 shrink:1 min_width:0 pad_start:(ListTokens::current().pad_x(size)) pad_end:(if acted { 0.0 } else { ListTokens::current().pad_x(size) })
            radius:(ListTokens::current().radius())
        if let Some(to) = to
            row role:group reached_by:(ReachedBy::Control) to:to a11y_label:(shared::link_name(label.get(), leaves)) current:(chosen())
                    on_press:press on_double_press:double_press track_focus_id:link
                    align:center grow:1 shrink:1 min_width:0
                view content
        else
            view content
    if acted
        children actions

[view "content"]
row align:center gap:(shared::gap_md(size)) grow:1 shrink:1 min_width:0 a11y:hidden
    row_leading kept:led size:size
        children leading
    text "{label.get()}" spans:(matched()) grow:1 shrink:1 min_width:0 text_wrap:(places.text_wrap()) font_size:(size.text_scale())em color:(ink()) clip:(Clip::both())
    if let Some(detail) = detail
        row_detail text:detail size:size
    children trailing
    children open_mark
    if leaves
        mark name:Mark::External size:size
