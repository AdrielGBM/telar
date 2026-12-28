//! [`tree_view`]: a hierarchy of rows, opened, closed and walked from the keyboard, chosen one or several at a time and checked, with only the rows on screen built.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::num::NonZeroU32;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, AlignItems, Border, BorderRadius, BoxText, ChildSlot, Children, ConsumedKeys,
    Container, Declared, Direction, DropPlace, FocusRing, Handler, JustifyContent, Key,
    LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle, Memo, NamedKey, Press, PressedBy,
    Props, Reactive, ReadSignal, Rect, RectStyle, Region, RowAlign, RwSignal, ShapeStyle, Sought,
    StyledContainer, Template, Text, TextLength, TextWrap, Toggled, Tone, Transform, batch,
    box_item, detached, effect,
    focus::{self, ReachedBy, Role, SetPosition},
    fragment_positional, layout_signal, memo, on_cleanup, owner_in_force, owner_is_alive, signal,
    spawn_future, untrack, use_direction_at, with_owner,
};

use super::tree_drag::{Dragging, TreeDrag, TreeRows};
use super::tree_names::{
    Draft, LabelHost, LabelRoom, NamedNode, TreeLabelContext, TreeNames, label_field,
    label_or_field,
};
use crate::EmptyContent;
use crate::collections::rows_handle::RowsHandle;
use crate::controls::checkbox::checkbox_box::{CheckboxBoxProps, checkbox_box};
use crate::feedback::spinner::spinner::{SpinnerProps, spinner};
use crate::overlays::menu::context_menu::{ContextMenuContext, MenuPlace, focused_rect};
use crate::shared;
use crate::shared::collection::{
    Collection, CollectionState, Ends, Entry, KeyboardOn, RowCell, RowPart,
};
use crate::shared::disclosure_chevron::open_mark_or;
use crate::shared::row_cells::{ActionColumns, CellRows, action_cells, corner_keys};
use crate::shared::rows::{
    Line, Overscan, RowKey, RowPlaces, RowState, row_wash, with_empty_state,
};
use crate::shared::selection::{Gesture, RowSelection, Selection, every_key};
use crate::strings;
use telar::{Binding, ControlSize};

const OVERSCAN: usize = 4;

/// A tree view's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the tree is built or painted, so a tree's rows stand at the height every other list's do.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TreeViewTokens {
    /// Height of a row at the regular size, scaled with the tree's own. `None` is [`metrics::row_height`](crate::metrics::row_height).
    pub row_height: Option<f32>,
    /// How far each level is set in from the one above it, likewise. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub indent: Option<f32>,
    /// Corner of a row's wash and its cursor. `None` is the theme's `radius_item`.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
    /// Space between a row's edges and what it shows, likewise. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_x: Option<f32>,
    /// Space between the tree's sides and its rows, so a row's wash stands clear of them as a menu's does of its panel, likewise. `None` is [`metrics::panel_pad`](crate::metrics::panel_pad).
    #[token(or = shared::panel_pad, scaled)]
    pub inset: Option<f32>,
}

impl TreeViewTokens {
    /// The height of a row of a tree of `size`, in whole pixels: a virtual list places the rows it has not built by multiplying it, and a fractional height drifts off the pixels layout snaps the built ones to.
    pub fn row_height(&self, size: ControlSize) -> f32 {
        crate::collections::list::list::scaled_row_height(self.row_height, size)
    }
}

/// A key a tree hears, as its `on_key` is asked about it.
#[derive(Clone, Debug)]
pub struct TreeKey<K> {
    /// The key pressed.
    pub key: Key,
    /// The node the keyboard is on, `None` in a tree with no rows.
    pub node: Option<TreeNode<K>>,
}

/// What is under a node of a tree: nothing, the nodes it holds, or nodes the tree's [`TreeLoader`] is to fetch the first time it opens.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TreeChildren<K> {
    /// A leaf: nothing to open.
    Leaf,
    /// A branch holding these nodes, which may be none: an empty folder still opens, and still takes what is dropped into it.
    Loaded(Arc<[TreeNode<K>]>),
    /// A branch whose nodes are not loaded yet, which the tree's [`TreeLoader`] fetches the first time it opens.
    Unloaded,
}

/// One node of a tree, as data: the key the selection, the open branches, the checks and a drop name it by, what it is called, and what is under it.
///
/// The children sit behind an `Arc`, so handing a whole tree to a signal or cloning one row out of it copies pointers rather than the hierarchy.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TreeNode<K> {
    /// Unique across the whole tree.
    pub id: K,
    /// What the row says, and the name a reader hears it by.
    pub label: Arc<str>,
    /// Quiet trailing text: a count, a status. A reader is told it as the row's description, after its name.
    pub detail: Option<Arc<str>>,
    /// Shown and drawn muted, but passed over by the keyboard, never chosen, checked, opened, shut or activated from its row, and a reader hears it disabled. What is under it stays as the tree's open set has it.
    pub disabled: bool,
    /// What is under it: nothing for a leaf, or a branch's nodes, loaded or not.
    pub children: TreeChildren<K>,
}

impl<K: RowKey> TreeNode<K> {
    /// A leaf named `id` saying `label`, with no detail, that can be chosen.
    pub fn new(id: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            detail: None,
            disabled: false,
            children: TreeChildren::Leaf,
        }
    }

    /// The node with `detail` as its quiet trailing text.
    pub fn with_detail(mut self, detail: impl Into<Arc<str>>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The node disabled, or not.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A branch holding `children`, which may be none.
    pub fn with_children(mut self, children: impl IntoIterator<Item = TreeNode<K>>) -> Self {
        self.children = TreeChildren::Loaded(children.into_iter().collect());
        self
    }

    /// A branch whose children are not loaded yet: the tree's [`TreeLoader`] fetches them the first time it opens.
    pub fn unloaded(mut self) -> Self {
        self.children = TreeChildren::Unloaded;
        self
    }

    /// Whether the node is a branch, something to open and to drop into, whether or not anything is under it yet.
    pub fn is_branch(&self) -> bool {
        !matches!(self.children, TreeChildren::Leaf)
    }

    /// The nodes under it: none for a leaf, for a branch with nothing in it yet, or for one not loaded.
    pub fn child_nodes(&self) -> &[TreeNode<K>] {
        match &self.children {
            TreeChildren::Loaded(children) => children,
            TreeChildren::Leaf | TreeChildren::Unloaded => &[],
        }
    }

    /// The key of every branch among `nodes` and under them, at any depth, parents before what they hold: what opening them all opens.
    pub fn branch_ids(nodes: &[TreeNode<K>]) -> Vec<K> {
        let mut ids = Vec::new();
        collect_branch_ids(nodes, &mut ids);
        ids
    }

    /// `nodes` with the node `id`, wherever it is, holding `children`: how an application puts what a [`TreeLoader`] fetched into the tree it hands the view.
    pub fn fill(
        nodes: &[TreeNode<K>],
        id: &K,
        children: impl IntoIterator<Item = TreeNode<K>>,
    ) -> Vec<TreeNode<K>> {
        let children: Arc<[TreeNode<K>]> = children.into_iter().collect();
        filled(nodes, id, &children)
    }
}

fn filled<K: RowKey>(
    nodes: &[TreeNode<K>],
    id: &K,
    children: &Arc<[TreeNode<K>]>,
) -> Vec<TreeNode<K>> {
    nodes
        .iter()
        .map(|node| {
            let mut node = node.clone();
            if node.id == *id {
                node.children = TreeChildren::Loaded(Arc::clone(children));
            } else if let TreeChildren::Loaded(within) = &node.children {
                node.children = TreeChildren::Loaded(filled(within, id, children).into());
            }
            node
        })
        .collect()
}

fn collect_branch_ids<K: RowKey>(nodes: &[TreeNode<K>], ids: &mut Vec<K>) {
    for node in nodes.iter().filter(|node| node.is_branch()) {
        ids.push(node.id.clone());
        collect_branch_ids(node.child_nodes(), ids);
    }
}

/// The key of `node` and of every node loaded under it, at any depth.
fn subtree_ids<K: RowKey>(node: &TreeNode<K>, ids: &mut Vec<K>) {
    ids.push(node.id.clone());
    for child in node.child_nodes() {
        subtree_ids(child, ids);
    }
}

/// How a [`tree_view`] fetches the children of a node that says they are not loaded yet ([`TreeChildren::Unloaded`]), the first time it opens.
///
/// `fetch` is asked, with the node, for a future of its children, awaited as [`spawn_future`] says: a request to a server, or [`run_on_worker`](telar::run_on_worker) around a read that blocks. A spinner stands in the node's chevron and a reader hears the row busy until it answers. What it answers is handed to `loaded` with the node's key: the application's tree stays the one the view shows, so `loaded` puts the children into it, [`TreeNode::fill`] doing the rewriting, and the row shows them open. A failed load, or one that panicked or was canceled, leaves the tree as it was and shuts the branch again, so opening it once more tries again; `loaded` is handed the error of a failed one to say so where the application tells of its failures.
///
/// A load belongs to where the loader was made, not to the view that asked for it: one made in the application's own state still hands `loaded` what it fetched once the tree is off the screen, and one made in a component stops with that component.
pub struct TreeLoader<K>(Rc<StartLoad<K>>);

