[logic]
use std::rc::Rc;

use crate::collections::tree_view::tree::{Row, RowShape, Tree};
use crate::collections::tree_view::tree_actions::{TreeActionsProps, tree_actions};
use crate::collections::tree_view::tree_name::{TreeNameProps, tree_name};
use crate::collections::tree_view::tree_template::{TreeTemplateProps, tree_template};
use crate::controls::checkbox::checkbox_box::{CheckboxBoxProps, checkbox_box};
use crate::overlays::menu::context_menu::MenuPlace;
use crate::shared;
use crate::shared::collection::RowCell;
use crate::shared::disclosure_chevron::open_mark_or;
use crate::shared::rows::RowKey;
use crate::strings;
use crate::{SpinnerProps, spinner};
use telar::focus::{FocusId, ReachedBy};
use telar::{A11y, NodeId, Press, ReadSignal, Role, Toggled};

/// A row of a [`tree_view`](crate::tree_view) as its shape makes it: a tree's item, or, in a tree grid, a row of its node's cell and its action's.
///
/// A tree's item is named by its node's label and described by its detail, checked while the tree has checkboxes, and chosen by a press. A grid's row is named by the label too, and holds the cell of its node, which the cursor chooses the row from, then the cells of the controls the tree's action builds of the node, which a disabled node leaves as they are.
///
/// After the faint line under each open branch above it, at that branch's mark, it draws its own mark, or the spinner standing in for it while the branch's children load, or the empty column a leaf keeps so its label lines up with its siblings'; a press there opens or shuts the branch and moves the cursor to its row without choosing it. The checkbox is pressed apart from the row too: a reader hears a tree's row checked rather than the box, and in a tree grid, whose rows ARIA gives no check, a checkbox named by the node's label. Then comes what the tree's template builds of the node, or its label and its detail, in muted ink on a disabled node, unheard beside the row's name but for the field the name is edited in.
pub(crate) struct Props<K: RowKey> {
    /// The tree it is a row of.
    pub tree: Tree<K>,
    /// The row.
    pub row: ReadSignal<Rc<Row<K>>>,
}

let (tree, shown) = (props.tree, props.row);
let shape = shown.peek_with(|row| tree.shape_of(row));
let RowShape { level, branch, .. } = shape;
let id = shown.peek_with(|row| row.node.id.clone());
let stop = RowCell::content(id.clone());
let (state, places) = (tree.state, tree.state.places());
let (size, line) = (places.size(), places.line_height());
let room = tree.room;
let icon = shared::icon_size(size);
let label = Reactive::of(move || shown.with(|row| row.node.label.to_string()));
let detail =
    Reactive::of(move || shown.with(|row| row.node.detail.as_deref().map(str::to_string)));
let disabled = Reactive::of(move || shown.with(|row| row.node.disabled));
let open = {
    let id = id.clone();
    Reactive::of(move || tree.is_open(&id))
};
let expanded = branch.then_some(open);
let loading = {
    let id = id.clone();
    Reactive::of(move || branch && tree.is_loading(&id))
};
let checked = tree.checks.is_some().then(|| {
    let id = id.clone();
    Reactive::of(move || tree.check_of(&id).unwrap_or(Toggled::Off))
});
let selected = {
    let id = id.clone();
    move || state.selection().is_selected(&id)
};
let wash = {
    let id = id.clone();
    move |hovered: bool| tree.wash(&id, hovered)
};
let framed = tree.drag.is_some().then(|| {
    let id = id.clone();
    Handler::from(move |style: RectStyle, _: Rect| tree.framed(&id, style))
});
let naming = {
    let id = id.clone();
    Reactive::of(move || tree.is_naming(&id))
};
let ring = {
    let stop = stop.clone();
    move || state.shows_cursor(&stop).then(shared::focus_ring)
};
let reach = {
    let stop = stop.clone();
    move || state.reach(&stop)
};
let press = {
    let id = id.clone();
    move |press: Press| tree.press(&id, press.by)
};
let double_press = {
    let stop = stop.clone();
    move || state.double_press(&stop)
};
let context = tree.menu.is_some().then(|| {
    Handler::from(move |x: f32, y: f32| {
        state.take_focus();
        tree.ask_context(&shown.peek(), MenuPlace::At((x, y)));
    })
});
let toggle = {
    let id = id.clone();
    move |_: Press| {
        tree.toggle_id(&id);
        state.take_focus();
    }
};
let toggle_check = {
    let id = id.clone();
    move |_: Press| {
        tree.toggle_check_id(&id);
        state.take_focus();
    }
};
let node: RwSignal<Option<NodeId>> = signal(None);
let quiet = move || {
    let ink = if disabled.get() {
        shared::muted()
    } else {
        tree.around.with(|text| text.ink)
    };
    ink.with_alpha(ink.a * shared::QUIET_ALPHA)
};
let carried = move || {
    let drag = tree.drag.filter(|_| shape.carried)?;
    Some(drag.get().item(node, shown))
};
let held: RwSignal<Option<FocusId>> = signal(None);
state.built().track(stop.clone(), held);
let mark = {
    let own = Children::one(move || {
        let point = move || match open.get() {
            true => shared::Mark::ChevronDown,
            false => shared::Mark::ChevronForward,
        };
        shared::drawn_mark(size, shared::MarkBeside::Control, point, |text| {
            text.color.faded(shared::QUIET_ALPHA)
        })
    });
    open_mark_or(tree.open_mark, open, true, own)
};

