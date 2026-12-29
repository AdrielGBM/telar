[logic]
use crate::EmptyContent;
use crate::collections::list::item::ListTokens;
use crate::collections::list::option_rows::{OptionRowsProps, option_rows};
use crate::collections::list::options::{Host, Options, Shape, list_keys};
use crate::collections::rows_handle::RowsHandle;
use crate::feedback::empty_state::rows_or_empty::{RowsOrEmptyProps, rows_or_empty};
use crate::shared::collection::{CollectionState, KeyboardOn};
use crate::shared::declared_rows::RowCollection;
use crate::shared::rows::{RowKey, RowPlaces};
use crate::shared::selection::{RowSelection, Selection};
use crate::shared::trigger::TriggerMember;
use telar::focus::FocusId;
use telar::{ControlSize, Key, NodeId, Role, ScrollViewport, Tone, use_direction_at};

/// A [`list`](crate::list) as its rows make it, built again as they make it something else: the control its rows stand in, and what it says while it has none.
pub(crate) struct Props<K: RowKey> {
    /// The rows, read reactively.
    pub rows: Reactive<RowCollection<K>>,
    /// What the list is to a reader.
    pub shape: Shape,
    /// The rows chosen.
    pub selection: Selection<K>,
    /// Told the key of a row acted on.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// What the application brings a row into view with.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
    /// The `trigger` slot the list stands in, if any.
    pub opener: TriggerMember,
    /// What stands in place of the mark saying a row opens something.
    pub open_mark: Template<Reactive<bool>>,
    /// How large the rows are drawn.
    pub size: ControlSize,
    /// Whether a row may run onto more lines than one.
    pub wrap: bool,
    /// What a reader calls the list.
    pub label: Reactive<String>,
    /// What the list shows while it has no rows.
    pub empty: EmptyContent,
}

let (rows, shape, size) = (props.rows, props.shape, props.size);
let row_height = ListTokens::current().row_height(size);
let view: RwSignal<Option<ScrollViewport>> = signal(None);
let state = CollectionState::new(
    move || rows.get(),
    RowSelection::new(props.selection),
    |_| true,
    RowPlaces::measured(view, size, row_height, props.wrap),
    props.on_activate,
);
let options = Options::new(
    state,
    Host::List(props.opener, props.open_mark),
    Reactive::default_to(|| Tone::Ink),
    shape,
);
let state = options.state;
state
    .places()
    .led_by(props.handle, move |key| options.sought(key));
let role = match shape {
    Shape::Options => Role::ListBox,
    Shape::Buttons => Role::Group,
    Shape::Cells => Role::Grid,
};
let multiple = state.selection().is_multiple();
let nothing = Reactive::of(move || !rows.get().iter().any(|row| row.kind.is_stop()));
let host: RwSignal<Option<NodeId>> = signal(None);
let list: RwSignal<Option<FocusId>> = signal(None);
effect(move || state.set_keyboard(list.get().map(KeyboardOn::Rows)));
let on_key = move |key: &Key| {
    host.peek()
        .is_some_and(|host| options.on_key(key, use_direction_at(host)))
};
let on_focus = move |now: bool| {
    if now {
        state.seed_cursor();
    }
};

[view]
rows_or_empty size:size nothing:nothing kept:row_height empty:(props.empty.clone()) track_node_id:host
    scroll grow:1 role:(role.clone()) reserve_bar multiselectable:(multiple) a11y_label:$props.label
            consumes_keys:(list_keys(multiple, shape) | options.columns.kept(state)) on_key:(move |key: &Key| on_key(key)) on_focus:on_focus
            focus_ring:(state.own_ring()) active_descendant:(state.cursor_control())
            track_viewport:view track_focus_id:list
        option_rows options:options