type StartLoad<K> = dyn Fn(&TreeNode<K>, Asked<K>);

/// What a view does with what came of a load it asked for.
type Told<K> = dyn FnOnce(Option<&[TreeNode<K>]>);

/// The view waiting for one load, told what came of it once: the children, or none where the load failed or is dropped without an outcome, having panicked or been canceled.
struct Asked<K>(Option<Box<Told<K>>>);

impl<K> Asked<K> {
    fn new(told: impl FnOnce(Option<&[TreeNode<K>]>) + 'static) -> Self {
        Self(Some(Box::new(told)))
    }

    fn tell(mut self, children: Option<&[TreeNode<K>]>) {
        if let Some(told) = self.0.take() {
            told(children);
        }
    }
}

impl<K> Drop for Asked<K> {
    fn drop(&mut self) {
        if let Some(told) = self.0.take() {
            told(None);
        }
    }
}

impl<K> Clone for TreeLoader<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K: RowKey> TreeLoader<K> {
    /// A loader asking `fetch` for a future of a branch's children and handing what it answers to `loaded`.
    #[track_caller]
    pub fn new<F, E>(
        fetch: impl Fn(&TreeNode<K>) -> F + 'static,
        loaded: impl Fn(K, Result<Vec<TreeNode<K>>, E>) + 'static,
    ) -> Self
    where
        F: Future<Output = Result<Vec<TreeNode<K>>, E>> + 'static,
        E: 'static,
    {
        let made_at = Location::caller();
        let owner = owner_in_force();
        let loaded = Rc::new(loaded);
        Self(Rc::new(move |node, asked| {
            let id = node.id.clone();
            let loaded = Rc::clone(&loaded);
            let children = fetch(node);
            // One change: between the two, the branch would be neither loading nor hold what was loaded.
            let settle = move |outcome: Result<Vec<TreeNode<K>>, E>| {
                batch(|| {
                    asked.tell(outcome.as_deref().ok());
                    loaded(id, outcome);
                });
            };
            let start = || spawn_future(children, settle);
            match owner {
                Some(_) => with_owner(owner, start),
                None => detached(start),
            }
            .with_origin(made_at);
        }))
    }
}

