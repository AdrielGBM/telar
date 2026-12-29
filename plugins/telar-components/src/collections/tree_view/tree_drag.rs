//! [`TreeDrag`]: a tree's rows carried in a [`DragSession`], and the tree as a place where payloads from any widget of the session land, reported as a [`TreeTarget`] in the tree's own keys.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use telar::{
    AreaLayout, Axis, Binding, DragItem, DragSession, DropArea, DropAreaId, DropPlace, KeptHandler,
    LayoutError, LayoutItem, Memo, NodeId, Reactive, ReadSignal, Rect, StyledContainer,
    layout_signal,
};

use super::tree_view::{Row, ShownRows, TreeNode};
use crate::shared::drag_label::{DragLabelProps, drag_label};
use crate::shared::rows::{RowKey, RowPlaces};

/// Where in a tree a payload lands, named by the tree's own keys rather than by the rows it happens to show.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TreeTarget<K> {
    /// Onto the node `K`: into a branch, where among what it holds being the app's to say, or onto a leaf that takes what is dropped on it.
    Inside(K),
    /// Into the gap among the nodes under `parent` (`None` for the top level), right after the node `after` and right before the node `before`, each `None` at that end of them.
    Between {
        /// The node whose children the gap is among, or `None` for the top level.
        parent: Option<K>,
        /// The node right before the gap, or `None` where the gap is first.
        after: Option<K>,
        /// The node right after the gap, or `None` where the gap is last.
        before: Option<K>,
    },
}

/// What a tree hands its [`TreeDrag`] as it is built: the rows it shows, the branches it has open, and where the rows stand.
pub(super) struct TreeRows<K: RowKey> {
    pub(super) shown: Memo<ShownRows<K>>,
    pub(super) expanded: Binding<HashSet<K>>,
    pub(super) places: RowPlaces,
}

/// A tree's part in a drag, as the tree uses it once built, whatever the session carries.
pub(super) trait Dragging<K> {
    /// Whether `node` is carried as anything, and so its row is an item of the session.
    fn carries(&self, node: &TreeNode<K>) -> bool;
    /// `row`, the box of the row `shown` reads, made an item of the session.
    fn item(self: Rc<Self>, row: StyledContainer, shown: ReadSignal<Rc<Row<K>>>)
    -> StyledContainer;
    /// Registers `list`, the box the rows are laid out in, as an area of the session, until the tree goes.
    fn register(self: Rc<Self>, list: NodeId);
    /// Where among the rows shown the payload in hand would land, reactively.
    fn place(&self) -> Option<DropPlace<usize>>;
    /// What a node of the tree in hand is called, drawn beside the pointer.
    fn label(self: Rc<Self>) -> Result<Box<dyn LayoutItem>, LayoutError>;
}

type Bind<K> = Rc<dyn Fn(TreeRows<K>, Label<K>) -> Rc<dyn Dragging<K>>>;
type Label<K> = Rc<dyn Fn(&TreeNode<K>) -> String>;

/// How a [`tree_view`](super::tree_view::tree_view)'s rows take part in a [`DragSession`]: carried between their siblings and into branches, and taking payloads any other widget of the session carries.
///
/// A row is carried as what `carries` makes of its node, and not at all where it makes nothing. Wherever a payload would land, the tree asks `accepts` with the [`TreeTarget`] it names, so what a node takes is the app's to say from its own types: a folder taking a text into it, a section of a text, a leaf of the tree, taking a sentence onto it. The tree itself refuses only a node of its own into itself or anything under it. A drop is told to `on_drop`, except a node put back in the gap it came out of. What is carried is called by the node's label, or by what [`label`](Self::label) says. Held over a shut branch, the pointer opens it.
pub struct TreeDrag<K: RowKey> {
    bind: Bind<K>,
    label: Label<K>,
}

impl<K: RowKey> Clone for TreeDrag<K> {
    fn clone(&self) -> Self {
        Self {
            bind: Rc::clone(&self.bind),
            label: Rc::clone(&self.label),
        }
    }
}

