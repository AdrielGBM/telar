[logic]
use std::collections::HashSet;
use std::rc::Rc;

use crate::EmptyContent;
use crate::collections::rows_handle::RowsHandle;
use crate::collections::tree_view::tree::{
    BranchSelection, Checks, Nodes, Reach, Row, RowRoom, Tree, TreeKey, TreeLoader, TreeNode,
    TreeViewTokens, shown_rows, tree_keys,
};
use crate::collections::tree_view::tree_drag::{TreeDrag, TreeRows};
use crate::collections::tree_view::tree_names::TreeNames;
use crate::collections::tree_view::tree_rows::{TreeRowsProps, tree_rows};
use crate::feedback::empty_state::rows_or_empty::{RowsOrEmptyProps, rows_or_empty};
use crate::overlays::menu::context_menu::ContextMenuContext;
use crate::shared;
use crate::shared::collection::{CollectionState, KeyboardOn};
use crate::shared::row_cells::ActionColumns;
use crate::shared::rows::{RowKey, RowPlaces};
use crate::shared::selection::{RowSelection, Selection};
use telar::focus::FocusId;
use telar::{
    Binding, BoxText, ConsumedKeys, ControlSize, Key, NodeId, OwnerCell, Role, ScrollViewport,
    use_direction_at,
};