/// Which presses choose a branch of a [`tree_view`], the rest opening or shutting it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum BranchSelection {
    /// Every one, as they choose a leaf: a branch opens from its mark or the arrow keys.
    #[default]
    Always,
    /// One with Ctrl (Command on a Mac) or Shift held, and Space, as a file explorer has it. A plain press, a tap or Enter opens or shuts the branch.
    WithModifier,
    /// None, for a tree whose selection only ever names a leaf.
    Never,
}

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
#[derive(Props)]
#[props(former(selected = selection, on_select = "write `on_change:`, or `on_activate:` for Enter and a double press", trailing = "draw it in the `row` and `action` slots", color = "the theme decides it"))]
pub struct TreeViewProps<K: RowKey> {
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

/// A tree of rows given as data, with expand and collapse, keyboard navigation, type-ahead, a bound selection of one or several rows, checks, children loaded on open and, given a [`TreeDrag`], rows carried and payloads taken.
pub fn tree_view<K: RowKey>(props: TreeViewProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let TreeViewProps {
        items,
        size,
        selection,
        on_change,
        expanded,
        on_expanded_change,
        checked,
        on_checked_change,
        load,
        on_activate,
        on_context,
        on_key,
        consumes_keys,
        select_branches,
        row,
        action,
        open_mark,
        handle,
        names,
        drag,
        wrap,
        label,
        empty,
    } = props;
    empty.check()?;
    let selection = RowSelection::new(Selection::heard(selection, on_change));
    let expanded = shared::heard(
        expanded.unwrap_or_else(|| signal(HashSet::new()).into()),
        on_expanded_change,
    );
    let checked = match (checked, on_checked_change) {
        (None, None) => None,
        (checked, on_checked_change) => Some(shared::heard(
            checked.unwrap_or_else(|| signal(HashSet::new()).into()),
            on_checked_change,
        )),
    };
    let nodes = memo(move || Nodes(Rc::new(items.get())));
    let shown = memo(move || {
        let nodes = nodes.get();
        let draft = names.and_then(|names| names.draft());
        expanded.with(|open| shown_rows(&nodes.0, open, draft.as_ref()))
    });
    let checks = checked.map(|checked| {
        let read = checked;
        let states = memo(move || {
            let nodes = nodes.get();
            read.with(|set| CheckStates::of(&nodes.0, set))
        });
        Checks {
            set: checked,
            states,
        }
    });
    let row_height = TreeViewTokens::current().row_height(size);
    let loading = signal(HashSet::new());
    let reach = Rc::new(Reach {
        nodes,
        shown,
        expanded,
        loading,
        names,
    });

    let menu = telar::use_membership::<ContextMenuContext>();
    let mut made: Option<Rc<Tree<K>>> = None;
    let scroll = LayoutScrollArea::new_with(fill(), |viewport| {
        let places = RowPlaces::new(viewport, size, row_height, wrap).unfolding();
        let leads = Rc::clone(&reach);
        places.led_by(handle, move |id| leads.sought(id));
        let drag = drag.map(|drag| {
            drag.bind(TreeRows {
                shown,
                expanded,
                places: places.clone(),
            })
        });
        let grid = action.is_handed();
        let columns = ActionColumns::new(move |row: &Rc<Row<K>>| grid && !row.is_new);
        let held = Rc::clone(&columns);
        let tree = Rc::new(Tree {
            shown,
            state: CollectionState::new(
                move || shown.get(),
                selection,
                move |row: &Rc<Row<K>>| {
                    select_branches != BranchSelection::Never || !row.node.is_branch()
                },
                places,
                on_activate,
            )
            .holding(move |row, part| held.holds(row, part)),
            columns,
            expanded,
            checks,
            loading,
            load,
            on_context,
            menu,
            on_key,
            select_branches,
            names,
            drag,
            template: row,
            action,
            open_mark,
        });
        if let Some(menu) = &tree.menu {
            let answering = Rc::downgrade(&tree);
            menu.answers_keyboard(move || answering.upgrade()?.keyboard_place());
        }
        if tree.load.is_some() {
            let loading = Rc::downgrade(&tree);
            effect(move || {
                if let Some(tree) = loading.upgrade() {
                    tree.load_opened();
                }
            });
        }
        if let Some(names) = names {
            follow_names(&tree, names, &reach);
        }
        made = Some(tree.clone());
        let source = {
            let tree = tree.clone();
            move || tree.shown.with(|rows| rows.to_vec())
        };
        let builds = tree.clone();
        let cursor = {
            let tree = tree.clone();
            move || {
                let rows = tree.state.entries();
                Some(rows[tree.state.at(&rows)?].node.id.clone())
            }
        };
        let rows = tree.state.places().clone().list(
            Overscan::Rows(OVERSCAN),
            source,
            |row: &Rc<Row<K>>| row.node.id.clone(),
            |_| None,
            move |row| build_row(&builds, row),
            cursor,
        )?;
        let list = rows.layout_node();
        let mut content = vec![box_item(rows)];
        if let Some(drag) = &tree.drag {
            Rc::clone(drag).register(list);
            content.push(drop_line(&tree, list)?);
            content.push(Rc::clone(drag).label()?);
        }
        let inset = Container::new(inset_box(size), content)?.styled_by(move || inset_box(size));
        Ok(box_item(inset))
    })?;
    let tree = made.expect("a scroll area builds its content before it returns");

    let multiple = tree.state.selection().is_multiple();
    let grid = tree.is_grid();
    let (seeding, keys, cursor, ringed, kept) = (
        tree.clone(),
        tree.clone(),
        tree.clone(),
        tree.clone(),
        tree.clone(),
    );
    let host = scroll.layout_node();
    let scroll = scroll
        .stop(match grid {
            true => Role::TreeGrid,
            false => Role::Tree,
        })
        .consumes_keys(move || {
            tree_keys(multiple, grid) | kept.columns.kept(&kept.state) | consumes_keys
        })
        .reserve_bar()
        .focus_ring(move || ringed.state.own_ring())
        .on_focus(move |now| {
            if now {
                seeding.state.seed_cursor();
            }
        })
        .active_descendant(move || cursor.state.cursor_control())
        .on_key(move |key: &Key| keys.on_key(key, use_direction_at(host)));
    let scroll = match tree.state.selection().is_multiple() {
        true => scroll.multiselectable(),
        false => scroll,
    };
    tree.state
        .set_keyboard(scroll.focus_id().map(KeyboardOn::Rows));
    let scroll = box_item(scroll.a11y_label(move || label.get()));
    with_empty_state(
        size,
        scroll,
        move || shown.with(|rows| rows.is_empty()),
        row_height,
        empty,
    )
}

fn fill() -> LayoutStyle {
    LayoutStyle::new().grow(1.0)
}

/// Only across: the virtual list places its rows from the content's top, so space above them would stand every row off where it reckons it is.
fn inset_box(size: ControlSize) -> LayoutStyle {
    LayoutStyle::column().pad_x(TreeViewTokens::current().inset(size))
}

/// The nodes as given. Equal only to itself, so the memo notifies on every new tree rather than comparing whole trees.
#[derive(Clone)]
struct Nodes<K>(Rc<Vec<TreeNode<K>>>);

impl<K> PartialEq for Nodes<K> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What a node is found in: the tree as given, the rows its open branches show, and the branches whose nodes are on their way.
struct Reach<K: RowKey> {
    nodes: Memo<Nodes<K>>,
    shown: Memo<ShownRows<K>>,
    expanded: Binding<HashSet<K>>,
    loading: RwSignal<HashSet<K>>,
    names: Option<TreeNames<K>>,
}

impl<K: RowKey> Reach<K> {
    /// The node `id`, one not made yet included: its row, or the branches to open for it to have one.
    fn sought(&self, id: &K) -> Sought<K> {
        if self.shown.with(|rows| rows.position(id).is_some()) {
            return Sought::Row(id.clone());
        }
        let draft = self.names.and_then(|names| names.draft());
        let under = draft
            .filter(|draft| draft.node.id == *id)
            .and_then(|draft| draft.under);
        let mut above = Vec::new();
        if self
            .nodes
            .with(|nodes| branches_over(&nodes.0, under.as_ref().unwrap_or(id), &mut above))
        {
            above.extend(under);
            let expanded = self.expanded;
            return Sought::Shut(Rc::new(move || {
                expanded.update(|open| open.extend(above.iter().cloned()));
            }));
        }
        match self.loading.with(HashSet::is_empty) {
            true => Sought::Gone,
            false => Sought::Coming,
        }
    }
}

/// Opens the field `names` is asked for once its node has a row, brought into view and kept built until the field closes, and lets go of it where the row does not come or goes; then puts the cursor on what the name given is of, wherever the application put it.
fn follow_names<K: RowKey>(tree: &Rc<Tree<K>>, names: TreeNames<K>, reach: &Rc<Reach<K>>) {
    let rows = tree.state.places().keyed::<K>();
    rows.keep_built(move || Vec::from_iter(names.at_hand()));
    let go_to = {
        let (rows, reach) = (rows.clone(), Rc::clone(reach));
        move |id: K| {
            let reach = Rc::clone(&reach);
            untrack(|| rows.go_to_sought(move || reach.sought(&id), RowAlign::Nearest, 0.0))
        }
    };
    effect({
        let go_to = go_to.clone();
        move || {
            let asked = names
                .asked
                .with(|asked| Some(asked.as_ref()?.of.id().clone()));
            if asked.is_some_and(|id| !go_to(id)) {
                names.let_go();
            }
        }
    });
    let shown = tree.shown;
    let opened_from = Rc::new(RefCell::new(None));
    effect({
        let (tree, opened_from) = (Rc::downgrade(tree), Rc::clone(&opened_from));
        move || {
            let (Some(asked), Some(tree)) = (names.asked.get(), tree.upgrade()) else {
                return;
            };
            let id = asked.of.id();
            let label = shown.with(|rows| Some(rows[rows.position(id)?].node.label.clone()));
            match label {
                Some(label) => {
                    if matches!(asked.of, NamedNode::Existing(_)) {
                        tree.put_cursor(id);
                    }
                    names.open(&asked, &label);
                    opened_from.replace(tree.state.cursor());
                }
                None if !rows.is_going() => names.let_go(),
                None => {}
            }
        }
    });
    effect(move || {
        let row = names
            .naming
            .editing(|of| shown.with(|rows| rows.position(of.id()).is_some()));
        if row == Some(false) {
            names.naming.cancel();
        }
    });
    let named: RwSignal<Option<(K, Option<RowCell<K>>)>> = signal(None);
    effect({
        let tree = Rc::downgrade(tree);
        move || {
            let Some(tree) = tree.upgrade() else {
                return;
            };
            if let Some(id) = names.naming.take_named() {
                named.set(Some((id, opened_from.take())));
            }
            let Some((id, stood)) = named.get() else {
                return;
            };
            let entries = tree.state.entries();
            let stands = stood
                .as_ref()
                .is_some_and(|at| entries.position(&at.row).is_some());
            let moved = stands && tree.state.cursor() != stood;
            if entries.position(&id).is_some() && !moved {
                tree.put_cursor(&id);
                if tree.state.holds_focus() {
                    go_to(id);
                }
            } else if !moved {
                return;
            }
            named.set(None);
        }
    });
    on_cleanup(move || {
        if names.asked.is_alive() {
            names.drop_all();
        }
    });
}

/// Whether the node `id` is among `nodes` or under them, `above` then holding every branch it is under, outermost first.
fn branches_over<K: RowKey>(nodes: &[TreeNode<K>], id: &K, above: &mut Vec<K>) -> bool {
    nodes.iter().any(|node| {
        if node.id == *id {
            return true;
        }
        above.push(node.id.clone());
        let holds = branches_over(node.child_nodes(), id, above);
        if !holds {
            above.pop();
        }
        holds
    })
}

/// One row the open branches show.
pub(super) struct Row<K> {
    pub(super) node: TreeNode<K>,
    pub(super) position: SetPosition,
    /// The row of the branch it is under, `None` at the top level.
    pub(super) parent: Option<usize>,
    /// Whether the node does not exist yet, its name being given in the row.
    pub(super) is_new: bool,
}

impl<K: PartialEq> PartialEq for Row<K> {
    fn eq(&self, other: &Self) -> bool {
        self.position == other.position
            && self.parent == other.parent
            && self.is_new == other.is_new
            && same_node(&self.node, &other.node)
    }
}

impl<K: Eq> Eq for Row<K> {}

/// Whether two readings of a node say the same, its children told by the hierarchy they sit in rather than walked: a row is compared on every change of the tree, and says nothing of what is under it but that it is there.
fn same_node<K: PartialEq>(a: &TreeNode<K>, b: &TreeNode<K>) -> bool {
    let children = match (&a.children, &b.children) {
        (TreeChildren::Loaded(a), TreeChildren::Loaded(b)) => Arc::ptr_eq(a, b),
        (TreeChildren::Leaf, TreeChildren::Leaf)
        | (TreeChildren::Unloaded, TreeChildren::Unloaded) => true,
        _ => false,
    };
    children
        && a.id == b.id
        && a.label == b.label
        && a.detail == b.detail
        && a.disabled == b.disabled
}

/// A node handed whole to what the tree's caller draws of it, which is built again as the node says something else.
#[derive(Clone)]
struct Handed<K>(TreeNode<K>);

impl<K: PartialEq> PartialEq for Handed<K> {
    fn eq(&self, other: &Self) -> bool {
        same_node(&self.0, &other.0)
    }
}

/// The rows the open branches show, in order.
pub(super) type ShownRows<K> = Collection<Rc<Row<K>>>;

/// The rows of `items` that the branches in `open` show, with `draft` first in the branch it is under while that shows.
pub(super) fn shown_rows<K: RowKey>(
    items: &[TreeNode<K>],
    open: &HashSet<K>,
    draft: Option<&Draft<K>>,
) -> ShownRows<K> {
    let mut rows = Vec::new();
    push_level(&mut rows, items, (open, draft), NonZeroU32::MIN, None);
    Collection::new(rows)
}

fn push_level<K: RowKey>(
    rows: &mut Vec<Rc<Row<K>>>,
    held: &[TreeNode<K>],
    showing: (&HashSet<K>, Option<&Draft<K>>),
    level: NonZeroU32,
    parent: Option<usize>,
) {
    let (open, draft) = showing;
    let branch = parent.map(|at| rows[at].node.id.clone());
    let new = draft.filter(|draft| draft.under == branch);
    let count = held.len() + usize::from(new.is_some());
    let Some(size) = NonZeroU32::new(count as u32) else {
        return;
    };
    let nodes = new.map(|draft| (&draft.node, true)).into_iter();
    let nodes = nodes.chain(held.iter().map(|node| (node, false)));
    for (i, (node, is_new)) in nodes.enumerate() {
        let at = rows.len();
        rows.push(Rc::new(Row {
            node: node.clone(),
            position: SetPosition {
                level,
                position: NonZeroU32::MIN.saturating_add(i as u32),
                size,
            },
            parent,
            is_new,
        }));
        if !is_new && node.is_branch() && open.contains(&node.id) {
            push_level(
                rows,
                node.child_nodes(),
                showing,
                level.saturating_add(1),
                Some(at),
            );
        }
    }
}

/// What every node's checkbox reads, worked out once per change to the tree or the checked set: a leaf's from the set, a branch's from what it holds.
pub(super) struct CheckStates<K>(Rc<HashMap<K, Toggled>>);

impl<K> Clone for CheckStates<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K> PartialEq for CheckStates<K> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<K: RowKey> CheckStates<K> {
    pub(super) fn of(nodes: &[TreeNode<K>], checked: &HashSet<K>) -> Self {
        let mut states = HashMap::new();
        for node in nodes {
            check_state(node, checked, &mut states);
        }
        Self(Rc::new(states))
    }

