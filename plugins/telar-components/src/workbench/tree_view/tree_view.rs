//! [`tree_view`]: a hierarchy of rows, opened, closed and walked from the keyboard, chosen one or several at a time and checked, with only the rows on screen built.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, AlignItems, Border, BorderRadius, BoxText, Clip, ClippedItem, Container, Declared,
    Direction, DropPlace, FocusRing, Handler, JustifyContent, Key, LayoutError, LayoutItem,
    LayoutScrollArea, LayoutStyle, Memo, NamedKey, PointerButton, Props, Reactive, Rect, RectStyle,
    RwSignal, ShapeStyle, StyledContainer, Template, Text, TextLength, TextWrap, Toggle, Transform,
    box_item, current_direction, effect,
    focus::{self, FocusId, Role, SetPosition},
    memo, signal, spawn_task, track_layout,
};

use super::tree_drag::{Dragging, TreeDrag, TreeRows};
use crate::controls::checkbox::checkbox_box::{CheckboxBoxProps, checkbox_box};
use crate::feedback::spinner::spinner::{SpinnerProps, spinner};
use crate::overlays::menu::context_menu::{ContextMenuContext, MenuPlace, focused_rect};
use crate::shared;
use crate::shared::rows::{BuiltRows, RowKey, RowPlaces, RowState, cursor_ring, row_wash};
use crate::shared::selection::{Gesture, RowSelection, SelectionMode};
use crate::shared::type_ahead::TypeAhead;
use telar::ControlSize;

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
        crate::layout::list::list::scaled_row_height(self.row_height, size)
    }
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
    pub badge: Option<Arc<str>>,
    /// What is under it: nothing for a leaf, or a branch's nodes, loaded or not.
    pub children: TreeChildren<K>,
}

