//! What a [`tree_view`](crate::tree_view) is given and keeps: its nodes, the rows its open branches show, and what the keyboard, the pointer and a reader do with them.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU32;
use std::ops::Deref;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Border, Color, ConsumedKeys, Direction, DropPlace, Handler, Key, Memo, NamedKey, OwnerCell,
    PressedBy, Reactive, Rect, RectStyle, RowAlign, RwSignal, ShapeStyle, Sought, Template,
    Toggled, Tone, batch, detached, effect,
    focus::{self, SetPosition},
    memo, on_cleanup, owner_in_force, owner_is_alive, signal, spawn_future, untrack, with_owner,
};

use super::tree_drag::Dragging;
use super::tree_names::{Draft, NamedNode, TreeNames};
use crate::overlays::menu::context_menu::{ContextMenuContext, MenuPlace, focused_rect};
use crate::shared;
use crate::shared::collection::{Collection, CollectionState, Ends, Entry, RowCell, RowPart};
use crate::shared::row_cells::{AcrossRow, ActionColumns, CellRows, across_row, corner_keys};
use crate::shared::rows::{Line, RowKey, RowState, row_fill, selects_all};
use crate::shared::selection::{Gesture, every_key};
use telar::{Binding, BoxText, ControlSize};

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
        crate::collections::list::item::scaled_row_height(self.row_height, size)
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

/// How a [`tree_view`](crate::tree_view) fetches the children of a node that says they are not loaded yet ([`TreeChildren::Unloaded`]), the first time it opens.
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

/// Which presses choose a branch of a [`tree_view`](crate::tree_view), the rest opening or shutting it.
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

/// The nodes as given. Equal only to itself, so the memo notifies on every new tree rather than comparing whole trees.
#[derive(Clone)]
pub(crate) struct Nodes<K>(Rc<Vec<TreeNode<K>>>);

impl<K> From<Vec<TreeNode<K>>> for Nodes<K> {
    fn from(nodes: Vec<TreeNode<K>>) -> Self {
        Self(Rc::new(nodes))
    }
}