    pub(super) fn get(&self, id: &K) -> Toggled {
        self.0.get(id).copied().unwrap_or(Toggled::Off)
    }
}

/// `node`'s check, recorded with every one under it: its own place in `checked` while nothing is loaded under it, and otherwise checked while everything under it is, unchecked while nothing is, and mixed between.
fn check_state<K: RowKey>(
    node: &TreeNode<K>,
    checked: &HashSet<K>,
    states: &mut HashMap<K, Toggled>,
) -> Toggled {
    let children = node.child_nodes();
    let state = if children.is_empty() {
        Toggled::from(checked.contains(&node.id))
    } else {
        let mut held = children
            .iter()
            .map(|child| check_state(child, checked, states));
        let first = held.next().unwrap_or(Toggled::Off);
        held.fold(first, |all, next| match all == next {
            true => all,
            false => Toggled::Mixed,
        })
    };
    states.insert(node.id.clone(), state);
    state
}

/// A tree's checks: the caller's set, and what every node reads from it.
struct Checks<K: 'static> {
    set: Binding<HashSet<K>>,
    states: Memo<CheckStates<K>>,
}

impl<K: RowKey> Entry for Row<K> {
    type Key = K;
    type Bound = K;

    fn key(&self) -> &K {
        &self.node.id
    }

    fn text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.node.label)
    }

    fn disabled(&self) -> bool {
        self.node.disabled || self.is_new
    }
}

/// Whether what presses a row can only mean choosing it.
#[derive(Clone, Copy)]
enum Asking {
    Plainly,
    ToChoose,
}

impl Asking {
    /// What a press asks with the modifiers held now.
    fn of_press() -> Self {
        let modifiers = telar::modifiers();
        match modifiers.is_shift || modifiers.is_primary(telar::keyboard_convention()) {
            true => Self::ToChoose,
            false => Self::Plainly,
        }
    }
}

struct Tree<K: RowKey> {
    shown: Memo<ShownRows<K>>,
    state: CollectionState<Rc<Row<K>>, RowCell<K>>,
    expanded: Binding<HashSet<K>>,
    checks: Option<Checks<K>>,
    /// The branches whose children are being fetched.
    loading: RwSignal<HashSet<K>>,
    load: Option<TreeLoader<K>>,
    on_context: Option<Handler<fn(TreeNode<K>)>>,
    /// The context menu whose target the tree is in, which its rows open.
    menu: Option<ContextMenuContext>,
    on_key: Option<Handler<fn(TreeKey<K>) -> bool>>,
    select_branches: BranchSelection,
    names: Option<TreeNames<K>>,
    drag: Option<Rc<dyn Dragging<K>>>,
    template: Template<TreeNode<K>>,
    action: Template<TreeNode<K>>,
    open_mark: Template<Reactive<bool>>,
    columns: Rc<ActionColumns<Rc<Row<K>>>>,
}

impl<K: RowKey> CellRows<Rc<Row<K>>> for Tree<K> {
    fn cells(&self) -> &CollectionState<Rc<Row<K>>, RowCell<K>> {
        &self.state
    }

    fn actions(&self) -> &ActionColumns<Rc<Row<K>>> {
        &self.columns
    }
}

impl<K: RowKey> Tree<K> {
    /// Whether the rows are a tree grid's, each its node's cell and its action's: once the tree is handed an action, which ARIA keeps out of a tree's item.
    fn is_grid(&self) -> bool {
        self.action.is_handed()
    }

    /// Puts the cursor on the cell of the row `id` that says what the row says.
    fn put_cursor(&self, id: &K) {
        self.state.put_cursor(&RowCell::content(id.clone()));
    }

    /// Whether the name of the node `id` is being edited in its row.
    fn is_naming(&self, id: &K) -> bool {
        self.names.is_some_and(|names| names.is_editing(id))
    }

    /// What each row has for its label.
    fn label_room(self: &Rc<Self>) -> LabelRoom<K> {
        let places = self.state.places();
        let tree = Rc::downgrade(self);
        LabelRoom {
            names: self.names,
            wrap: places.text_wrap(),
            size: places.size(),
            line: places.line_height(),
            give_back: Rc::new(move || {
                if let Some(tree) = tree.upgrade() {
                    tree.state.take_focus();
                }
            }),
        }
    }

    fn is_open(&self, id: &K) -> bool {
        self.expanded.with(|open| open.contains(id))
    }

    fn is_loading(&self, id: &K) -> bool {
        self.loading.with(|loading| loading.contains(id))
    }

    fn check_of(&self, id: &K) -> Option<Toggled> {
        let checks = self.checks.as_ref()?;
        Some(checks.states.with(|states| states.get(id)))
    }

    /// Whether a payload let go now would land onto the row `id`.
    fn takes_drop_onto(&self, id: &K) -> bool {
        let Some(DropPlace::Inside(index)) = self.drag.as_ref().and_then(|drag| drag.place())
        else {
            return false;
        };
        self.shown
            .with(|rows| rows.get(index).is_some_and(|row| row.node.id == *id))
    }

    /// Does what `gesture` asks of the row at `index`, answering whether that is a press a second one activates the row after: chooses it as the gesture says, or opens or shuts it when it is a branch that `asking` does not choose. A disabled row is left as it is.
    fn act(
        &self,
        rows: &Collection<Rc<Row<K>>>,
        index: usize,
        gesture: Gesture,
        asking: Asking,
    ) -> bool {
        let row = &rows[index];
        if row.disabled() {
            return false;
        }
        if !row.node.is_branch() {
            return self.state.choose(rows, index, gesture);
        }
        match (self.select_branches, asking) {
            (BranchSelection::Always, _) => self.state.choose(rows, index, gesture),
            (BranchSelection::WithModifier, Asking::ToChoose) => {
                self.state.choose(rows, index, gesture);
                false
            }
            (BranchSelection::WithModifier, Asking::Plainly) | (BranchSelection::Never, _) => {
                self.toggle(rows, index);
                false
            }
        }
    }

    /// What a press on the row `id` does: [`act`](Self::act) on it as the modifiers held ask, its node's cell taking the cursor.
    fn press(&self, id: &K, by: PressedBy) {
        let stop = RowCell::content(id.clone());
        self.state.put_cursor(&stop);
        self.state.press(&stop, by, |rows, index, gesture| {
            self.act(rows, index, gesture, Asking::of_press())
        });
    }

    fn open(&self, id: &K) {
        self.expanded.update(|set| {
            set.insert(id.clone());
        });
    }

    /// Shuts `node` and every branch beneath it, so opening it again shows its children shut.
    fn shut(&self, node: &TreeNode<K>) {
        let within = TreeNode::branch_ids(std::slice::from_ref(node));
        self.expanded
            .update(|set| set.retain(|id| *id != node.id && !within.contains(id)));
    }

    /// Opens or shuts the branch at `index`, which takes the cursor.
    fn toggle(&self, rows: &[Rc<Row<K>>], index: usize) {
        let node = &rows[index].node;
        self.put_cursor(&node.id);
        match self.is_open(&node.id) {
            true => self.shut(node),
            false => self.open(&node.id),
        }
    }

    fn toggle_id(&self, id: &K) {
        let rows = self.state.entries();
        if let Some(index) = rows.position(id).filter(|&i| !rows[i].disabled()) {
            self.toggle(&rows, index);
        }
    }

    /// Starts loading every branch showing open whose children are not loaded and not already on their way, as an effect over the rows shown and the open set.
    fn load_opened(&self) {
        let Some(load) = &self.load else {
            return;
        };
        let rows = self.state.entries();
        let wanted: Vec<TreeNode<K>> = self.expanded.with(|open| {
            rows.iter()
                .filter(|row| row.node.children == TreeChildren::Unloaded)
                .filter(|row| open.contains(&row.node.id))
                .filter(|row| {
                    self.loading
                        .peek_with(|loading| !loading.contains(&row.node.id))
                })
                .map(|row| row.node.clone())
                .collect()
        });
        for node in wanted {
            self.loading.update(|loading| {
                loading.insert(node.id.clone());
            });
            let view = owner_in_force();
            let (loading, expanded) = (self.loading, self.expanded);
            let checked = self.checks.as_ref().map(|checks| checks.set);
            let id = node.id.clone();
            (load.0)(
                &node,
                Asked::new(move |children| {
                    if view.is_some_and(|view| !owner_is_alive(view)) {
                        return;
                    }
                    loading.update(|loading| {
                        loading.remove(&id);
                    });
                    match children {
                        Some(children) => {
                            if let Some(checked) = &checked
                                && checked.peek_with(|set| set.contains(&id))
                            {
                                let mut ids = Vec::new();
                                for child in children {
                                    subtree_ids(child, &mut ids);
                                }
                                checked.update(|set| set.extend(ids));
                            }
                        }
                        None => expanded.update(|open| {
                            open.remove(&id);
                        }),
                    }
                }),
            );
        }
    }