[view]
if tree.is_grid()
    view cells
else
    view item

[view "item"]
row role:treeitem reached_by:reach a11y_label:$label described:$detail toggled:(selected()) checked:checked expanded:expanded busy:$loading
        positioned:(shown.with(|row| row.position)) disabled:$disabled keyboard_cursor:(ring())
        track_node_id:node track_focus_id:held on_press:press on_double_press:double_press on_context_menu:context drag_item:(carried())
        align:center shrink:0 height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
        pad_start:($room.indent_of(level.get())) pad_end:($room.pad_x) gap:($room.gap)
        fill:(wash(false)) radius:($room.radius) hover_style(fill:(wash(!$disabled))) surface:framed
    for above in 1..level.get()
        view guide with:(above)
    view caret
    view check
    view content

[view "cells"]
row role:(Role::TreeRow) reached_by:(reach.clone()) a11y_label:$label toggled:(selected()) expanded:expanded busy:$loading
        positioned:(shown.with(|row| row.position)) track_node_id:node on_context_menu:context drag_item:(carried())
        align:stretch shrink:0 height:(places.height()) min_height:(places.min_height()) pad_y:(places.pad_y())
        fill:(wash(false)) radius:($room.radius) hover_style(fill:(wash(!$disabled))) surface:framed
    for above in 1..level.get()
        view guide with:(above)
    row role:gridcell reached_by:reach a11y_label:$label described:$detail disabled:$disabled keyboard_cursor:(ring()) track_focus_id:held
            on_press:press on_double_press:double_press
            align:center grow:1 shrink:1 min_width:0 pad_start:($room.indent_of(level.get())) gap:($room.gap)
        view caret
        view check
        view content
    if !shape.is_new
        tree_actions tree:tree row:shown

[view "guide" with:(above: u32)]
box absolute input_transparent a11y:hidden inset_top:0 inset_bottom:0 width:(shared::border_width()) fill:(shared::border())
        inset_start:($room.indent_of(above) + icon / 2.0 - shared::border_width() / 2.0)

[view "caret"]
if branch
    row role:group a11y:hidden on_press:toggle width:(icon) height:(line) shrink:0 align:center justify:center
        if $loading
            row color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
                spinner label:(strings::text(strings::LOADING)) label_hidden:true size:size
        else
            children mark
else
    row width:(icon) height:(line) shrink:0

[view "check"]
if let Some(check) = checked
    if tree.is_grid()
        row role:checkbox reached_by:(ReachedBy::Control) toggled:$check a11y_label:$label on_press:toggle_check
                width:(icon) height:(line) shrink:0 align:center justify:center
            checkbox_box state:check size:size
    else
        row role:group a11y:hidden on_press:toggle_check width:(icon) height:(line) shrink:0 align:center justify:center
            checkbox_box state:check size:size

[view "content"]
row align:center gap:($room.gap) grow:1 shrink:1 min_width:0 a11y:((!$naming).then_some(A11y::Hidden))
        font_size:(size.text_scale())em color:($disabled.then(shared::muted))
    if tree.template.is_handed()
        tree_template tree:tree row:shown naming:naming
    else
        tree_name tree:tree row:shown
        if shown.with(|row| row.node.detail.is_some())
            text "{$detail.unwrap_or_default()}" shrink:0 text_wrap:nowrap font_size:(shared::CAPTION_RATIO)em color:(quiet())