/// A tree of rows given as data, walked with the arrow keys, Home, End, Page Up, Page Down and type-ahead, and bound to a selection of one row or several, a set of open branches and, when given one, a set of checked rows, each named by the caller's own key `K`.
///
/// It fills the height its parent gives it and scrolls within it, building only the rows on screen and the row the keyboard's cursor is on, so a tree of thousands of nodes costs what a screenful does and a reader is pointed at the cursor's row wherever the view is scrolled. Every row stands at [`TreeViewTokens::row_height`] of the tree's size, unless [`wrap`](Self::wrap) lets rows grow: then each is measured once built, and stands at the row height until then.
///
/// A branch opening opens the height of the rows it shows, children loaded as it opens included, and shutting it shuts that height again, at the pace a [`collapsible`](crate::collapsible) keeps, the rows below moving along. The keyboard walks the rows at once meanwhile, a row shutting is out of reach, and a change of more rows than the view shows, every branch opened at once say, comes at once, as everything does under reduced motion.
///
/// A row draws its node's level as an indent, a faint guide under each open branch above it running down what it holds, a chevron on a branch, or what [`open_mark`](Self::open_mark) holds in its place, a checkbox while the tree has [`checked`](Self::checked), then what [`row`](Self::row) builds of the node, or its label and detail, muted on a disabled node, and at its end the control [`action`](Self::action) builds of it. A reader hears the row by its node's label, told its detail as a description, whether it is selected, open, checked, mixed included, and disabled, and where it sits; what the row draws after its checkbox is not heard. Handed an [`action`](Self::action), the tree is a tree grid: the row holds a cell named by its node's label, with the chevron, the checkbox and what the row draws, and the cell of the action, heard by the action's own name.
///
/// The keyboard walks a cursor over the rows, passing over disabled ones: Up and Down, Home and End, Page Up and Page Down, type-ahead on the labels, Right to open a branch or enter it and Left to shut it or climb out, the two swapped in right-to-left text. Enter, or a press, chooses the row the cursor is on, telling [`on_change`](Self::on_change) when that changes which rows are chosen, or opens or shuts it where branches are not chosen. Space toggles the row's check while the tree has checkboxes, and otherwise chooses as a press does. Bound to a [`Selection::Many`], the tree says it takes several rows, Space adds or takes away the row, and Shift, Ctrl (Command on a Mac) and Ctrl+A choose rows as [`Selection::Many`] says, Shift with Up, Down, Home, End, Page Up or Page Down choosing every row from the active one. Enter, or a second press on a row soon after the first, activates a row it chooses as well, telling [`on_activate`](Self::on_activate). In a tree grid the cursor keeps its cell from row to row: Right on a node's cell opens a shut branch and otherwise goes on to the action, Left comes back from the action and on a node's cell shuts or climbs as in a tree, Home and End go to the node's cell and the action, and Ctrl or Command with them to the first and the last row.
///
/// While it has no nodes, the tree shows an [`empty_state`](crate::empty_state) beside it, whose title a reader hears as a status, as [`empty`](Self::empty) says.
#[props(former(selected = selection, on_select = "write `on_change:`, or `on_activate:` for Enter and a double press", trailing = "draw it in the `row` and `action` slots", color = "the theme decides it"))]
pub struct Props<K: RowKey> {
    /// The nodes at the top level, each holding what is under it.
    #[props(into, default)]
    pub items: Reactive<Vec<TreeNode<K>>>,
    /// How large the rows are drawn: their height, padding, indent, chevron, checkbox and text, and the message shown while there are no nodes, as [`ControlSize`] works them out, the text of what [`row`](Self::row) builds included.
    #[props(default)]
    pub size: ControlSize,
    /// The nodes chosen, by key, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). `None` (the default) chooses one node at a time, kept by the tree itself.
    #[props(some, into, default)]
    pub selection: Option<Selection<K>>,
    /// Runs with the rows chosen, by key, each time the person changes which are: one at most in a [`Selection::One`], in the order they were chosen in a [`Selection::Many`]. A change written through `selection` by the app does not run it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Vec<K>)>>,
    /// The bound set of open branches, by node key. `None` (the default) is uncontrolled and starts with every branch shut. Shutting a branch shuts every branch beneath it too.
    #[props(some, into, default)]
    pub expanded: Option<Binding<HashSet<K>>>,
    /// Runs with the open branches, by node key, each time the tree changes which are: the person opening or shutting one (and every branch beneath it), a carried row held over a shut one, and a branch shut again because its children could not be loaded. A change written through `expanded` by the app does not run it.
    #[props(some, default)]
    pub on_expanded_change: Option<Handler<fn(HashSet<K>)>>,
    /// The bound set of checked nodes, by key, which turns the rows' checkboxes on: `None` (the default) draws none, unless [`on_checked_change`](Self::on_checked_change) is handed, which draws them over a set kept by the tree itself, starting empty. A leaf is checked while its key is in the set; a branch reads checked while everything under it is, unchecked while nothing is, and mixed otherwise, and its key is in the set while it reads checked. Checking a branch, by a press on its box or by Space, checks or unchecks it and everything under it; a mixed one is checked. Children loaded under a checked branch come checked.
    #[props(some, into, default)]
    pub checked: Option<Binding<HashSet<K>>>,
    /// Runs with the checked nodes, by key, each time the tree changes which are: the person checking or unchecking a row (and everything under it, and the branches above it as they then read), and children loaded under a checked branch coming checked. A change written through `checked` by the app does not run it. Turns the rows' checkboxes on.
    #[props(some, default)]
    pub on_checked_change: Option<Handler<fn(HashSet<K>)>>,
    /// How the children of a node that says they are not loaded ([`TreeChildren::Unloaded`]) are fetched, the first time it opens. `None` (the default) loads nothing, and such a node opens on nothing.
    #[props(some, default)]
    pub load: Option<TreeLoader<K>>,
    /// Fired with the key of a node acted on: Enter on its row, or a second press on it soon after a first, each choosing it alone. A disabled node is never activated, nor is a branch unless [`select_branches`](Self::select_branches) is [`Always`](BranchSelection::Always): Enter or a press opens or shuts it instead.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// Fired with the row a context menu is asked about, before the menu opens, so its rows can say what they act on. Inside the `target` of a [`context_menu`](crate::context_menu), a secondary press or a long press on a row, or the context-menu key or Shift+F10 on the row the keyboard is on, opens that menu, where it was pressed or under the row, and the row takes the keyboard cursor first, so it reads as the one the menu is about. Outside one, a secondary press is left to what is behind the tree.
    #[props(some, default)]
    pub on_context: Option<Handler<fn(TreeNode<K>)>>,
    /// Asked first about every key the tree hears, with the node the keyboard is on, and answering whether it took the key: the app's own commands, such as F2, Delete or Alt+↑, ahead of the tree's. It hears only the keys the tree keeps and those [`consumes_keys`](Self::consumes_keys) names. The tree walks only on bare arrows, Home, End, Page Up and Page Down, and bound to a [`Selection::Many`] on Shift with them, so any other combination with a modifier held is never the tree's.
    #[props(some, default)]
    pub on_key: Option<Handler<fn(TreeKey<K>) -> bool>>,
    /// The keys and chords [`on_key`](Self::on_key) answers on top of the tree's own: a key the tree keeps is offered to the handler first, and one neither keeps reaches neither, so an app's F2 or Delete is named here (`ConsumedKeys::function_key(2) | ConsumedKeys::DELETE`).
    #[props(default)]
    pub consumes_keys: ConsumedKeys,
    /// Which presses choose a branch, the rest opening or shutting it. [`BranchSelection::Always`] by default.
    #[props(default)]
    pub select_branches: BranchSelection,
    /// What a row draws of its node after its indent, chevron and checkbox, built for each row on screen from that row's node: an icon before the label, a tag after it, the label itself a [`tree_label`](crate::tree_label) in a tree whose nodes are renamed. Not handed (the default), a row draws its node's label and detail.
    #[props(default)]
    pub row: Template<TreeNode<K>>,
    /// What stands in place of the mark saying a branch opens and shuts, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. A press where it stands opens and shuts the branch, the mark left out or not, and the spinner of a branch loading what it holds stands there all the same. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// A control the caller acts on a row's node with, built for each row on screen from that row's node and set at the row's end: a "Show" toggle, a remove button. A tree handed one is a tree grid, each row a row of its node's cell and its action's, and stays the one Tab stop: the arrows reach the action, which a reader hears by its own name and Enter or Space presses. It brings its own name, behavior and pointer target, the whole of its cell pressing it; a press on it neither chooses the row nor moves the cursor. Not handed (the default), a row holds none.
    #[props(default)]
    pub action: Template<TreeNode<K>>,
    /// What the application brings a node into view with, by its key, moving neither the focus nor the selection: the branches it is under open for it, and one still loading is waited for. See [`RowsHandle`]. `None` (the default) leaves the view to the person and the keyboard.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
    /// How the nodes are renamed in their rows, and new ones named into being there: a field in the place of a node's label, opened by the application from a menu or from F2 heard by [`on_key`](Self::on_key). Its keys are the field's own while it is there, and what [`row`](Self::row) builds holds it where its [`tree_label`](crate::tree_label) stands. See [`TreeNames`]. `None` (the default) edits no name.
    #[props(some, default)]
    pub names: Option<TreeNames<K>>,
    /// How the rows take part in a [`DragSession`](telar::DragSession): carried between siblings and into branches, and taking payloads from any other widget of the session. `None` (the default) drags nothing and takes nothing.
    #[props(some, default)]
    pub drag: Option<TreeDrag<K>>,
    /// Whether a long label runs onto more lines instead of being cut off where its row ends, the row growing to hold it. Off (the default), every row is one row height tall, and nothing is measured.
    #[props(default)]
    pub wrap: bool,
    /// What a reader calls the tree: "Layers", "Files".
    #[props(into)]
    pub label: Reactive<String>,
    /// What the tree shows while it has no nodes: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as the last node goes. Nothing written (the default) shows one titled by the localized `telar_components.nothing_to_show` message.
    #[props(default)]
    pub empty: EmptyContent,
}