    /// Checks or unchecks the row at `index` and everything under it, a mixed one becoming checked, and then each branch above it as what it holds now reads. A disabled row is left as it is.
    fn toggle_check(&self, rows: &[Rc<Row<K>>], index: usize) {
        let Some(checks) = &self.checks else {
            return;
        };
        let row = &rows[index];
        if row.disabled() {
            return;
        }
        let on =
            telar::untrack(|| checks.states.with(|states| states.get(&row.node.id))) != Toggled::On;
        let mut within = Vec::new();
        subtree_ids(&row.node, &mut within);
        let mut above = Vec::new();
        let mut parent = row.parent;
        while let Some(at) = parent {
            above.push(&rows[at].node);
            parent = rows[at].parent;
        }
        checks.set.update(|set| {
            for id in within {
                match on {
                    true => set.insert(id),
                    false => set.remove(&id),
                };
            }
            for branch in above {
                let mut states = HashMap::new();
                match check_state(branch, set, &mut states) {
                    Toggled::On => set.insert(branch.id.clone()),
                    Toggled::Off | Toggled::Mixed => set.remove(&branch.id),
                };
            }
        });
    }

    fn toggle_check_id(&self, id: &K) {
        let rows = self.state.entries();
        if let Some(index) = rows.position(id) {
            self.put_cursor(id);
            self.toggle_check(&rows, index);
        }
    }

    fn ask_context(&self, row: &Row<K>, place: MenuPlace) {
        let Some(menu) = &self.menu else {
            return;
        };
        self.put_cursor(&row.node.id);
        if let Some(on_context) = &self.on_context {
            on_context.run(row.node.clone());
        }
        menu.ask(place);
    }

    /// Where a menu the context-menu key asks for opens: under the row the keyboard is on, or the first, which takes the cursor and is what the menu is about.
    fn keyboard_place(&self) -> Option<MenuPlace> {
        let rows = self.state.entries();
        let i = self.state.at(&rows).unwrap_or(0);
        let row = rows.get(i)?;
        self.state.move_to(&rows, i);
        let under = self.row_rect(&row.node.id).or_else(focused_rect)?;
        self.put_cursor(&row.node.id);
        if let Some(on_context) = &self.on_context {
            on_context.run(row.node.clone());
        }
        Some(MenuPlace::FromKeyboard(under))
    }

    fn row_rect(&self, id: &K) -> Option<Rect> {
        let node = focus::node_of(self.state.built().get(&RowCell::content(id.clone()))?)?;
        let laid = telar::layout_signal(node)?;
        Some(telar::anchor_rect(node, &laid))
    }

    fn on_key(&self, key: &Key, direction: Direction) -> bool {
        let rows = self.state.entries();
        let at = self.state.at(&rows);
        if let Some(on_key) = &self.on_key
            && on_key.run(TreeKey {
                key: key.clone(),
                node: at.map(|i| rows[i].node.clone()),
            })
        {
            return true;
        }
        if rows.is_empty() {
            return false;
        }
        if self.is_grid() {
            return self.cell_key(key, direction, &rows, at);
        }
        let modifiers = telar::modifiers();
        let multiple = self.state.selection().is_multiple();
        let held = modifiers.is_shift || modifiers.is_ctrl || modifiers.is_alt || modifiers.is_meta;
        let shift_only =
            modifiers.is_shift && !modifiers.is_ctrl && !modifiers.is_alt && !modifiers.is_meta;
        let ranging = multiple && shift_only && ranges(key);
        if held && walks(key) && !ranging {
            return false;
        }
        let (opens, shuts) = match direction {
            Direction::Rtl => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
            _ => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
        };
        let walk = |to: Option<usize>| {
            if let Some(to) = to {
                self.state.walk_to(&rows, to, at, ranging);
            }
        };
        match key {
            Key::Char('a' | 'A')
                if multiple && modifiers == telar::keyboard_convention().primary() =>
            {
                self.state.choose_all(&rows);
            }
            Key::Named(NamedKey::ArrowDown) => walk(rows.step(at, true, Ends::Stop)),
            Key::Named(NamedKey::ArrowUp) => walk(rows.step(at, false, Ends::Stop)),
            Key::Named(NamedKey::Home) => walk(rows.first()),
            Key::Named(NamedKey::End) => walk(rows.last()),
            Key::Named(NamedKey::PageDown) => walk(self.state.page(&rows, at, true)),
            Key::Named(NamedKey::PageUp) => walk(self.state.page(&rows, at, false)),
            Key::Named(named) if *named == opens => {
                let Some(i) = at.or_else(|| rows.first()) else {
                    return true;
                };
                let row = &rows[i];
                if !row.node.is_branch() {
                    walk(Some(i));
                } else if self.is_open(&row.node.id) {
                    let into = rows.get(i + 1).filter(|next| next.parent == Some(i));
                    walk(Some(into.map_or(i, |_| i + 1)));
                } else {
                    walk(Some(i));
                    self.open(&row.node.id);
                }
            }
            Key::Named(named) if *named == shuts => {
                let Some(i) = at.or_else(|| rows.first()) else {
                    return true;
                };
                let row = &rows[i];
                if row.node.is_branch() && self.is_open(&row.node.id) {
                    walk(Some(i));
                    self.shut(&row.node);
                } else {
                    let parent = row.parent.filter(|&parent| !rows[parent].node.disabled);
                    walk(Some(parent.unwrap_or(i)));
                }
            }
            // A space is a character only inside a query already under way.
            Key::Named(NamedKey::Space) if self.state.is_searching() => {
                self.state.seek(' ', &rows, at)
            }
            Key::Named(NamedKey::Space) => self.space(&rows, at),
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = at {
                    self.state.enter(&rows, i);
                }
            }
            // Ctrl or Meta makes a character a command rather than a query; Alt is how many layouts type one.
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.state.seek(*c, &rows, at)
            }
            _ => return false,
        }
        true
    }

    /// What Space does to the row at `at`: toggles its check while the tree has checkboxes, and otherwise acts on it as a press does, adding it to or taking it from a selection of several.
    fn space(&self, rows: &Collection<Rc<Row<K>>>, at: Option<usize>) {
        let Some(i) = at else {
            return;
        };
        if self.checks.is_some() {
            self.put_cursor(&rows[i].node.id);
            self.toggle_check(rows, i);
            return;
        }
        let gesture = match self.state.selection().is_multiple() {
            true => Gesture::of_space(telar::modifiers().is_shift),
            false => Gesture::Only,
        };
        self.act(rows, i, gesture, Asking::ToChoose);
    }

    /// What a key does to the rows of a tree grid, once the app's own [`on_key`](TreeViewProps::on_key) has left it: what it does to a tree's, the cursor keeping its cell, but across the rows, where it does what it does to a table walked as a grid. The arrow toward where a line reads on opens a shut branch from its node's cell and otherwise goes on to the next cell of the row, the action's controls each a cell of its own; the arrow back goes to the cell before, and from the node's cell shuts an open branch or climbs to the one above. Up and Down stop on a disabled row's action but not on its node's cell. Home and End go to the first cell of the row and the last, with Ctrl or Command to the first row and the last, Shift with those choosing every row passed over in a selection of several. Enter and Space press the control of an action's cell, which chooses nothing, and on the node's cell do what they do in a tree.
    fn cell_key(
        &self,
        key: &Key,
        direction: Direction,
        rows: &Collection<Rc<Row<K>>>,
        at: Option<usize>,
    ) -> bool {
        let modifiers = telar::modifiers();
        let multiple = self.state.selection().is_multiple();
        let part = self
            .state
            .cursor()
            .map_or(RowPart::Content, |stop| stop.part);
        if matches!(part, RowPart::Action(_))
            && self
                .columns
                .act(&self.state, key, self.state.is_searching())
        {
            return true;
        }
        let corner = !modifiers.is_alt
            && (modifiers.is_ctrl || modifiers.is_meta)
            && matches!(key, Key::Named(NamedKey::Home | NamedKey::End));
        let shift_only =
            modifiers.is_shift && !modifiers.is_ctrl && !modifiers.is_alt && !modifiers.is_meta;
        let vertical = matches!(
            key,
            Key::Named(
                NamedKey::ArrowDown | NamedKey::ArrowUp | NamedKey::PageUp | NamedKey::PageDown
            )
        );
        let ranging = multiple && modifiers.is_shift && ((vertical && shift_only) || corner);
        if walks(key) && !modifiers.is_plain() && !ranging && !corner {
            return false;
        }
        let (opens, shuts) = match direction {
            Direction::Rtl => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
            _ => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
        };
        let walk = |to: Option<(usize, RowPart)>| {
            if let Some((to, part)) = to {
                self.state
                    .walk_line(rows, Line::Entry(to), part, at, ranging);
            }
        };
        let columns = &self.columns;
        let here = at.or_else(|| rows.first());
        let edge = |last: bool| {
            here.and_then(|i| Some((i, columns.edge(&rows[i], last)?)))
                .or_else(|| columns.corner(rows, last))
        };
        match key {
            Key::Char('a' | 'A')
                if multiple && modifiers == telar::keyboard_convention().primary() =>
            {
                self.state.choose_all(rows);
            }
            Key::Named(NamedKey::ArrowDown) => {
                walk(columns.vertical(rows, at, part, true, Ends::Stop));
            }
            Key::Named(NamedKey::ArrowUp) => {
                walk(columns.vertical(rows, at, part, false, Ends::Stop));
            }
            Key::Named(NamedKey::PageDown) => {
                walk(columns.paged(&self.state, rows, at, part, true));
            }
            Key::Named(NamedKey::PageUp) => {
                walk(columns.paged(&self.state, rows, at, part, false));
            }
            Key::Named(NamedKey::Home) if corner => walk(columns.corner(rows, false)),
            Key::Named(NamedKey::End) if corner => walk(columns.corner(rows, true)),
            Key::Named(NamedKey::Home) => walk(edge(false)),
            Key::Named(NamedKey::End) => walk(edge(true)),
            Key::Named(named) if *named == opens => {
                let Some(i) = here else {
                    return true;
                };
                let node = &rows[i].node;
                if part == RowPart::Content && node.is_branch() && !self.is_open(&node.id) {
                    walk(Some((i, RowPart::Content)));
                    self.open(&node.id);
                } else {
                    walk(columns.beside(&rows[i], part, true).map(|next| (i, next)));
                }
            }
            Key::Named(named) if *named == shuts => {
                let Some(i) = here else {
                    return true;
                };
                let row = &rows[i];
                if let Some(back) = columns.beside(row, part, false) {
                    walk(Some((i, back)));
                } else if part == RowPart::Content
                    && row.node.is_branch()
                    && self.is_open(&row.node.id)
                {
                    walk(Some((i, RowPart::Content)));
                    self.shut(&row.node);
                } else {
                    let parent = row.parent.filter(|&parent| !rows[parent].node.disabled);
                    let climbed = match part {
                        RowPart::Content => Some(parent.unwrap_or(i)),
                        RowPart::Action(_) => parent,
                    };
                    walk(climbed.map(|to| (to, RowPart::Content)));
                }
            }
            Key::Named(NamedKey::Space) if self.state.is_searching() => {
                self.state.seek(' ', rows, at)
            }
            Key::Named(NamedKey::Space) => self.space(rows, at),
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = at {
                    self.state.enter(rows, i);
                }
            }
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.state.seek(*c, rows, at)
            }
            _ => return false,
        }
        true
    }
}