impl<K> Deref for Nodes<K> {
    type Target = [TreeNode<K>];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K> PartialEq for Nodes<K> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What a node is found in: the tree as given, the rows its open branches show, and the branches whose nodes are on their way.
pub(crate) struct Reach<K: RowKey> {
    pub(crate) nodes: Memo<Nodes<K>>,
    pub(crate) shown: Memo<ShownRows<K>>,
    pub(crate) expanded: Binding<HashSet<K>>,
    pub(crate) loading: RwSignal<HashSet<K>>,
    pub(crate) names: Option<TreeNames<K>>,
}

impl<K: RowKey> Clone for Reach<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey> Copy for Reach<K> {}

impl<K: RowKey> Reach<K> {
    /// The node `id`, one not made yet included: its row, or the branches to open for it to have one.
    pub(crate) fn sought(&self, id: &K) -> Sought<K> {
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
pub(crate) fn follow_names<K: RowKey>(tree: Tree<K>, names: TreeNames<K>, reach: Reach<K>) {
    let rows = tree.state.places().keyed::<K>();
    rows.keep_built(move || Vec::from_iter(names.at_hand()));
    let go_to = {
        let rows = rows.clone();
        move |id: K| {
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
    let opened_from = OwnerCell::new(None);
    effect(move || {
        let Some(asked) = names.asked.get() else {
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
                opened_from.update(|from| *from = tree.state.cursor());
            }
            None if !rows.is_going() => names.let_go(),
            None => {}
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
    effect(move || {
        if let Some(id) = names.naming.take_named() {
            named.set(Some((id, opened_from.get())));
            opened_from.update(|from| *from = None);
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
pub(crate) struct Row<K> {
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
pub(crate) struct Handed<K>(pub(crate) TreeNode<K>);

impl<K: PartialEq> PartialEq for Handed<K> {
    fn eq(&self, other: &Self) -> bool {
        same_node(&self.0, &other.0)
    }
}

impl<K: Hash> Hash for Handed<K> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let node = &self.0;
        (&node.id, &node.label, &node.detail, node.disabled).hash(state);
        match &node.children {
            TreeChildren::Leaf => 0_usize.hash(state),
            TreeChildren::Unloaded => 1_usize.hash(state),
            TreeChildren::Loaded(children) => Arc::as_ptr(children).addr().hash(state),
        }
    }
}

/// The rows the open branches show, in order.
pub(crate) type ShownRows<K> = Collection<Rc<Row<K>>>;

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
                size: Some(size),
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
struct CheckStates<K>(Rc<HashMap<K, Toggled>>);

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

/// The checks of a tree whose rows have checkboxes: the caller's set, and what every node reads from it.
pub(crate) struct Checks<K: 'static> {
    set: Binding<HashSet<K>>,
    states: Memo<CheckStates<K>>,
}

impl<K> Clone for Checks<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for Checks<K> {}

impl<K: RowKey> Checks<K> {
    /// What `checked` makes each of `nodes` read.
    pub(crate) fn over(nodes: Memo<Nodes<K>>, checked: Binding<HashSet<K>>) -> Self {
        let states = memo(move || {
            let nodes = nodes.get();
            checked.with(|set| CheckStates::of(&nodes, set))
        });
        Self {
            set: checked,
            states,
        }
    }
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

/// A tree as its rows and its keys use it: what it shows, what of it is chosen, open, checked and on its way, and what the application hears of it.
pub(crate) struct Tree<K: RowKey> {
    pub(crate) shown: Memo<ShownRows<K>>,
    pub(crate) state: CollectionState<Rc<Row<K>>, RowCell<K>>,
    pub(crate) expanded: Binding<HashSet<K>>,
    pub(crate) checks: Option<Checks<K>>,
    /// The branches whose children are being fetched.
    pub(crate) loading: RwSignal<HashSet<K>>,
    pub(crate) load: Option<OwnerCell<TreeLoader<K>>>,
    pub(crate) on_context: Option<Handler<fn(TreeNode<K>)>>,
    /// The context menu whose target the tree is in, which its rows open.
    pub(crate) menu: Option<ContextMenuContext>,
    pub(crate) on_key: Option<Handler<fn(TreeKey<K>) -> bool>>,
    pub(crate) select_branches: BranchSelection,
    pub(crate) names: Option<TreeNames<K>>,
    pub(crate) drag: Option<OwnerCell<Rc<dyn Dragging<K>>>>,
    pub(crate) template: Template<TreeNode<K>>,
    pub(crate) action: Template<TreeNode<K>>,
    pub(crate) open_mark: Template<Reactive<bool>>,
    pub(crate) columns: ActionColumns<Rc<Row<K>>>,
    pub(crate) room: Memo<RowRoom>,
    /// The text the rows are drawn in, whose ink a row's detail quiets.
    pub(crate) around: RwSignal<BoxText>,
}

impl<K: RowKey> Clone for Tree<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey> Copy for Tree<K> {}

impl<K: RowKey> CellRows<Rc<Row<K>>> for Tree<K> {
    fn cells(&self) -> CollectionState<Rc<Row<K>>, RowCell<K>> {
        self.state
    }

    fn actions(&self) -> ActionColumns<Rc<Row<K>>> {
        self.columns
    }
}

impl<K: RowKey> Tree<K> {
    /// Whether the rows are a tree grid's, each its node's cell and its action's: once the tree is handed an action, which ARIA keeps out of a tree's item.
    pub(crate) fn is_grid(&self) -> bool {
        self.action.is_handed()
    }

    /// Puts the cursor on the cell of the row `id` that says what the row says.
    fn put_cursor(&self, id: &K) {
        self.state.put_cursor(&RowCell::content(id.clone()));
    }

    /// Whether the name of the node `id` is being edited in its row.
    pub(crate) fn is_naming(&self, id: &K) -> bool {
        self.names.is_some_and(|names| names.is_editing(id))
    }

    /// What the row the cursor rests on is known by, read reactively, so it is built wherever the view is.
    pub(crate) fn cursor_row(&self) -> Option<K> {
        let rows = self.state.entries();
        Some(rows[self.state.at(&rows)?].node.id.clone())
    }

    /// What decides how `row` is built.
    pub(crate) fn shape_of(&self, row: &Row<K>) -> RowShape {
        let carries = |node| self.drag.is_some_and(|drag| drag.get().carries(node));
        RowShape {
            level: row.position.level,
            branch: row.node.is_branch(),
            carried: !row.is_new && carries(&row.node),
            is_new: row.is_new,
        }
    }

    /// What the row `id` is washed with, at the theme's strengths: the selection's wash while it is chosen, else the pointer's while `hovered`.
    pub(crate) fn wash(&self, id: &K, hovered: bool) -> Option<Color> {
        row_fill(
            &Reactive::default_to(|| Tone::Ink),
            RowState {
                selected: self.state.selection().is_selected(id),
                hovered,
            },
        )
    }

    /// `style` for the row `id`, held and ringed while a payload would be dropped onto it, the ring taking no room from what the row holds.
    pub(crate) fn framed(&self, id: &K, style: RectStyle) -> RectStyle {
        match self.takes_drop_onto(id) {
            true => style
                .with_fill(shared::held_wash())
                .with_border(Border::uniform(
                    shared::accent(),
                    shared::border_width_strong(),
                )),
            false => style,
        }
    }

    pub(crate) fn is_open(&self, id: &K) -> bool {
        self.expanded.with(|open| open.contains(id))
    }

    pub(crate) fn is_loading(&self, id: &K) -> bool {
        self.loading.with(|loading| loading.contains(id))
    }

    pub(crate) fn check_of(&self, id: &K) -> Option<Toggled> {
        let checks = self.checks?;
        Some(checks.states.with(|states| states.get(id)))
    }

    /// Whether a payload let go now would land onto the row `id`.
    fn takes_drop_onto(&self, id: &K) -> bool {
        let Some(DropPlace::Inside(index)) = self.drag.and_then(|drag| drag.get().place()) else {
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
    pub(crate) fn press(&self, id: &K, by: PressedBy) {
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

    pub(crate) fn toggle_id(&self, id: &K) {
        let rows = self.state.entries();
        if let Some(index) = rows.position(id).filter(|&i| !rows[i].disabled()) {
            self.toggle(&rows, index);
        }
    }

    /// Starts loading every branch showing open whose children are not loaded and not already on their way, as an effect over the rows shown and the open set.
    pub(crate) fn load_opened(&self) {
        let Some(load) = self.load.map(|load| load.get()) else {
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
            let checked = self.checks.map(|checks| checks.set);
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
                            if let Some(checked) = checked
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
        let Some(checks) = self.checks else {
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

    pub(crate) fn toggle_check_id(&self, id: &K) {
        let rows = self.state.entries();
        if let Some(index) = rows.position(id) {
            self.put_cursor(id);
            self.toggle_check(&rows, index);
        }
    }

    pub(crate) fn ask_context(&self, row: &Row<K>, place: MenuPlace) {
        let Some(menu) = self.menu else {
            return;
        };
        self.put_cursor(&row.node.id);
        if let Some(on_context) = self.on_context {
            on_context.run(row.node.clone());
        }
        menu.ask(place);
    }

    /// Where a menu the context-menu key asks for opens: under the row the keyboard is on, or the first, which takes the cursor and is what the menu is about.
    pub(crate) fn keyboard_place(&self) -> Option<MenuPlace> {
        let rows = self.state.entries();
        let i = self.state.at(&rows).unwrap_or(0);
        let row = rows.get(i)?;
        self.state.move_to(&rows, i);
        let under = self.row_rect(&row.node.id).or_else(focused_rect)?;
        self.put_cursor(&row.node.id);
        if let Some(on_context) = self.on_context {
            on_context.run(row.node.clone());
        }
        Some(MenuPlace::FromKeyboard(under))
    }

    fn row_rect(&self, id: &K) -> Option<Rect> {
        let node = focus::node_of(self.state.built().get(&RowCell::content(id.clone()))?)?;
        let laid = telar::layout_signal(node)?;
        Some(telar::anchor_rect(node, &laid))
    }

    pub(crate) fn on_key(&self, key: &Key, direction: Direction) -> bool {
        let rows = self.state.entries();
        let at = self.state.at(&rows);
        if let Some(on_key) = self.on_key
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
            Key::Char(_) if multiple && selects_all() => {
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

    /// What a key does to the rows of a tree grid, once the app's own [`on_key`](crate::TreeViewProps::on_key) has left it: what it does to a tree's, the cursor keeping its cell, but across the rows, where it does what it does to a table walked as a grid. The arrow toward where a line reads on opens a shut branch from its node's cell and otherwise goes on to the next cell of the row, the action's controls each a cell of its own; the arrow back goes to the cell before, and from the node's cell shuts an open branch or climbs to the one above. Up and Down stop on a disabled row's action but not on its node's cell. Home and End go to the first cell of the row and the last, with Ctrl or Command to the first row and the last, Shift with those choosing every row passed over in a selection of several. Enter and Space press the control of an action's cell, which chooses nothing, and on the node's cell do what they do in a tree.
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
            && self.columns.act(self.state, key, self.state.is_searching())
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
        let columns = self.columns;
        let here = at.or_else(|| rows.first());
        let open = |i: usize| {
            let node = &rows[i].node;
            node.is_branch().then(|| self.is_open(&node.id))
        };
        let edge = |last: bool| {
            here.and_then(|i| Some((i, columns.edge(&rows[i], last)?)))
                .or_else(|| columns.corner(rows, last))
        };
        match key {
            Key::Char(_) if multiple && selects_all() => {
                self.state.choose_all(rows);
            }
            Key::Named(NamedKey::ArrowDown) => {
                walk(columns.vertical(rows, at, part, true, Ends::Stop));
            }
            Key::Named(NamedKey::ArrowUp) => {
                walk(columns.vertical(rows, at, part, false, Ends::Stop));
            }
            Key::Named(NamedKey::PageDown) => {
                walk(columns.paged(self.state, rows, at, part, true));
            }
            Key::Named(NamedKey::PageUp) => {
                walk(columns.paged(self.state, rows, at, part, false));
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
                match across_row(true, part == RowPart::Content, open(i)) {
                    AcrossRow::Open => {
                        walk(Some((i, RowPart::Content)));
                        self.open(&node.id);
                    }
                    _ => walk(columns.beside(&rows[i], part, true).map(|next| (i, next))),
                }
            }
            Key::Named(named) if *named == shuts => {
                let Some(i) = here else {
                    return true;
                };
                let row = &rows[i];
                let back = columns.beside(row, part, false);
                let open = open(i).filter(|_| part == RowPart::Content);
                match across_row(false, back.is_none(), open) {
                    AcrossRow::Shut => {
                        walk(Some((i, RowPart::Content)));
                        self.shut(&row.node);
                    }
                    AcrossRow::Climb => {
                        let parent = row.parent.filter(|&parent| !rows[parent].node.disabled);
                        let climbed = match part {
                            RowPart::Content => Some(parent.unwrap_or(i)),
                            RowPart::Action(_) => parent,
                        };
                        walk(climbed.map(|to| (to, RowPart::Content)));
                    }
                    AcrossRow::Open | AcrossRow::Step => walk(back.map(|back| (i, back))),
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
pub(crate) fn tree_keys(multiple: bool, grid: bool) -> ConsumedKeys {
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
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RowShape {
    pub(crate) level: NonZeroU32,
    pub(crate) branch: bool,
    /// Whether the tree's drag session carries the node.
    pub(crate) carried: bool,
    /// Whether the node does not exist yet, so there is nothing to act on.
    pub(crate) is_new: bool,
}

/// The room every row of a tree gives what it shows, worked out once for all of them.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct RowRoom {
    /// Between the tree's sides and its rows.
    pub(crate) inset: f32,
    /// Between a row's edges and what it shows.
    pub(crate) pad_x: f32,
    /// How far each level is set in from the one above it.
    indent: f32,
    /// Between the parts of a row.
    pub(crate) gap: f32,
    /// The corner of its wash.
    pub(crate) radius: f32,
}

impl RowRoom {
    pub(crate) fn of(size: ControlSize) -> Self {
        let tokens = TreeViewTokens::current();
        Self {
            inset: tokens.inset(size),
            pad_x: tokens.pad_x(size),
            indent: tokens.indent(size),
            gap: shared::gap_sm(size),
            radius: tokens.radius(),
        }
    }

    /// How far in from the tree's start a row of `level` starts what it shows.
    pub(crate) fn indent_of(&self, level: u32) -> f32 {
        self.pad_x + (level - 1) as f32 * self.indent
    }
}

#[cfg(test)]
#[path = "tree_view.test.rs"]
mod tests;