impl<K: RowKey> TreeDrag<K> {
    /// Joins a tree to `session`: `carries` says what each node is carried as, `accepts` whether a payload may land at a [`TreeTarget`], and `on_drop` is told each drop.
    pub fn new<P: Clone + 'static>(
        session: &DragSession<P>,
        carries: impl Fn(&TreeNode<K>) -> Option<P> + 'static,
        accepts: impl Fn(&P, &TreeTarget<K>) -> bool + 'static,
        on_drop: impl Fn(P, TreeTarget<K>) + 'static,
    ) -> Self {
        let session = session.clone();
        let rules = Rc::new(Rules {
            carries: Box::new(carries),
            accepts: Box::new(accepts),
            on_drop: KeptHandler::from(on_drop),
        });
        Self {
            bind: Rc::new(move |rows, label| {
                Rc::new(Bound {
                    session: session.clone(),
                    rules: Rc::clone(&rules),
                    rows,
                    label,
                    area: Cell::new(None),
                    picked: RefCell::new(None),
                }) as Rc<dyn Dragging<K>>
            }),
            label: Rc::new(|node| node.label.to_string()),
        }
    }

    /// Calls what is carried by what `label` makes of the node picked up, in place of the node's own label: "3 files", where picking up one row carries every row chosen. Asked once, as the drag starts; it is read then and shown beside the pointer.
    pub fn label(self, label: impl Fn(&TreeNode<K>) -> String + 'static) -> Self {
        Self {
            label: Rc::new(label),
            ..self
        }
    }

    pub(super) fn bind(&self, rows: TreeRows<K>) -> Rc<dyn Dragging<K>> {
        (self.bind)(rows, Rc::clone(&self.label))
    }
}

type Carries<K, P> = Box<dyn Fn(&TreeNode<K>) -> Option<P>>;
type Accepts<K, P> = Box<dyn Fn(&P, &TreeTarget<K>) -> bool>;
type OnDrop<K, P> = KeptHandler<fn(P, TreeTarget<K>)>;

struct Rules<K: RowKey, P: 'static> {
    carries: Carries<K, P>,
    accepts: Accepts<K, P>,
    on_drop: OnDrop<K, P>,
}

/// A [`TreeDrag`] bound to one tree.
struct Bound<K: RowKey, P: Clone + 'static> {
    session: DragSession<P>,
    rules: Rc<Rules<K, P>>,
    rows: TreeRows<K>,
    label: Label<K>,
    area: Cell<Option<DropAreaId>>,
    /// The row of the tree last picked up: its box, as the session names what it carries, and its node's key, which outlives the box once the row scrolls out of the rows built.
    picked: RefCell<Option<(NodeId, K)>>,
}

impl<K: RowKey, P: Clone + 'static> Bound<K, P> {
    fn shown(&self) -> ShownRows<K> {
        self.rows.shown.get()
    }

    /// The node of this tree in hand, reactively.
    fn carried(&self) -> Option<K> {
        let from = self.session.carried_from()?;
        self.picked
            .borrow()
            .as_ref()
            .filter(|(node, _)| *node == from)
            .map(|(_, key)| key.clone())
    }

    fn layout(&self, bounds: Rect) -> AreaLayout {
        let count = self.rows.shown.with(|rows| rows.len());
        let items = (0..count)
            .map(|index| {
                let (top, height) = self.rows.places.span(index);
                Rect::new(bounds.x, bounds.y + top, bounds.width, height)
            })
            .collect();
        AreaLayout { bounds, items }
    }

    fn admits(&self, payload: &P, place: DropPlace<usize>) -> bool {
        let rows = self.shown();
        let Some(target) = target_of(&rows, place) else {
            return false;
        };
        if let Some(carried) = self.carried()
            && lands_in_itself(&rows, &carried, &target)
        {
            return false;
        }
        (self.rules.accepts)(payload, &target)
    }

    fn land(&self, payload: P, place: DropPlace<usize>) {
        let Some(target) = target_of(&self.shown(), place) else {
            return;
        };
        if let Some(carried) = self.carried()
            && puts_back(&carried, &target)
        {
            return;
        }
        self.rules.on_drop.run(payload, target);
    }

    /// Opens the shut branch at row `index`, held over: unless it is the node in hand, or under it.
    fn open_held(&self, index: usize) {
        let rows = self.shown();
        let Some(row) = rows.get(index).filter(|row| row.node.is_branch()) else {
            return;
        };
        let id = row.node.id.clone();
        if let Some(carried) = self.carried()
            && subtree(&rows, &carried).contains(&id)
        {
            return;
        }
        if !self.rows.expanded.with(|open| open.contains(&id)) {
            self.rows.expanded.update(|open| {
                open.insert(id);
            });
        }
    }
}