/// What a tree keeps on top of its role's keys: Page Up and Page Down, the characters it seeks a row by, in a tree choosing several A with the primary modifier alone held, which chooses every row, and in a tree grid Home and End with Ctrl or Command, which go to its first and its last row.
fn tree_keys(multiple: bool, grid: bool) -> ConsumedKeys {
    let corners = match grid {
        true => corner_keys(),
        false => ConsumedKeys::EMPTY,
    };
    ConsumedKeys::PAGING | ConsumedKeys::CHARACTERS | every_key(multiple) | corners
}

/// Whether `key` is one the tree walks its rows with, which it takes bare only, or with Shift where [`ranges`] says.
fn walks(key: &Key) -> bool {
    matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight)) || ranges(key)
}

/// Whether `key` walks up or down the rows, which Shift turns into choosing every row passed over.
fn ranges(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            NamedKey::ArrowDown
                | NamedKey::ArrowUp
                | NamedKey::Home
                | NamedKey::End
                | NamedKey::PageUp
                | NamedKey::PageDown
        )
    )
}

/// What decides how a row is built, which what it reads as it is drawn does not.
#[derive(Clone, Copy, PartialEq)]
struct RowShape {
    level: NonZeroU32,
    branch: bool,
    /// Whether the tree's drag session carries the node.
    carried: bool,
    /// Whether the node does not exist yet, so there is nothing to act on.
    is_new: bool,
}

/// One row as it is built: the key it is known by, its shape, and what it says now.
struct BuiltRow<K: 'static> {
    id: K,
    shape: RowShape,
    shown: ReadSignal<Rc<Row<K>>>,
}

impl<K: RowKey> BuiltRow<K> {
    /// `read` of the row as it now stands, for a box to follow.
    fn reads<T>(&self, read: impl Fn(&Row<K>) -> T + 'static) -> impl Fn() -> T + 'static {
        let shown = self.shown;
        move || shown.with(|row| read(row))
    }
}

/// The row `shown` reads, built again only as it moves to another level, becomes a branch or stops being one, or comes to be carried.
fn build_row<K: RowKey>(
    tree: &Rc<Tree<K>>,
    shown: ReadSignal<Rc<Row<K>>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let id = shown.peek_with(|row| row.node.id.clone());
    let shape = {
        let drag = tree.drag.clone();
        move || {
            shown.with(|row| RowShape {
                level: row.position.level,
                branch: row.node.is_branch(),
                carried: !row.is_new && drag.as_ref().is_some_and(|drag| drag.carries(&row.node)),
                is_new: row.is_new,
            })
        }
    };
    let tree = tree.clone();
    let held = Region::swapping(LayoutStyle::column().shrink(0.0), shape, move |shape| {
        let id = id.clone();
        formed_row(&tree, &BuiltRow { id, shape, shown })
    })?;
    Ok(box_item(held))
}

/// A row of the tree: a tree's item, or, in a tree grid, a row of its node's cell and its action's.
fn formed_row<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let built = match tree.is_grid() {
        true => cell_row(tree, row)?,
        false => tree_item(tree, row)?,
    };
    let built = match row.shape.branch {
        true => {
            let (open, loading) = (
                (tree.clone(), row.id.clone()),
                (tree.clone(), row.id.clone()),
            );
            built
                .expanded(move || open.0.is_open(&open.1))
                .busy(move || loading.0.is_loading(&loading.1))
        }
        false => built,
    };
    // A tree grid's row leaves its action as it is: only its node's cell is disabled.
    let built = match tree.is_grid() {
        true => built,
        false => built.disabled(row.reads(|row| row.node.disabled)),
    };
    let built = built
        .toggled(selected(tree, &row.id))
        .positioned_by(row.reads(|row| row.position))
        .maybe_on_context_menu(tree.menu.is_some().then(|| {
            let (tree, shown) = (tree.clone(), row.shown);
            Handler::from(move |x: f32, y: f32| {
                tree.state.take_focus();
                tree.ask_context(&shown.peek(), MenuPlace::At((x, y)));
            })
        }));
    let built = match &tree.drag {
        Some(drag) if row.shape.carried => Rc::clone(drag).item(built, row.shown),
        _ => built,
    };
    Ok(box_item(built))
}

/// The item of a tree: named by its node's label and described by its detail, checked while the tree has checkboxes, and chosen by a press.
fn tree_item<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<StyledContainer, LayoutError> {
    let id = row.id.clone();
    let stop = RowCell::content(id.clone());
    let level = row.shape.level;
    let mut parts = guides(tree, level)?;
    parts.push(caret(tree, row)?);
    if tree.checks.is_some() {
        parts.push(check_box(tree, row)?);
    }
    parts.push(content(tree, row)?);
    let built = StyledContainer::new(
        row_box(level, tree.state.places()),
        paint(tree, &id, || false),
        parts,
    )?
    .hover_style(paint(tree, &id, row.reads(|row| !row.node.disabled)))
    .keyboard_cursor(ring(tree, &stop))
    .presented(Role::TreeItem, reach(tree, &stop))
    .a11y_label(row.reads(|row| row.node.label.to_string()))
    .described(row.reads(|row| row.node.detail.as_deref().map(str::to_string)))
    .on_press(press(tree, &id))
    .on_double_press(double_press(tree, &stop));
    let built = match &tree.checks {
        Some(_) => {
            let (tree, id) = (tree.clone(), id.clone());
            built.checked(move || tree.check_of(&id).unwrap_or(Toggled::Off))
        }
        None => built,
    };
    if let Some(focus_id) = built.focus_id() {
        tree.state.built().track(stop, focus_id);
    }
    Ok(built)
}

