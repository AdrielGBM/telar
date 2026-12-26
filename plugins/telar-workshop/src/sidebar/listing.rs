//! What the rows of the sidebar share: which groups are open, the preview shown, and what a context menu is asked about.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Binding, Handler, Memo, NodeId, Press, Reactive, RwSignal, focus, memo, on_cleanup, untrack,
    use_membership,
};
use telar_components::{ContextMenuContext, MenuPlace, TreeNode};

use crate::state::WorkshopState;

pub(crate) type PreviewNode = TreeNode<Arc<str>>;

struct Listed {
    node: Reactive<PreviewNode>,
    depth: usize,
    row: RwSignal<Option<NodeId>>,
}

impl Listed {
    fn holds_keyboard(&self) -> bool {
        self.row.peek().is_some_and(focus::holds_within)
    }
}

/// A cheap handle: clones share one listing.
#[derive(Clone)]
pub(crate) struct Listing {
    state: WorkshopState,
    asked: RwSignal<Option<PreviewNode>>,
    listed: Rc<RefCell<Vec<Rc<Listed>>>>,
}

impl Listing {
    /// `asked` holds the row a context menu was asked about, `None` for the space under the rows.
    pub(super) fn new(state: &WorkshopState, asked: RwSignal<Option<PreviewNode>>) -> Self {
        Self {
            state: state.clone(),
            asked,
            listed: Rc::default(),
        }
    }

    /// Lists `node` as the row drawn in `row`, under `depth` groups, for as long as the caller's owner lives.
    pub(crate) fn lists(
        &self,
        node: Reactive<PreviewNode>,
        depth: usize,
        row: RwSignal<Option<NodeId>>,
    ) {
        let listed = Rc::new(Listed { node, depth, row });
        self.listed.borrow_mut().push(Rc::clone(&listed));
        let all = Rc::clone(&self.listed);
        on_cleanup(move || all.borrow_mut().retain(|other| !Rc::ptr_eq(other, &listed)));
    }

    /// Asks for the context menu about `node` where it was pressed.
    pub(crate) fn asked_with_pointer(&self, node: Reactive<PreviewNode>) -> Handler<fn(f32, f32)> {
        let (asked, menu) = (self.asked, use_membership::<ContextMenuContext>());
        Handler::<fn(f32, f32)>::from(move |x: f32, y: f32| {
            asked.set(Some(untrack(|| node.get())));
            if let Some(menu) = &menu {
                menu.ask(MenuPlace::At((x, y)));
            }
        })
    }

    /// Has a context menu asked for from the keyboard be about the row the keyboard is on.
    pub(super) fn answers_keyboard(&self) {
        let Some(menu) = use_membership::<ContextMenuContext>() else {
            return;
        };
        let (asked, all) = (self.asked, Rc::clone(&self.listed));
        menu.answers_keyboard(move || {
            let all = all.borrow();
            let innermost = all
                .iter()
                .filter(|listed| listed.holds_keyboard())
                .max_by_key(|listed| listed.depth);
            asked.set(innermost.map(|listed| untrack(|| listed.node.get())));
            None
        });
    }

    /// Whether the group `id` is open. Shutting it shuts the groups inside it.
    pub(crate) fn open(&self, id: &Arc<str>) -> Binding<bool> {
        let (read, written) = (Arc::clone(id), Arc::clone(id));
        self.state.expanded().bind(
            move |open| open.contains(&read),
            move |open, now| match now {
                true => {
                    open.insert(Arc::clone(&written));
                }
                false => open.retain(|id| {
                    id.strip_prefix(&*written)
                        .is_none_or(|rest| !rest.is_empty() && !rest.starts_with('/'))
                }),
            },
        )
    }

    /// Whether the preview `id` is the one shown.
    pub(crate) fn shows(&self, id: &Arc<str>) -> Memo<bool> {
        let (selection, id) = (self.state.selection(), Arc::clone(id));
        memo(move || selection.with(|shown| shown.as_ref() == Some(&id)))
    }

    /// Selects the preview `id`, and shuts the sidebar's drawer so the canvas showing it is in view.
    pub(crate) fn picks(&self, id: &Arc<str>) -> Handler<fn(Press)> {
        let (state, id) = (self.state.clone(), Arc::clone(id));
        Handler::<fn(Press)>::from(move |_: Press| {
            state.pick(&id);
        })
    }

    /// Takes the keyboard to the row of the preview `id`.
    pub(super) fn focus(&self, id: &str) {
        let listed = self.listed.borrow();
        let row = listed
            .iter()
            .find(|listed| *untrack(|| listed.node.get()).id == *id)
            .and_then(|listed| listed.row.peek());
        if let Some(row) = row {
            focus::focus_first_in(row);
        }
    }
}