impl<K: RowKey, P: Clone + 'static> Dragging<K> for Bound<K, P> {
    fn carries(&self, node: &TreeNode<K>) -> bool {
        (self.rules.carries)(node).is_some()
    }

    fn item(
        self: Rc<Self>,
        row: StyledContainer,
        shown: ReadSignal<Rc<Row<K>>>,
    ) -> StyledContainer {
        let from = row.layout_node();
        let item = DragItem::new({
            let bound = Rc::clone(&self);
            move || {
                let row = shown.peek();
                let payload = (bound.rules.carries)(&row.node)?;
                *bound.picked.borrow_mut() = Some((from, row.node.id.clone()));
                Some(payload)
            }
        })
        .label({
            let bound = Rc::clone(&self);
            move || shown.with(|row| (bound.label)(&row.node))
        });
        self.session.item(row, item)
    }

    fn register(self: Rc<Self>, list: NodeId) {
        let Some(laid) = layout_signal(list) else {
            return;
        };
        let accepts = {
            let bound = Rc::clone(&self);
            move |payload: &P, place| bound.admits(payload, place)
        };
        let on_drop = {
            let bound = Rc::clone(&self);
            move |payload: P, place| bound.land(payload, place)
        };
        let layout = {
            let bound = Rc::clone(&self);
            move || bound.layout(laid.get())
        };
        let on_hold = {
            let bound = Rc::clone(&self);
            move |_: &P, index| bound.open_held(index)
        };
        let area = self.session.area(
            DropArea::new(list, Axis::Vertical, accepts, on_drop)
                .layout(layout)
                .on_hold(on_hold),
        );
        self.area.set(Some(area));
    }

    fn place(&self) -> Option<DropPlace<usize>> {
        self.session.place_in(self.area.get()?)
    }

    fn label(self: Rc<Self>) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let named = Rc::clone(&self);
        let label = move || {
            named.carried()?;
            named.session.label()
        };
        drag_label(
            DragLabelProps::props()
                .label(Reactive::of(label))
                .pointer(Reactive::of(move || self.session.pointer()))
                .build(),
        )
    }
}

/// The place `place` among `rows` names, in the tree's keys, a node not made yet passed over: onto a row is into its node, and the gap before a row is among that row's siblings, after the one before it. The gap after the last row is at the end of the top level.
pub(super) fn target_of<K: RowKey>(
    rows: &[Rc<Row<K>>],
    place: DropPlace<usize>,
) -> Option<TreeTarget<K>> {
    let index = match place {
        DropPlace::Inside(index) => {
            let row = rows.get(index).filter(|row| !row.is_new)?;
            return Some(TreeTarget::Inside(row.node.id.clone()));
        }
        DropPlace::Between(index) => index,
    };
    let Some(row) = rows.get(index) else {
        let after = rows
            .iter()
            .rev()
            .find(|row| row.parent.is_none() && !row.is_new);
        return Some(TreeTarget::Between {
            parent: None,
            after: after.map(|row| row.node.id.clone()),
            before: None,
        });
    };
    let after = rows[..index]
        .iter()
        .rev()
        .find(|earlier| earlier.parent == row.parent && !earlier.is_new);
    let before = rows[index..]
        .iter()
        .take_while(|later| later.position.level >= row.position.level)
        .find(|later| later.parent == row.parent && !later.is_new);
    Some(TreeTarget::Between {
        parent: row.parent.map(|parent| rows[parent].node.id.clone()),
        after: after.map(|row| row.node.id.clone()),
        before: before.map(|row| row.node.id.clone()),
    })
}

/// `node` and every node shown under it.
fn subtree<K: RowKey>(rows: &[Rc<Row<K>>], node: &K) -> Vec<K> {
    let Some(at) = rows.iter().position(|row| row.node.id == *node) else {
        return vec![node.clone()];
    };
    let level = rows[at].position.level;
    std::iter::once(&rows[at])
        .chain(
            rows[at + 1..]
                .iter()
                .take_while(|row| row.position.level > level),
        )
        .map(|row| row.node.id.clone())
        .collect()
}

/// Whether `target` puts the node `carried` into itself or into something under it.
fn lands_in_itself<K: RowKey>(rows: &[Rc<Row<K>>], carried: &K, target: &TreeTarget<K>) -> bool {
    let into = match target {
        TreeTarget::Inside(node) => node,
        TreeTarget::Between {
            parent: Some(parent),
            ..
        } => parent,
        TreeTarget::Between { parent: None, .. } => return false,
    };
    subtree(rows, carried).contains(into)
}

/// Whether `target` is the gap the node `carried` stands in already, on either side of it.
fn puts_back<K: RowKey>(carried: &K, target: &TreeTarget<K>) -> bool {
    matches!(target, TreeTarget::Between { after, before, .. }
        if after.as_ref() == Some(carried) || before.as_ref() == Some(carried))
}

#[cfg(test)]
#[path = "tree_drag.test.rs"]
mod tests;