/// The row of a tree grid, named by its node's label: the cell of its node, which the cursor chooses the row from, indented to its level and holding its chevron, checkbox and what the row draws, described by the node's detail, then the cell of the control the tree's action builds of the node.
fn cell_row<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<StyledContainer, LayoutError> {
    let id = row.id.clone();
    let stop = RowCell::content(id.clone());
    let size = tree.state.places().size();
    let mut parts = vec![caret(tree, row)?];
    if tree.checks.is_some() {
        parts.push(check_box(tree, row)?);
    }
    parts.push(content(tree, row)?);
    let level = row.shape.level;
    let node_box = move || {
        LayoutStyle::row()
            .align(AlignItems::CENTER)
            .grow(1.0)
            .shrink(1.0)
            .min_width(0.0)
            .pad_start(indent_of(level, size))
            .gap(shared::gap_sm(size))
    };
    let node = StyledContainer::new(node_box(), |_| RectStyle::default(), parts)?
        .styled_by(node_box)
        .keyboard_cursor(ring(tree, &stop))
        .disabled(row.reads(|row| row.node.disabled))
        .presented(Role::GridCell, reach(tree, &stop))
        .a11y_label(row.reads(|row| row.node.label.to_string()))
        .described(row.reads(|row| row.node.detail.as_deref().map(str::to_string)))
        .on_press(press(tree, &id))
        .on_double_press(double_press(tree, &stop));
    if let Some(focus_id) = node.focus_id() {
        tree.state.built().track(stop.clone(), focus_id);
    }
    let mut cells = guides(tree, level)?;
    cells.push(box_item(node));
    if !row.shape.is_new {
        cells.push(action(tree, row)?);
    }
    let places = tree.state.places().clone();
    let row_box = move || places.sized(LayoutStyle::row().align(AlignItems::STRETCH).shrink(0.0));
    Ok(
        StyledContainer::new(row_box(), paint(tree, &id, || false), cells)?
            .styled_by(row_box)
            .hover_style(paint(tree, &id, row.reads(|row| !row.node.disabled)))
            .presented(Role::TreeRow, reach(tree, &stop))
            .a11y_label(row.reads(|row| row.node.label.to_string())),
    )
}

/// The cells of the controls the tree's action builds of the row's node.
fn action<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = tree.state.places().size();
    let shape = move || {
        LayoutStyle::row()
            .align(AlignItems::STRETCH)
            .shrink(0.0)
            .gap(shared::gap_sm(size))
            .pad_start(shared::gap_sm(size))
            .pad_end(TreeViewTokens::current().pad_x(size))
    };
    let tree = tree.clone();
    let held = Region::swapping(
        LayoutStyle::row().align(AlignItems::STRETCH).shrink(0.0),
        row.reads(|row| Handed(row.node.clone())),
        move |Handed(node)| {
            let id = node.id.clone();
            action_cells(&tree, &id, shape, |part| {
                tree.action.build_with_membership(node, part)
            })
        },
    )?;
    Ok(box_item(held))
}

fn paint<K: RowKey>(
    tree: &Rc<Tree<K>>,
    id: &K,
    hovered: impl Fn() -> bool + 'static,
) -> impl Fn(Rect) -> RectStyle + 'static {
    let (tree, id) = (tree.clone(), id.clone());
    move |_| row_paint(&tree, &id, hovered())
}

fn selected<K: RowKey>(tree: &Rc<Tree<K>>, id: &K) -> impl Fn() -> bool + 'static {
    let (tree, id) = (tree.clone(), id.clone());
    move || tree.state.selection().is_selected(&id)
}

fn press<K: RowKey>(tree: &Rc<Tree<K>>, id: &K) -> impl Fn(Press) + 'static {
    let (tree, id) = (tree.clone(), id.clone());
    move |press: Press| tree.press(&id, press.by)
}

fn double_press<K: RowKey>(tree: &Rc<Tree<K>>, stop: &RowCell<K>) -> impl Fn() + 'static {
    let (tree, stop) = (tree.clone(), stop.clone());
    move || tree.state.double_press(&stop)
}

fn reach<K: RowKey>(tree: &Rc<Tree<K>>, stop: &RowCell<K>) -> impl Fn() + 'static {
    let (tree, stop) = (tree.clone(), stop.clone());
    move || tree.state.reach(&stop)
}

/// The keyboard's ring on the cell `stop` while the cursor rests there.
fn ring<K: RowKey>(
    tree: &Rc<Tree<K>>,
    stop: &RowCell<K>,
) -> impl Fn() -> Option<FocusRing> + 'static {
    let (tree, stop) = (tree.clone(), stop.clone());
    move || tree.state.shows_cursor(&stop).then(shared::focus_ring)
}

/// What a row draws after its chevron and checkbox, in the tree's text size and, for a disabled node, in muted ink: what the tree's template builds of its node, or the node's label and its detail. A reader hears the row by its node's label and detail, so none of it is heard but while the node's name is edited there.
fn content<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = tree.state.places().size();
    let slots = match tree.template.is_handed() {
        true => templated(tree, row)?,
        false => label_and_detail(tree, row)?,
    };
    let disabled = row.reads(|row| row.node.disabled);
    let content = Container::from_slots(content_box(size), slots)?
        .declaring(move || {
            let declared = Declared::default().with_font_size(TextLength::Em(size.text_scale()));
            match disabled() {
                true => declared.with_color(shared::muted()),
                false => declared,
            }
        })
        .a11y_hidden_while({
            let (tree, id) = (tree.clone(), row.id.clone());
            move || !tree.is_naming(&id)
        });
    Ok(box_item(content))
}

fn content_box(size: ControlSize) -> LayoutStyle {
    LayoutStyle::row()
        .align(AlignItems::CENTER)
        .gap(shared::gap_sm(size))
        .grow(1.0)
        .shrink(1.0)
        .min_width(0.0)
}

/// Where the label of a row the tree's template draws stands.
struct TemplateLabel<K: RowKey> {
    tree: Rc<Tree<K>>,
    shown: ReadSignal<Rc<Row<K>>>,
    drawn: RwSignal<bool>,
}

impl<K: RowKey> LabelHost for TemplateLabel<K> {
    fn build(&self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        self.drawn.set_if_changed(true);
        label_or_field(self.tree.label_room(), self.shown)
    }
}

/// What the tree's template builds of the row's node, built again as the node says something else, but not under the name being edited in it, and the field a name is edited in instead of all of it where the template draws no [`tree_label`](crate::tree_label).
fn templated<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<Vec<ChildSlot>, LayoutError> {
    let size = tree.state.places().size();
    let host = Rc::new(TemplateLabel {
        tree: tree.clone(),
        shown: row.shown,
        drawn: signal(false),
    });
    let naming = {
        let (tree, id) = (tree.clone(), row.id.clone());
        move || tree.is_naming(&id)
    };
    let label_drawn = host.drawn;
    let gives_way = {
        let naming = naming.clone();
        move || naming() && !label_drawn.get()
    };
    let node = {
        let (now, before) = (
            row.reads(|row| Handed(row.node.clone())),
            RefCell::new(None),
        );
        move || {
            let kept = before.take().filter(|_| naming());
            let node = kept.unwrap_or_else(&now);
            before.replace(Some(node.clone()));
            node
        }
    };
    let room = || LayoutStyle::row().grow(1.0).shrink(1.0).min_width(0.0);
    let drawn = {
        let tree = tree.clone();
        Region::swapping(room(), node, move |Handed(node)| {
            let label = TreeLabelContext(host.clone());
            let drawn = tree.template.build_with_membership(node, label)?;
            Ok(box_item(Container::new(content_box(size), drawn)?))
        })?
    };
    let Some(names) = tree.names else {
        return Ok(vec![ChildSlot::stat(box_item(drawn))]);
    };
    let place = {
        let gives_way = gives_way.clone();
        move || room().shown(!gives_way())
    };
    let drawn = Container::new(place(), vec![box_item(drawn)])?.styled_by(place);
    let instead = {
        let (label_room, shown, gives_way) = (tree.label_room(), row.shown, gives_way.clone());
        Region::when(
            room(),
            move || gives_way().then_some(()),
            move |()| label_field(&label_room, names, shown),
        )?
    };
    let place = move || room().shown(gives_way());
    let instead = Container::new(place(), vec![box_item(instead)])?.styled_by(place);
    Ok(vec![
        ChildSlot::stat(box_item(drawn)),
        ChildSlot::stat(box_item(instead)),
    ])
}

/// The label of the row's node, taking the room the row has and broken as the tree says, or the field its name is edited in, and its detail after it, quiet, while it has one.
fn label_and_detail<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<Vec<ChildSlot>, LayoutError> {
    let label = label_or_field(tree.label_room(), row.shown)?;
    let detail = fragment_positional(
        row.reads(|row| Vec::from_iter(row.node.detail.clone())),
        |detail| {
            let words = Text::declaring(
                move || detail.with(|detail| detail.to_string()),
                LayoutStyle::new().shrink(0.0),
                |t| {
                    let (font_size, ink) = (
                        t.font_size * shared::CAPTION_RATIO,
                        t.color.faded(shared::QUIET_ALPHA),
                    );
                    t.with_font_size(font_size)
                        .with_color(ink)
                        .with_text_wrap(TextWrap::NoWrap)
                },
            )?;
            Ok(vec![box_item(words)])
        },
        0.0,
    );
    Ok(vec![ChildSlot::stat(label), detail])
}