props.empty.check()?;
let (size, names, expanded_by, action) = (
    props.size,
    props.names,
    props.on_expanded_change,
    props.action,
);
let selection = RowSelection::new(Selection::heard(props.selection, props.on_change));
let expanded = shared::heard(
    props
        .expanded
        .unwrap_or_else(|| signal(HashSet::new()).into()),
    expanded_by,
);
let checked = match (props.checked, props.on_checked_change) {
    (None, None) => None,
    (checked, on_checked_change) => Some(shared::heard(
        checked.unwrap_or_else(|| signal(HashSet::new()).into()),
        on_checked_change,
    )),
};
let items = props.items;
let nodes = memo(move || Nodes::from(items.get()));
let shown = memo(move || {
    let nodes = nodes.get();
    let draft = names.and_then(|names| names.draft());
    expanded.with(|open| shown_rows(&nodes, open, draft.as_ref()))
});
let checks = checked.map(|checked| Checks::over(nodes, checked));
let row_height = TreeViewTokens::current().row_height(size);
let loading: RwSignal<HashSet<K>> = signal(HashSet::new());
let reach = Reach {
    nodes,
    shown,
    expanded,
    loading,
    names,
};
let view: RwSignal<Option<ScrollViewport>> = signal(None);
let places = RowPlaces::new(view, size, row_height, props.wrap).unfolding();
let drag = props.drag.as_ref().map(|drag| {
    OwnerCell::new(drag.bind(TreeRows {
        shown,
        expanded,
        places,
    }))
});
let grid = action.is_handed();
let columns = ActionColumns::new(move |row: &Rc<Row<K>>| grid && !row.is_new);
let select_branches = props.select_branches;
let chosen =
    move |row: &Rc<Row<K>>| select_branches != BranchSelection::Never || !row.node.is_branch();