impl<K: RowKey> TreeNode<K> {
    /// A leaf.
    pub fn new(id: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            badge: None,
            children: TreeChildren::Leaf,
        }
    }

    /// The node with `badge` as its quiet trailing text.
    pub fn with_badge(mut self, badge: impl Into<Arc<str>>) -> Self {
        self.badge = Some(badge.into());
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
/// `fetch` is asked, with the node, for the work that loads its children, which runs on a background thread ([`spawn_task`]) while a spinner stands in the node's chevron and a reader hears the row busy. What the work answers is handed to `loaded` with the node's key: the application's tree stays the one the view shows, so `loaded` puts the children into it, [`TreeNode::fill`] doing the rewriting, and the row shows them open. A failed load leaves the tree as it was and shuts the branch again, so opening it once more tries again; `loaded` is handed the error to say so where the application tells of its failures.
pub struct TreeLoader<K>(Rc<StartLoad<K>>);

type StartLoad<K> = dyn Fn(&TreeNode<K>, Box<dyn FnOnce(Option<&[TreeNode<K>]>)>);

impl<K> Clone for TreeLoader<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K: RowKey + Send + Sync> TreeLoader<K> {
    /// A loader asking `fetch` for the work that loads a branch's children and handing what that work answers to `loaded`.
    pub fn new<W, E>(
        fetch: impl Fn(&TreeNode<K>) -> W + 'static,
        loaded: impl Fn(K, Result<Vec<TreeNode<K>>, E>) + 'static,
    ) -> Self
    where
        W: FnOnce() -> Result<Vec<TreeNode<K>>, E> + Send + 'static,
        E: Send + 'static,
    {
        let loaded = Rc::new(loaded);
        Self(Rc::new(move |node, told| {
            let id = node.id.clone();
            let loaded = Rc::clone(&loaded);
            spawn_task(fetch(node), move |outcome| {
                told(outcome.as_deref().ok());
                loaded(id, outcome);
            });
        }))
    }
}

/// A tree of rows given as data, walked with the arrow keys, Home, End, Page Up, Page Down and type-ahead, and bound to a selection of one row or several, a set of open branches and, when given one, a set of checked rows, each named by the caller's own key `K`.
///
/// It fills the height its parent gives it and scrolls within it, building only the rows on screen and the row the keyboard's cursor is on, so a tree of thousands of nodes costs what a screenful does and a reader is pointed at the cursor's row wherever the view is scrolled. Every row stands at [`TreeViewTokens::row_height`] of the tree's size, unless [`wrap`](Self::wrap) lets rows grow: then each is measured once built, and stands at the row height until then.
///
/// A row draws its node's level as an indent, a faint guide under each open branch above it running down what it holds, a chevron on a branch, a checkbox while the tree has [`checked`](Self::checked), then what [`row`](Self::row) builds of the node, or its label and badge. A reader hears the row by its node's label, told its badge as a description, whether it is selected, open and checked, mixed included, and where it sits; what the row draws after its checkbox is not heard.
///
/// The keyboard walks a cursor over the rows: Up and Down, Home and End, Page Up and Page Down, type-ahead on the labels, Right to open a branch or enter it and Left to shut it or climb out, the two swapped in right-to-left text. Enter, or a press, chooses the row the cursor is on, or opens or shuts it where branches are not chosen. Space toggles the row's check while the tree has checkboxes, and otherwise chooses as Enter does. In [`SelectionMode::Multiple`] the tree says it takes several rows, Space adds or takes away the row, and Shift, Ctrl (Command on a Mac) and Ctrl+A choose rows as [`SelectionMode::Multiple`] says, Shift with Up, Down, Home, End, Page Up or Page Down choosing every row from the anchor.
#[derive(Props)]
pub struct TreeViewProps<K: RowKey> {
    #[props(into, default)]
    pub items: Reactive<Vec<TreeNode<K>>>,
    /// How large the rows are drawn: their height, padding, indent, chevron, checkbox and text, as [`ControlSize`] works them out, the text of what [`row`](Self::row) builds included.
    #[props(default)]
    pub size: ControlSize,
    /// How many rows can be chosen at once.
    #[props(default)]
    pub selection_mode: SelectionMode,
    /// The bound selection in [`SelectionMode::Single`], by node key. `None` (the default) is uncontrolled.
    #[props(some, into, default)]
    pub selected: Option<RwSignal<Option<K>>>,
    /// The bound selection in [`SelectionMode::Multiple`], by node key. `None` (the default) is uncontrolled and starts empty.
    #[props(some, into, default)]
    pub selected_rows: Option<RwSignal<HashSet<K>>>,
    /// The bound set of open branches, by node key. `None` (the default) is uncontrolled and starts with every branch shut. Shutting a branch shuts every branch beneath it too.
    #[props(some, into, default)]
    pub expanded: Option<RwSignal<HashSet<K>>>,
    /// The bound set of checked nodes, by key, which turns the rows' checkboxes on: `None` (the default) draws none. A leaf is checked while its key is in the set; a branch reads checked while everything under it is, unchecked while nothing is, and mixed otherwise, and its key is in the set while it reads checked. Checking a branch, by a press on its box or by Space, checks or unchecks it and everything under it; a mixed one is checked. Children loaded under a checked branch come checked.
    #[props(some, into, default)]
    pub checked: Option<RwSignal<HashSet<K>>>,
    /// How the children of a node that says they are not loaded ([`TreeChildren::Unloaded`]) are fetched, the first time it opens. `None` (the default) loads nothing, and such a node opens on nothing.
    #[props(some, default)]
    pub load: Option<TreeLoader<K>>,
    /// Fired with the node a press or Enter chose on its own, and in [`SelectionMode::Single`] the node Space chose while the tree has no checkboxes.
    #[props(some, default)]
    pub on_select: Option<Handler<fn(TreeNode<K>)>>,
    /// Fired with every node chosen each time a press or a key changes them, in [`SelectionMode::Multiple`].
    #[props(some, default)]
    pub on_selection_change: Option<Handler<fn(HashSet<K>)>>,
    /// Fired with the row a context menu is asked about, before the menu opens, so its rows can say what they act on. Inside the `target` of a [`context_menu`](crate::context_menu), a secondary press on a row, or the context-menu key or Shift+F10 on the row the keyboard is on, opens that menu, at the pointer or under the row, and the row takes the keyboard cursor first, so it reads as the one the menu is about. Outside one, a secondary press is left to what is behind the tree.
    #[props(some, default)]
    pub on_context: Option<Handler<fn(TreeNode<K>)>>,
    /// Asked first about every key the tree hears, with the node the keyboard is on, and answering whether it took the key: the app's own commands, such as F2, Delete or Alt+↑, ahead of the tree's. The tree walks only on bare arrows, Home, End, Page Up and Page Down, and in [`SelectionMode::Multiple`] on Shift with them, so any other combination with a modifier held is never the tree's.
    #[props(some, default)]
    pub on_key: Option<TreeKeyHandler<K>>,
    /// Whether a branch can be selected. Off, a click, Enter or Space on a branch opens or shuts it instead, for a tree whose selection only ever names a leaf. On by default.
    #[props(default = true)]
    pub select_branches: bool,
    /// What a row draws of its node after its indent, chevron and checkbox, built for each row on screen from that row's node: an icon before the label, a tag after it. Not handed (the default), a row draws its node's label and badge.
    #[props(default)]
    pub row: Template<TreeNode<K>>,
    /// How the rows take part in a [`DragSession`](telar::DragSession): carried between siblings and into branches, and taking payloads from any other widget of the session. `None` (the default) drags nothing and takes nothing.
    #[props(some, default)]
    pub drag: Option<TreeDrag<K>>,
    /// Whether a long label runs onto more lines instead of being cut off where its row ends, the row growing to hold it. Off (the default), every row is one row height tall, and nothing is measured.
    #[props(default)]
    pub wrap: bool,
    /// What a reader calls the tree.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
}

/// What [`TreeViewProps::on_key`] is: told a key and the node the keyboard is on, if any, and answering whether it took the key.
pub type TreeKeyHandler<K> = Rc<dyn Fn(&Key, Option<&TreeNode<K>>) -> bool>;

/// A tree of rows given as data, with expand and collapse, keyboard navigation, type-ahead, a bound selection of one or several rows, checks, children loaded on open and, given a [`TreeDrag`], rows carried and payloads taken.
pub fn tree_view<K: RowKey>(props: TreeViewProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let TreeViewProps {
        items,
        size,
        selection_mode,
        selected,
        selected_rows,
        expanded,
        checked,
        load,
        on_select,
        on_selection_change,
        on_context,
        on_key,
        select_branches,
        row,
        drag,
        wrap,
        label,
    } = props;
    let selection = RowSelection::new(selection_mode, selected, selected_rows, on_selection_change);
    let expanded = expanded.unwrap_or_else(|| signal(HashSet::new()));
    let nodes = memo(move || Nodes(Rc::new(items.get())));
    let flat = memo(move || {
        let nodes = nodes.get();
        expanded.with(|open| Flat::of(&nodes.0, open))
    });
    let checks = checked.map(|checked| {
        let states = memo(move || {
            let nodes = nodes.get();
            checked.with(|set| CheckStates::of(&nodes.0, set))
        });
        Checks {
            set: checked,
            states,
        }
    });
    let row_height = TreeViewTokens::current().row_height(size);

    let menu = telar::use_membership::<ContextMenuContext>();
    let mut made: Option<Rc<Tree<K>>> = None;
    let scroll = LayoutScrollArea::new_with(fill(), |viewport| {
        let places = RowPlaces::new(viewport, size, row_height, wrap);
        let drag = drag.map(|drag| {
            drag.bind(TreeRows {
                flat,
                expanded,
                places: places.clone(),
            })
        });
        let tree = Rc::new(Tree {
            flat,
            cursor: signal(None),
            selection,
            expanded,
            checks,
            loading: signal(HashSet::new()),
            load,
            search: RefCell::default(),
            on_select,
            on_context,
            menu,
            on_key,
            select_branches,
            places,
            focus: Cell::new(None),
            built: BuiltRows::new(),
            drag,
            template: row,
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
        made = Some(tree.clone());
        let source = {
            let tree = tree.clone();
            move || tree.flat.with(|flat| flat.0.as_ref().clone())
        };
        let builds = tree.clone();
        let cursor = {
            let tree = tree.clone();
            move || tree.cursor_index()
        };
        let rows = tree.places.clone().list(
            OVERSCAN,
            source,
            |row: &Rc<Row<K>>| {
                let children = match &row.node.children {
                    TreeChildren::Leaf => (0, 0),
                    TreeChildren::Loaded(children) => (1, Arc::as_ptr(children).addr()),
                    TreeChildren::Unloaded => (2, 0),
                };
                (
                    row.node.id.clone(),
                    row.node.label.clone(),
                    row.node.badge.clone(),
                    children,
                    row.position,
                )
            },
            move |_, row| build_row(&builds, row),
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

    let (seeding, keys, cursor, ringed) = (tree.clone(), tree.clone(), tree.clone(), tree.clone());
    let scroll = scroll
        .control(Role::Tree)
        .focus_ring(move || ringed.own_ring())
        .on_focus(move |now| {
            if now {
                seeding.seed_cursor();
            }
        })
        .active_descendant(move || cursor.cursor_row())
        .on_focused_key(move |key: &Key| keys.on_key(key));
    let scroll = match tree.selection.is_multiple() {
        true => scroll.multiselectable(),
        false => scroll,
    };
    tree.focus.set(scroll.focus_id());
    Ok(match label {
        Some(label) => box_item(scroll.a11y_label(move || label.get())),
        None => box_item(scroll),
    })
}

fn fill() -> LayoutStyle {
    LayoutStyle::new().flex_grow(1.0)
}

/// Only across: the virtual list places its rows from the content's top, so space above them would stand every row off where it reckons it is.
fn inset_box(size: ControlSize) -> LayoutStyle {
    LayoutStyle::column().padding_horizontal(TreeViewTokens::current().inset(size))
}

/// The nodes as given. Equal only to itself, so the memo notifies on every new tree rather than comparing whole trees.
#[derive(Clone)]
struct Nodes<K>(Rc<Vec<TreeNode<K>>>);

impl<K> PartialEq for Nodes<K> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// One row the open branches show.
pub(super) struct Row<K> {
    pub(super) node: TreeNode<K>,
    pub(super) position: SetPosition,
    /// The row of the branch it is under, `None` at the top level.
    pub(super) parent: Option<usize>,
}

/// The rows the open branches show, in order. Equal only to itself, so the memo notifies on every rebuild instead of comparing whole trees.
pub(super) struct Flat<K>(pub(super) Rc<Vec<Rc<Row<K>>>>);

impl<K> Clone for Flat<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K> PartialEq for Flat<K> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<K: RowKey> Flat<K> {
    pub(super) fn of(items: &[TreeNode<K>], open: &HashSet<K>) -> Self {
        let mut rows = Vec::new();
        push_level(&mut rows, items, open, NonZeroU32::MIN, None);
        Self(Rc::new(rows))
    }
}

fn push_level<K: RowKey>(
    rows: &mut Vec<Rc<Row<K>>>,
    nodes: &[TreeNode<K>],
    open: &HashSet<K>,
    level: NonZeroU32,
    parent: Option<usize>,
) {
    let Some(size) = NonZeroU32::new(nodes.len() as u32) else {
        return;
    };
    for (i, node) in nodes.iter().enumerate() {
        let at = rows.len();
        rows.push(Rc::new(Row {
            node: node.clone(),
            position: SetPosition {
                level,
                position: NonZeroU32::MIN.saturating_add(i as u32),
                size,
            },
            parent,
        }));
        if node.is_branch() && open.contains(&node.id) {
            push_level(
                rows,
                node.child_nodes(),
                open,
                level.saturating_add(1),
                Some(at),
            );
        }
    }
}

/// What every node's checkbox reads, worked out once per change to the tree or the checked set: a leaf's from the set, a branch's from what it holds.
pub(super) struct CheckStates<K>(Rc<HashMap<K, Toggle>>);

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

    pub(super) fn get(&self, id: &K) -> Toggle {
        self.0.get(id).copied().unwrap_or(Toggle::Off)
    }
}

/// `node`'s check, recorded with every one under it: its own place in `checked` while nothing is loaded under it, and otherwise checked while everything under it is, unchecked while nothing is, and mixed between.
fn check_state<K: RowKey>(
    node: &TreeNode<K>,
    checked: &HashSet<K>,
    states: &mut HashMap<K, Toggle>,
) -> Toggle {
    let children = node.child_nodes();
    let state = if children.is_empty() {
        Toggle::from(checked.contains(&node.id))
    } else {
        let mut held = children
            .iter()
            .map(|child| check_state(child, checked, states));
        let first = held.next().unwrap_or(Toggle::Off);
        held.fold(first, |all, next| match all == next {
            true => all,
            false => Toggle::Mixed,
        })
    };
    states.insert(node.id.clone(), state);
    state
}

/// A tree's checks: the caller's set, and what every node reads from it.
struct Checks<K: 'static> {
    set: RwSignal<HashSet<K>>,
    states: Memo<CheckStates<K>>,
}

struct Tree<K: RowKey> {
    flat: Memo<Flat<K>>,
    /// The row the keyboard is on. Deliberately not the selection: walking the tree commits nothing.
    cursor: RwSignal<Option<K>>,
    selection: RowSelection<K>,
    expanded: RwSignal<HashSet<K>>,
    checks: Option<Checks<K>>,
    /// The branches whose children are being fetched.
    loading: RwSignal<HashSet<K>>,
    load: Option<TreeLoader<K>>,
    search: RefCell<TypeAhead>,
    on_select: Option<Handler<fn(TreeNode<K>)>>,
    on_context: Option<Handler<fn(TreeNode<K>)>>,
    /// The context menu whose target the tree is in, which its rows open.
    menu: Option<ContextMenuContext>,
    on_key: Option<TreeKeyHandler<K>>,
    select_branches: bool,
    places: RowPlaces,
    focus: Cell<Option<FocusId>>,
    built: BuiltRows<K>,
    drag: Option<Rc<dyn Dragging<K>>>,
    template: Template<TreeNode<K>>,
}

impl<K: RowKey> Tree<K> {
    fn rows(&self) -> Rc<Vec<Rc<Row<K>>>> {
        self.flat.with(|flat| flat.0.clone())
    }

    fn index_of(rows: &[Rc<Row<K>>], id: Option<K>) -> Option<usize> {
        let id = id?;
        rows.iter().position(|row| row.node.id == id)
    }

    fn first_selected(&self, rows: &[Rc<Row<K>>]) -> Option<usize> {
        Self::index_of(
            rows,
            self.selection.first_of(rows.iter().map(|row| &row.node.id)),
        )
    }

    /// Where the keys act from: the cursor while its row is showing, else the first row chosen.
    fn at(&self, rows: &[Rc<Row<K>>]) -> Option<usize> {
        Self::index_of(rows, self.cursor.peek()).or_else(|| self.first_selected(rows))
    }

    /// The keys of the rows showing that can be chosen, in order: what a range and Ctrl+A choose among.
    fn choosable(&self, rows: &[Rc<Row<K>>]) -> Vec<K> {
        rows.iter()
            .filter(|row| self.select_branches || !row.node.is_branch())
            .map(|row| row.node.id.clone())
            .collect()
    }

    fn is_open(&self, id: &K) -> bool {
        self.expanded.with(|open| open.contains(id))
    }

    fn is_loading(&self, id: &K) -> bool {
        self.loading.with(|loading| loading.contains(id))
    }

    fn check_of(&self, id: &K) -> Option<Toggle> {
        let checks = self.checks.as_ref()?;
        Some(checks.states.with(|states| states.get(id)))
    }

    fn shows_cursor(&self, id: &K) -> bool {
        self.focus.get().is_some_and(focus::is_focus_visible)
            && self.cursor.with(|cursor| cursor.as_ref() == Some(id))
    }

    /// Where among the rows showing the cursor rests, while it rests on one: the row kept built wherever the view is. Only that row: each row says its own level and its place among its siblings, so a reader needs none of the branches above it built to know where it is.
    fn cursor_index(&self) -> Option<usize> {
        Self::index_of(&self.rows(), self.cursor.get())
    }

    fn cursor_row(&self) -> Option<FocusId> {
        self.built.get(&self.cursor.get()?)
    }

    /// Whether a payload let go now would land onto the row `id`.
    fn takes_drop_onto(&self, id: &K) -> bool {
        let Some(DropPlace::Inside(index)) = self.drag.as_ref().and_then(|drag| drag.place())
        else {
            return false;
        };
        self.flat
            .with(|flat| flat.0.get(index).is_some_and(|row| row.node.id == *id))
    }

    /// The ring the tree wears itself while it holds the keyboard: the cursor's, while the cursor rests on no row showing, so an empty tree still shows where the keyboard is.
    fn own_ring(&self) -> Option<FocusRing> {
        self.cursor_index().is_none().then(|| cursor_ring(&None))
    }

    /// Puts the cursor where Tab arriving at the tree should find it: on the first row chosen, or on the first row.
    fn seed_cursor(&self) {
        let rows = self.rows();
        if Self::index_of(&rows, self.cursor.peek()).is_some() {
            return;
        }
        if let Some(i) = self
            .first_selected(&rows)
            .or((!rows.is_empty()).then_some(0))
        {
            self.cursor.set(Some(rows[i].node.id.clone()));
            self.selection.anchor_at(&rows[i].node.id);
        }
    }

    fn move_to(&self, rows: &[Rc<Row<K>>], index: usize) {
        self.cursor.set(Some(rows[index].node.id.clone()));
        self.places.reveal(index);
    }

    /// Moves the cursor from `from` to `index`, choosing every row between the anchor and it when `ranging`, and making it the anchor otherwise.
    fn walk_to(&self, rows: &[Rc<Row<K>>], index: usize, from: Option<usize>, ranging: bool) {
        self.move_to(rows, index);
        let id = &rows[index].node.id;
        if ranging {
            let from = from.map(|i| rows[i].node.id.clone());
            self.selection.apply(
                Gesture::Range { keep: false },
                id,
                || self.choosable(rows),
                from.as_ref(),
            );
        } else {
            self.selection.anchor_at(id);
        }
    }

    /// Puts the cursor on the row `id` and the keyboard on the tree, as a reader moving to that row asks.
    fn reach(&self, id: &K) {
        let rows = self.rows();
        if let Some(index) = rows.iter().position(|row| row.node.id == *id) {
            self.walk_to(&rows, index, None, false);
        }
        if let Some(tree) = self.focus.get() {
            focus::request(tree);
        }
    }

    /// Does what `gesture` asks of the row at `index`: chooses it as the gesture says, or opens or shuts it when it is a branch the tree does not choose. Tells [`on_select`](TreeViewProps::on_select) of a row chosen on its own.
    fn act(&self, rows: &[Rc<Row<K>>], index: usize, gesture: Gesture) {
        let row = &rows[index];
        if row.node.is_branch() && !self.select_branches {
            self.cursor.set(Some(row.node.id.clone()));
            self.toggle(rows, index);
            return;
        }
        let from = self.cursor.peek();
        self.cursor.set(Some(row.node.id.clone()));
        self.selection.apply(
            gesture,
            &row.node.id,
            || self.choosable(rows),
            from.as_ref(),
        );
        if gesture == Gesture::Only
            && let Some(on_select) = &self.on_select
        {
            on_select.run(row.node.clone());
        }
    }

    fn press(&self, id: &K) {
        let rows = self.rows();
        if let Some(index) = rows.iter().position(|row| row.node.id == *id) {
            let gesture = Gesture::of_press(self.selection.mode(), telar::modifiers());
            self.act(&rows, index, gesture);
        }
        self.take_focus();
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

    /// Opens or shuts the branch at `index`; shutting one with the cursor inside moves the cursor onto it, where it would otherwise vanish.
    fn toggle(&self, rows: &[Rc<Row<K>>], index: usize) {
        let row = &rows[index];
        if !self.is_open(&row.node.id) {
            self.open(&row.node.id);
            return;
        }
        let cursor = self.cursor.peek();
        let holds_cursor = rows[index + 1..]
            .iter()
            .take_while(|inner| inner.position.level > row.position.level)
            .any(|inner| Some(&inner.node.id) == cursor.as_ref());
        if holds_cursor {
            self.cursor.set(Some(row.node.id.clone()));
        }
        self.shut(&row.node);
    }

    fn toggle_id(&self, id: &K) {
        let rows = self.rows();
        if let Some(index) = rows.iter().position(|row| row.node.id == *id) {
            self.toggle(&rows, index);
        }
    }

    /// Starts loading every branch showing open whose children are not loaded and not already on their way, as an effect over the rows shown and the open set.
    fn load_opened(&self) {
        let Some(load) = &self.load else {
            return;
        };
        let rows = self.rows();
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
            let (loading, expanded) = (self.loading, self.expanded);
            let checked = self.checks.as_ref().map(|checks| checks.set);
            let id = node.id.clone();
            (load.0)(
                &node,
                Box::new(move |children| {
                    if !loading.is_alive() {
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

    /// Checks or unchecks the row at `index` and everything under it, a mixed one becoming checked, and then each branch above it as what it holds now reads.
    fn toggle_check(&self, rows: &[Rc<Row<K>>], index: usize) {
        let Some(checks) = &self.checks else {
            return;
        };
        let row = &rows[index];
        let on =
            telar::untrack(|| checks.states.with(|states| states.get(&row.node.id))) != Toggle::On;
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
                    Toggle::On => set.insert(branch.id.clone()),
                    Toggle::Off | Toggle::Mixed => set.remove(&branch.id),
                };
            }
        });
    }

    fn toggle_check_id(&self, id: &K) {
        let rows = self.rows();
        if let Some(index) = rows.iter().position(|row| row.node.id == *id) {
            self.cursor.set(Some(id.clone()));
            self.toggle_check(&rows, index);
        }
    }

    fn ask_context(&self, row: &Row<K>, place: MenuPlace) {
        let Some(menu) = &self.menu else {
            return;
        };
        self.cursor.set(Some(row.node.id.clone()));
        if let Some(on_context) = &self.on_context {
            on_context.run(row.node.clone());
        }
        menu.ask(place);
    }

    /// Where a menu the context-menu key asks for opens: under the row the keyboard is on, or the first, which takes the cursor and is what the menu is about.
    fn keyboard_place(&self) -> Option<MenuPlace> {
        let rows = self.rows();
        let i = self.at(&rows).unwrap_or(0);
        let row = rows.get(i)?;
        self.move_to(&rows, i);
        let under = self.row_rect(&row.node.id).or_else(focused_rect)?;
        self.cursor.set(Some(row.node.id.clone()));
        if let Some(on_context) = &self.on_context {
            on_context.run(row.node.clone());
        }
        Some(MenuPlace::FromKeyboard(under))
    }

    fn row_rect(&self, id: &K) -> Option<Rect> {
        let node = focus::node_of(self.built.get(id)?)?;
        let laid = telar::track_layout(node)?;
        Some(telar::anchor_rect(node, &laid))
    }

    fn take_focus(&self) {
        if let Some(id) = self.focus.get() {
            focus::request_from_pointer(id);
        }
    }

    fn seek(&self, c: char, rows: &[Rc<Row<K>>], at: Option<usize>) {
        let needle = self.search.borrow_mut().extend(c);
        if let Some(i) = needle.find(at, rows.len(), |i| Some(rows[i].node.label.to_string())) {
            self.walk_to(rows, i, at, false);
        }
    }

    fn on_key(&self, key: &Key) -> bool {
        let rows = self.rows();
        let at = self.at(&rows);
        if let Some(on_key) = &self.on_key
            && on_key(key, at.map(|i| &rows[i].node))
        {
            return true;
        }
        if rows.is_empty() {
            return false;
        }
        let last = rows.len() - 1;
        let modifiers = telar::modifiers();
        let multiple = self.selection.is_multiple();
        let held = modifiers.is_shift || modifiers.is_ctrl || modifiers.is_alt || modifiers.is_meta;
        let shift_only =
            modifiers.is_shift && !modifiers.is_ctrl && !modifiers.is_alt && !modifiers.is_meta;
        let ranging = multiple && shift_only && ranges(key);
        if held && walks(key) && !ranging {
            return false;
        }
        let (opens, shuts) = match current_direction() {
            Direction::Rtl => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
            _ => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
        };
        let walk = |to: usize| self.walk_to(&rows, to, at, ranging);
        match key {
            Key::Char('a' | 'A')
                if multiple && modifiers.is_primary(telar::keyboard_convention()) =>
            {
                self.selection.all(&self.choosable(&rows));
            }
            Key::Named(NamedKey::ArrowDown) => walk(at.map_or(0, |i| (i + 1).min(last))),
            Key::Named(NamedKey::ArrowUp) => walk(at.map_or(0, |i| i.saturating_sub(1))),
            Key::Named(NamedKey::Home) => walk(0),
            Key::Named(NamedKey::End) => walk(last),
            Key::Named(paging @ (NamedKey::PageDown | NamedKey::PageUp)) => {
                let forward = *paging == NamedKey::PageDown;
                let to = self.places.page(Some(at.unwrap_or(0)), rows.len(), forward);
                walk(to.unwrap_or(0));
            }
            Key::Named(named) if *named == opens => {
                let i = at.unwrap_or(0);
                let row = &rows[i];
                if !row.node.is_branch() {
                    walk(i);
                } else if self.is_open(&row.node.id) {
                    let into = rows.get(i + 1).filter(|next| next.parent == Some(i));
                    walk(into.map_or(i, |_| i + 1));
                } else {
                    walk(i);
                    self.open(&row.node.id);
                }
            }
            Key::Named(named) if *named == shuts => {
                let i = at.unwrap_or(0);
                let row = &rows[i];
                if row.node.is_branch() && self.is_open(&row.node.id) {
                    walk(i);
                    self.shut(&row.node);
                } else {
                    walk(row.parent.unwrap_or(i));
                }
            }
            // A space is a character only inside a query already under way.
            Key::Named(NamedKey::Space) if self.search.borrow().is_searching() => {
                self.seek(' ', &rows, at)
            }
            Key::Named(NamedKey::Space) if self.checks.is_some() => {
                if let Some(i) = at {
                    self.cursor.set(Some(rows[i].node.id.clone()));
                    self.toggle_check(&rows, i);
                }
            }
            Key::Named(NamedKey::Space) if multiple => {
                let gesture = match modifiers.is_shift {
                    true => Gesture::Range { keep: false },
                    false => Gesture::Toggle,
                };
                if let Some(i) = at {
                    self.act(&rows, i, gesture);
                }
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                if let Some(i) = at {
                    self.act(&rows, i, Gesture::Only);
                }
            }
            // Ctrl or Meta makes a character a command rather than a query; Alt is how many layouts type one.
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.seek(*c, &rows, at)
            }
            _ => return false,
        }
        true
    }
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

fn build_row<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: Rc<Row<K>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let id = row.node.id.clone();
    let mut parts = guides(tree, &row)?;
    parts.push(caret(tree, &row)?);
    if tree.checks.is_some() {
        parts.push(check_box(tree, &row)?);
    }
    parts.push(content(tree, &row.node)?);

    let level = row.position.level;
    let paint = |hovered: bool| {
        let (tree, id) = (tree.clone(), id.clone());
        move |_r| row_paint(&tree, &id, hovered)
    };
    let cursor = {
        let (tree, id) = (tree.clone(), id.clone());
        move || tree.shows_cursor(&id).then(|| cursor_ring(&None))
    };
    let selected = {
        let (tree, id) = (tree.clone(), id.clone());
        move || tree.selection.is_selected(&id)
    };
    let press = {
        let (tree, id) = (tree.clone(), id.clone());
        move || tree.press(&id)
    };
    let reach = {
        let (tree, id) = (tree.clone(), id.clone());
        move || tree.reach(&id)
    };
    let label = row.node.label.clone();
    let badge = row.node.badge.clone();
    let built = StyledContainer::new(row_box(level, &tree.places), paint(false), parts)?
        .hover_style(paint(true))
        .keyboard_cursor(cursor)
        .presented(Role::TreeItem, reach)
        .a11y_label(move || label.clone())
        .described(move || badge.as_deref().map(str::to_string))
        .toggled(selected)
        .positioned(row.position)
        .on_press(press)
        .maybe_on_alt_press(tree.menu.is_some().then(|| {
            let (tree, row) = (tree.clone(), row.clone());
            Handler::from(move |button: PointerButton| {
                if button == PointerButton::Secondary {
                    tree.take_focus();
                    let at = telar::pointer_position().unwrap_or_default();
                    tree.ask_context(&row, MenuPlace::At(at));
                }
            })
        }));
    let built = match row.node.is_branch() {
        true => {
            let (open, loading) = ((tree.clone(), id.clone()), (tree.clone(), id.clone()));
            built
                .expanded(move || open.0.is_open(&open.1))
                .busy(move || loading.0.is_loading(&loading.1))
        }
        false => built,
    };
    let built = match &tree.checks {
        Some(_) => {
            let (tree, id) = (tree.clone(), id.clone());
            built.checked(move || tree.check_of(&id).unwrap_or(Toggle::Off))
        }
        None => built,
    };
    if let Some(focus_id) = built.focus_id() {
        tree.built.track(id, focus_id);
    }
    let built = match &tree.drag {
        Some(drag) => Rc::clone(drag).item(built, &row.node),
        None => built,
    };
    Ok(box_item(built))
}

/// What a row draws after its chevron and checkbox, in the tree's text size: what the tree's template builds of `node`, or its label and its badge. A reader hears the row by its node's label and badge, so none of it is heard.
fn content<K: RowKey>(
    tree: &Tree<K>,
    node: &TreeNode<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = tree.places.size();
    let drawn = match tree.template.is_handed() {
        true => tree.template.build(node.clone())?,
        false => label_and_badge(node, tree.places.text_wrap())?,
    };
    let content = Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(shared::gap_sm(size))
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0),
        drawn,
    )?
    .declaring(move || Declared::default().with_font_size(TextLength::Em(size.text_scale())))
    .a11y_hidden();
    Ok(box_item(content))
}

/// A node's label, taking the room the row has and broken as `wrap` says, and its badge after it, quiet.
fn label_and_badge<K>(
    node: &TreeNode<K>,
    wrap: TextWrap,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let label = node.label.clone();
    let text = Text::declaring(
        move || label.to_string(),
        LayoutStyle::new()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0),
        move |t| t.with_text_wrap(wrap),
    )?;
    let mut drawn: Vec<Box<dyn LayoutItem>> =
        vec![box_item(ClippedItem::new(box_item(text), Clip::both()))];
    if let Some(badge) = node.badge.clone() {
        drawn.push(box_item(Text::declaring(
            move || badge.to_string(),
            LayoutStyle::new().flex_shrink(0.0),
            move |t| {
                let (font_size, ink) = (
                    t.font_size * shared::CAPTION_RATIO,
                    t.color.faded(shared::QUIET_ALPHA),
                );
                t.with_font_size(font_size)
                    .with_color(ink)
                    .with_text_wrap(TextWrap::NoWrap)
            },
        )?));
    }
    Ok(drawn)
}

/// The faint line under each open branch above the row, at that branch's chevron's column, running the row's whole height, so the rows a branch holds read as one run under it.
fn guides<K: RowKey>(
    tree: &Tree<K>,
    row: &Row<K>,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let size = tree.places.size();
    (1..row.position.level.get())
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

/// The open-or-shut chevron, the spinner standing in for it while the branch's children load, both in the faded ink of the text around them, or the empty column a leaf keeps so its label lines up with its siblings'. Pressing the chevron toggles the branch without selecting the row, and a reader hears the row's state rather than the mark.
fn caret<K: RowKey>(tree: &Rc<Tree<K>>, row: &Row<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = tree.places.size();
    let column = caret_column(size, tree.places.line_height());
    if !row.node.is_branch() {
        return Ok(box_item(Container::new(column, vec![])?));
    }
    let point = {
        let (tree, id) = (tree.clone(), row.node.id.clone());
        move || match tree.is_open(&id) {
            true => shared::Mark::ChevronDown,
            false => shared::Mark::ChevronForward,
        }
    };
    let loading = {
        let (tree, id) = (tree.clone(), row.node.id.clone());
        move || tree.is_loading(&id)
    };
    let centered = || {
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER)
    };
    let chevron = shared::shown_while(
        {
            let loading = loading.clone();
            move || !loading()
        },
        centered(),
        move || {
            shared::mark(size, point.clone(), |text| {
                text.color.faded(shared::QUIET_ALPHA)
            })
        },
    )?;
    let spinning = shared::shown_while(loading, centered(), move || {
        let text = signal(BoxText::initial());
        let faded = Container::new(
            LayoutStyle::row(),
            vec![spinner(SpinnerProps::props().size(size).build())?],
        )?
        .following_text(text)
        .declaring(move || {
            let ink = text.get().ink;
            Declared::default().with_color(ink.with_alpha(ink.a * shared::QUIET_ALPHA))
        });
        Ok(box_item(faded))
    })?;
    let toggle = {
        let (tree, id) = (tree.clone(), row.node.id.clone());
        move || {
            tree.toggle_id(&id);
            tree.take_focus();
        }
    };
    let caret = Container::new(column, vec![chevron, spinning])?
        .role(Role::Group)
        .on_press(toggle)
        .a11y_hidden();
    Ok(box_item(caret))
}

/// The row's checkbox, drawn as a [`checkbox`](crate::checkbox)'s box in the state the row's node reads. Pressing it checks or unchecks the node without selecting the row, and a reader hears the row's check rather than the box.
fn check_box<K: RowKey>(
    tree: &Rc<Tree<K>>,
    row: &Row<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = tree.places.size();
    let state = {
        let (tree, id) = (tree.clone(), row.node.id.clone());
        move || tree.check_of(&id).unwrap_or(Toggle::Off)
    };
    let drawn = checkbox_box(
        CheckboxBoxProps::props()
            .state(Reactive::of(state))
            .size(size)
            .build(),
    )?;
    let toggle = {
        let (tree, id) = (tree.clone(), row.node.id.clone());
        move || {
            tree.toggle_check_id(&id);
            tree.take_focus();
        }
    };
    let column = caret_column(size, tree.places.line_height());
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
        .flex_shrink(0.0)
        .align_items(AlignItems::CENTER)
        .justify_content(JustifyContent::CENTER)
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
            .align_items(AlignItems::CENTER)
            .flex_shrink(0.0)
            .padding_start(indent_of(level, size))
            .padding_end(TreeViewTokens::current().pad_x(size))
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
        &None,
        RowState {
            selected: tree.selection.is_selected(id),
            hovered,
        },
    )
}

/// The rule drawn at the gap a payload would land in, set in to the level of the nodes it lands among, over the rows laid out in `list`.
fn drop_line<K: RowKey>(
    tree: &Rc<Tree<K>>,
    list: telar::NodeId,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let laid = track_layout(list).ok_or_else(|| {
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
            let size = tree.places.size();
            let level = gap()
                .and_then(|index| {
                    tree.flat
                        .with(|flat| flat.0.get(index).map(|row| row.position.level))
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
    .with_transform({
        let tree = Rc::clone(tree);
        move |rect| {
            let index = gap()?;
            let count = tree.flat.with(|flat| flat.0.len());
            let top = match index.checked_sub(1) {
                Some(before) if index >= count => {
                    let (top, height) = tree.places.span(before);
                    top + height
                }
                _ => tree.places.span(index).0,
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