/// The faint line under each open branch above the row, at that branch's chevron's column, running the row's whole height, so the rows a branch holds read as one run under it.
fn guides<K: RowKey>(
    tree: &Tree<K>,
    level: NonZeroU32,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let size = tree.state.places().size();
    (1..level.get())
        .map(|above| {
            let line = move || {
                let tokens = TreeViewTokens::current();
                let column = tokens.pad_x(size)
                    + (above - 1) as f32 * tokens.indent(size)
                    + shared::icon_size(size) / 2.0;
                LayoutStyle::new()
                    .absolute()
                    .inset_top(0.0)
                    .inset_bottom(0.0)
                    .inset_start(column - shared::border_width() / 2.0)
                    .width(shared::border_width())
            };
            let guide = StyledContainer::new(
                line(),
                |_| RectStyle::default().with_fill(shared::border()),
                vec![],
            )?
            .styled_by(line)
            .input_transparent()
            .a11y_hidden();
            Ok(box_item(guide))
        })
        .collect()
}

/// The open-or-shut chevron, the spinner standing in for it while the branch's children load, both in the faded ink of the text around them, or the empty column a leaf keeps so its label lines up with its siblings'. Pressing the chevron toggles the branch and moves the cursor to its row, without selecting it, and a reader hears the row's state rather than the mark.
fn caret<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = tree.state.places().size();
    let column = caret_column(size, tree.state.places().line_height());
    if !row.shape.branch {
        return Ok(box_item(Container::new(column, vec![])?));
    }
    let point = {
        let (tree, id) = (tree.clone(), row.id.clone());
        move || match tree.is_open(&id) {
            true => shared::Mark::ChevronDown,
            false => shared::Mark::ChevronForward,
        }
    };
    let loading = {
        let (tree, id) = (tree.clone(), row.id.clone());
        move || tree.is_loading(&id)
    };
    let centered = || {
        LayoutStyle::row()
            .align(AlignItems::CENTER)
            .justify(JustifyContent::CENTER)
    };
    let own = Children::one(move || {
        shared::drawn_mark(size, shared::MarkBeside::Control, point.clone(), |text| {
            text.color.faded(shared::QUIET_ALPHA)
        })
    });
    let open = {
        let (tree, id) = (tree.clone(), row.id.clone());
        Reactive::of(move || tree.is_open(&id))
    };
    let mark = open_mark_or(tree.open_mark, open, true, own);
    let chevron = shared::shown_while(
        {
            let loading = loading.clone();
            move || !loading()
        },
        centered(),
        // Handed and building nothing, the column stands empty as a leaf's does.
        move || match mark.build()?.pop() {
            Some(mark) => Ok(mark),
            None => Ok(box_item(Container::new(LayoutStyle::row(), vec![])?)),
        },
    )?;
    let spinning = shared::shown_while(loading, centered(), move || {
        let text = signal(BoxText::initial());
        let faded = Container::new(
            LayoutStyle::row(),
            vec![spinner(
                SpinnerProps::props()
                    .label(Reactive::of(|| strings::text(strings::LOADING)))
                    .label_hidden(true)
                    .size(size)
                    .build(),
            )?],
        )?
        .track_text(text)
        .declaring(move || {
            let ink = text.get().ink;
            Declared::default().with_color(ink.with_alpha(ink.a * shared::QUIET_ALPHA))
        });
        Ok(box_item(faded))
    })?;
    let toggle = {
        let (tree, id) = (tree.clone(), row.id.clone());
        move |_: Press| {
            tree.toggle_id(&id);
            tree.state.take_focus();
        }
    };
    let caret = Container::new(column, vec![chevron, spinning])?
        .role(Role::Group)
        .on_press(toggle)
        .a11y_hidden();
    Ok(box_item(caret))
}

/// The row's checkbox, drawn as a [`checkbox`](crate::checkbox)'s box in the state the row's node reads. Pressing it checks or unchecks the node without selecting the row. In a tree a reader hears the row's check rather than the box; in a tree grid, whose rows ARIA gives no check, the box is a checkbox named by the node's label, a part of the grid reached from its node's cell, where Space checks it.
fn check_box<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &BuiltRow<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = tree.state.places().size();
    let state = {
        let (tree, id) = (tree.clone(), row.id.clone());
        move || tree.check_of(&id).unwrap_or(Toggled::Off)
    };
    let drawn = checkbox_box(
        CheckboxBoxProps::props()
            .state(Reactive::of(state.clone()))
            .size(size)
            .build(),
    )?;
    let toggle = {
        let (tree, id) = (tree.clone(), row.id.clone());
        move |_: Press| {
            tree.toggle_check_id(&id);
            tree.state.take_focus();
        }
    };
    let column = caret_column(size, tree.state.places().line_height());
    if tree.is_grid() {
        let boxed = StyledContainer::new(column, |_| RectStyle::default(), vec![drawn])?
            .presented(Role::CheckBox, ReachedBy::Control)
            .toggled(state)
            .a11y_label(row.reads(|row| row.node.label.to_string()))
            .on_press(toggle);
        return Ok(box_item(boxed));
    }
    let boxed = Container::new(column, vec![drawn])?
        .role(Role::Group)
        .on_press(toggle)
        .a11y_hidden();
    Ok(box_item(boxed))
}

/// The column the chevron and the checkbox each stand in, an icon wide and a line tall, what it holds centered in it.
fn caret_column(size: ControlSize, line: f32) -> LayoutStyle {
    LayoutStyle::row()
        .width(shared::icon_size(size))
        .height(line)
        .shrink(0.0)
        .align(AlignItems::CENTER)
        .justify(JustifyContent::CENTER)
}

/// How far in from the tree's start a row of `level` starts what it shows.
fn indent_of(level: NonZeroU32, size: ControlSize) -> f32 {
    let tokens = TreeViewTokens::current();
    tokens.pad_x(size) + (level.get() - 1) as f32 * tokens.indent(size)
}

fn row_box(level: NonZeroU32, places: &RowPlaces) -> LayoutStyle {
    let size = places.size();
    places.sized(
        LayoutStyle::row()
            .align(AlignItems::CENTER)
            .shrink(0.0)
            .pad_start(indent_of(level, size))
            .pad_end(TreeViewTokens::current().pad_x(size))
            .gap(shared::gap_sm(size)),
    )
}

/// The selection and the pointer wash the row, at the theme's strengths; a row a payload would be dropped onto is held and ringed instead.
fn row_paint<K: RowKey>(tree: &Tree<K>, id: &K, hovered: bool) -> RectStyle {
    let radius = TreeViewTokens::current().radius();
    if tree.takes_drop_onto(id) {
        return RectStyle::default()
            .with_fill(shared::held_wash())
            .with_border(Border::uniform(
                shared::accent(),
                shared::border_width_strong(),
            ))
            .with_radius(BorderRadius::all(radius));
    }
    row_wash(
        radius,
        &Reactive::default_to(|| Tone::Ink),
        RowState {
            selected: tree.state.selection().is_selected(id),
            hovered,
        },
    )
}

/// The rule drawn at the gap a payload would land in, set in to the level of the nodes it lands among, over the rows laid out in `list`.
fn drop_line<K: RowKey>(
    tree: &Rc<Tree<K>>,
    list: telar::NodeId,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let laid = layout_signal(list).ok_or_else(|| {
        LayoutError::Engine("tree view: its rows' layout node is not in the live tree".into())
    })?;
    let gap: Rc<dyn Fn() -> Option<usize>> = {
        let tree = Rc::clone(tree);
        Rc::new(
            move || match tree.drag.as_ref().and_then(|drag| drag.place())? {
                DropPlace::Between(index) => Some(index),
                DropPlace::Inside(_) => None,
            },
        )
    };
    let line_box = {
        let (tree, gap) = (Rc::clone(tree), Rc::clone(&gap));
        move || {
            let size = tree.state.places().size();
            let level = gap()
                .and_then(|index| {
                    tree.shown
                        .with(|rows| rows.get(index).map(|row| row.position.level))
                })
                .unwrap_or(NonZeroU32::MIN);
            let inset = TreeViewTokens::current().inset(size);
            LayoutStyle::new()
                .absolute()
                .inset_top(0.0)
                .inset_start(inset + indent_of(level, size))
                .inset_end(inset)
                .height(shared::focus_ring_width())
        }
    };
    let line = StyledContainer::new(
        line_box(),
        {
            let gap = Rc::clone(&gap);
            move |_| match gap() {
                Some(_) => RectStyle::default().with_fill(shared::accent()),
                None => RectStyle::default(),
            }
        },
        vec![],
    )?
    .styled_by(line_box)
    .input_transparent()
    .transform({
        let tree = Rc::clone(tree);
        move |rect| {
            let index = gap()?;
            let count = tree.shown.with(|rows| rows.len());
            let top = match index.checked_sub(1) {
                Some(before) if index >= count => {
                    let (top, height) = tree.state.places().span(before);
                    top + height
                }
                _ => tree.state.places().span(index).0,
            };
            let along = laid.get().y + top - shared::focus_ring_width() / 2.0;
            Some(Transform::translate(0.0, along - rect.y))
        }
    });
    Ok(box_item(line))
}

#[cfg(test)]
#[path = "tree_view.test.rs"]
mod tests;
