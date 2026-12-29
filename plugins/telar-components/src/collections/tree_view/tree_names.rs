//! [`TreeNames`]: a tree's nodes renamed in their rows, and new ones named into being there.

use std::rc::Rc;
use std::sync::Arc;

use telar::{Children, Membership, RwSignal, signal};

use super::tree::TreeNode;
use crate::shared::naming::{GivenName, NamePart, Naming};
use crate::shared::rows::RowKey;
use crate::strings;

/// What a name given in a tree names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NamedNode<K> {
    /// The node of the tree with this key, which its label names until now.
    Existing(K),
    /// A node that does not exist yet.
    New {
        /// The branch it is under, or `None` for the top level.
        under: Option<K>,
        /// The node as it was handed to [`TreeNames::create`].
        node: TreeNode<K>,
    },
}

impl<K> NamedNode<K> {
    /// The key of its row.
    pub(super) fn id(&self) -> &K {
        match self {
            Self::Existing(id) => id,
            Self::New { node, .. } => &node.id,
        }
    }
}

/// A node asked to be named, before its row shows.
pub(super) struct Asked<K> {
    pub(super) of: NamedNode<K>,
    part: NamePart,
}

/// How a [`tree_view`](crate::tree_view)'s nodes are named in their rows: made by the application, handed to one tree as its `names:`, and asked from any handler to [`rename`](Self::rename) a node, as one of a menu or of F2 heard by the tree's `on_key`, or to [`create`](Self::create) one. Every copy is the same handle.
///
/// The row is brought into view as [`RowsHandle::go_to`](crate::RowsHandle::go_to) brings it, the branches above it opened, and a field takes the place of its label and the keyboard. Enter gives the name, Escape gives none, and either hands the keyboard back to the tree. Leaving the field any other way, a press on another row, Tab or another node to name, gives the name too. A blank name, or an existing node's own, closes the field and is not given.
///
/// One name is edited at a time. Choosing nothing, it leaves the selection as it is.
pub struct TreeNames<K: RowKey> {
    pub(crate) naming: Naming<NamedNode<K>, K>,
    pub(super) asked: RwSignal<Option<Rc<Asked<K>>>>,
}

impl<K: RowKey> Clone for TreeNames<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey> Copy for TreeNames<K> {}

impl<K: RowKey> TreeNames<K> {
    /// Names asked of `name`, once each, which puts one it takes into the application's tree and answers the key the node goes by from then on, the cursor resting on it as soon as it has a row, or refuses it with the reason to show.
    ///
    /// A name refused on Enter leaves the field open with the reason under it, and leaving it then gives the same name no second time. One refused as the field is left finds nobody at the field: it closes, the node keeps its name or is not made, and `refused` is told the name and the reason, to say so where the application tells of its failures.
    #[track_caller]
    pub fn new(
        name: impl Fn(GivenName<NamedNode<K>>) -> Result<K, String> + 'static,
        refused: impl Fn(GivenName<NamedNode<K>>, String) + 'static,
    ) -> Self {
        Self {
            naming: Naming::new(name, refused),
            asked: signal(None),
        }
    }

    /// Opens the field on the node `id`, holding its label with `part` of it selected. A node the tree does not have, now or among the nodes it is loading, opens nothing.
    pub fn rename(&self, id: &K, part: NamePart) {
        self.ask(NamedNode::Existing(id.clone()), part);
    }

    /// Opens the field on `node`, which does not exist yet, in a row of its own above the others under the branch `under`, or at the top level for `None`, holding its label, the name proposed, with `part` of it selected.
    ///
    /// The tree draws the row from `node`, a branch or a leaf, as it draws any, under a key no other node has. The row goes as the field closes: what `name` put in the application's tree stands in its place, and nothing where it was given none.
    pub fn create(&self, under: Option<&K>, node: TreeNode<K>, part: NamePart) {
        let under = under.cloned();
        self.ask(NamedNode::New { under, node }, part);
    }

    fn ask(&self, of: NamedNode<K>, part: NamePart) {
        self.naming.leave();
        self.asked.set(Some(Rc::new(Asked { of, part })));
    }

    /// Opens the field on what was asked, whose label reads `label`.
    pub(super) fn open(&self, asked: &Asked<K>, label: &Arc<str>) {
        let is_new = matches!(asked.of, NamedNode::New { .. });
        self.naming
            .open(asked.of.clone(), label.clone(), asked.part.clone(), is_new);
        self.asked.set(None);
    }

    /// Whether the name of the node `id` is being edited, reactively.
    pub(super) fn is_editing(&self, id: &K) -> bool {
        self.naming.editing(|of| of.id() == id).unwrap_or(false)
    }

    /// The node whose row the field is in, or is to be in.
    pub(super) fn at_hand(&self) -> Option<K> {
        self.asked
            .with(|asked| asked.as_ref().map(|asked| asked.of.id().clone()))
            .or_else(|| self.naming.editing(|of| of.id().clone()))
    }

    /// Lets go of the node asked for, before it had a row to open the field in.
    pub(super) fn let_go(&self) {
        if self.asked.peek_with(Option::is_some) {
            self.asked.set(None);
        }
    }

    /// Lets go of what is asked and of what is edited, giving no name.
    pub(super) fn drop_all(&self) {
        self.let_go();
        self.naming.cancel();
    }

    /// The node not made yet that the tree shows a row of.
    pub(super) fn draft(&self) -> Option<Draft<K>> {
        let new = |of: &NamedNode<K>| match of {
            NamedNode::Existing(_) => None,
            NamedNode::New { under, node } => Some(Draft {
                under: under.clone(),
                node: node.clone(),
            }),
        };
        self.asked
            .with(|asked| asked.as_ref().and_then(|asked| new(&asked.of)))
            .or_else(|| self.naming.editing(new).flatten())
    }
}

/// A node not made yet, and the branch it is under.
#[derive(Clone, PartialEq)]
pub(super) struct Draft<K> {
    pub(super) under: Option<K>,
    pub(super) node: TreeNode<K>,
}

/// What a row's name is called by, which a node not named yet has none of.
pub(crate) fn called(label: &str) -> String {
    match label.trim().is_empty() {
        true => strings::text(strings::NAME),
        false => label.to_string(),
    }
}

/// The membership the `row` of a tree is built with, for its [`tree_label`].
#[derive(Clone, Membership)]
pub(crate) struct TreeLabelContext(pub(crate) Children);
