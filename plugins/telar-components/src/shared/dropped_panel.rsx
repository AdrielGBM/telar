[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::collections::list::list::ListTokens;
use crate::collections::list::list_box::{Host, OptionRowsProps, Options, Shape, option_rows};
use crate::shared::collection::{CollectionState, KeyboardOn};
use crate::shared::dropdown::{
    Dropped, Dropping, Erased, Landing, SearchedBy, follow_query, land,
};
use crate::shared::list_view::{ListViewProps, list_view};
use crate::shared::panel_box::{PanelBoxProps, panel_box};
use crate::shared::popup::PanelPaint;
use crate::shared::rows::{RowKey, RowPlaces};
use crate::shared::search_field::{SearchFieldProps, search_field};
use crate::shared::search_status::{SearchStatusProps, search_status};
use crate::shared::selection::{RowSelection, Selection};
use crate::shared::{self};
use telar::focus::{self, FocusId};
use telar::{NodeId, RwSignal, ScrollViewport, untrack};

/// What a dropped list's panel holds, built each time it opens: its rows, as tall as they are up to the room the panel has, under the field they are searched with where it has one, and over what is said beside them.
pub(crate) struct Props<T: RowKey> {
    /// The choices, what they are drawn with and searched by, and what picking one does.
    pub dropping: Dropping<T>,
    /// What of it the control reads while it is open.
    pub dropped: Dropped<T>,
    /// Where the cursor lands.
    pub landing: Rc<Cell<Landing>>,
    /// The control it drops from, which keeps the keyboard unless the panel has a field of its own.
    pub control: RwSignal<Option<FocusId>>,
    /// The panel's paint.
    pub paint: PanelPaint,
    /// The box that paint is painted on now.
    pub painted: RwSignal<Option<NodeId>>,
}

let Dropping {
    size,
    rows,
    tone,
    selection,
    picking,
    searched,
    loading,
    ..
} = props.dropping;
let Dropped { shown, list, .. } = props.dropped;
let (control, landing) = (props.control, props.landing);
let multiselectable = matches!(selection, Selection::Many { .. });
let view: RwSignal<Option<ScrollViewport>> = signal(None);
let field: RwSignal<Option<FocusId>> = signal(None);
let row_height = untrack(|| ListTokens::current().row_height(size));
let state = CollectionState::new(
    move || rows(),
    RowSelection::new(selection),
    |_| true,
    RowPlaces::awaiting(view, size, row_height, false),
    None,
);
let (query, over, empty, erased, gap) = match searched {
    SearchedBy::Nothing => (None, None, None, Erased::First, shared::gap_xs(size)),
    SearchedBy::Control { query, empty } => (
        Some(query),
        None,
        Some(empty),
        Erased::Nowhere,
        shared::gap_xs(size),
    ),
    SearchedBy::Field { searching, keys } => {
        let (query, empty) = (signal(String::new()), searching.empty.clone());
        (
            Some(query),
            Some((query, searching, keys)),
            Some(empty),
            Erased::First,
            shared::gap_md(size),
        )
    }
};
let state = match query {
    Some(query) => state.searched(query, |rows, query| rows.search(query)),
    None => state,
};
let options = Options::new(state, Host::Dropped(picking), tone, Shape::Options);
let matches = {
    let options = Rc::clone(&options);
    Reactive::of(move || options.shows_any())
};
let pointed = {
    let options = Rc::clone(&options);
    Reactive::of(move || options.state.cursor_control())
};
let cursor = Reactive::of(move || focus::node_of(pointed.get()?));
let lead = {
    let options = Rc::clone(&options);
    Reactive::of(move || options.lead(size))
};
let says_empty = empty.is_some();
let says = move || loading.get() || (says_empty && !matches.get());
let built = {
    let options = Rc::clone(&options);
    Handler::from(move || {
        let keyboard = (field.peek().or(control.peek()))
            .expect("a list drops from a control that is built");
        options
            .state
            .set_keyboard(Some(KeyboardOn::Driver(keyboard)));
        land(&options, landing.get());
        follow_query(&options, erased);
        shown.set(Some(Rc::clone(&options)));
    })
};

[view]
panel_box pad:(shared::panel_pad(size)) gap:gap floats:true
    if let Some((query, searching, keys)) = over.clone()
        search_field size:size query:query searching:searching matches:matches pointed:pointed list:list keys:keys track_focus_id:field
    list_view size:size multiselectable:multiselectable cursor:cursor paint:(props.paint.clone()) painted:(props.painted) listed:matches
            track_viewport:view track_focus_id:list
        option_rows options:(Rc::clone(&options)) on_built:built
    col shown:(says())
        search_status size:size empty:(empty.clone()) loading:loading matches:matches lead:lead row_height:row_height