let state = CollectionState::new(
    move || shown.get(),
    selection,
    chosen,
    places,
    props.on_activate,
);
let tree = Tree {
    shown,
    state: state.holding(move |row, part| columns.holds(row, part)),
    columns,
    expanded,
    checks,
    loading,
    load: props.load.map(OwnerCell::new),
    on_context: props.on_context,
    menu: telar::use_membership::<ContextMenuContext>(),
    on_key: props.on_key,
    select_branches,
    names,
    drag,
    template: props.row,
    action,
    open_mark: props.open_mark,
    room: memo(move || RowRoom::of(size)),
    around: signal(BoxText::initial()),
};
if let Some(menu) = tree.menu {
    menu.answers_keyboard(move || tree.keyboard_place());
}
if tree.load.is_some() {
    effect(move || tree.load_opened());
}
let host: RwSignal<Option<NodeId>> = signal(None);
let list: RwSignal<Option<FocusId>> = signal(None);
effect(move || tree.state.set_keyboard(list.get().map(KeyboardOn::Rows)));
let multiple = tree.state.selection().is_multiple();
let consumes_keys = props.consumes_keys;
let role = match grid {
    true => Role::TreeGrid,
    false => Role::Tree,
};
let on_key = move |key: &Key| {
    host.peek()
        .is_some_and(|host| tree.on_key(key, use_direction_at(host)))
};
let on_focus = move |now: bool| {
    if now {
        tree.state.seed_cursor();
    }
};
let nothing = Reactive::of(move || shown.with(|rows| rows.is_empty()));

[view]
rows_or_empty size:size nothing:nothing kept:row_height empty:(props.empty.clone()) track_node_id:host
    scroll grow:1 role:(role.clone()) reserve_bar multiselectable:(multiple) a11y_label:$props.label
            consumes_keys:(tree_keys(multiple, grid) | tree.columns.kept(tree.state) | consumes_keys) on_key:(move |key: &Key| on_key(key)) on_focus:on_focus
            focus_ring:(tree.state.own_ring()) active_descendant:(tree.state.cursor_control())
            track_viewport:view track_focus_id:list
        tree_rows tree:tree reach:reach handle:props.handle
