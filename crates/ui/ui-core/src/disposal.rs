//! Retiring a child once nothing is running inside it.
//!
//! A container dispatches to a *snapshot* of its children and releases the borrow first, because a handler is allowed to remove the row it is running in — a row with a delete button, a menu item that closes its own menu. [`ReactiveList::on_event`](crate::ReactiveList) spells the rule out: the removed child finishes the event it is in the middle of instead of being dropped underneath itself.
//!
//! The snapshot's `Rc` keeps the widget alive but not its signals: an owner disposed the instant the reconcile drops the row would take those away mid-handler, and the next read would panic. So disposal waits for the dispatch to unwind. The invariant is not about lists or events: **nothing is freed while something is executing inside it.**

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use layout_core::NodeId;
use layout_reactive::live_node_builders;
use reactive_core::{
    OwnerId, PanicPayload, SurfaceHandle, current_surface, dispose_owner, enter_surface,
    enter_surface_if_alive, owner_is_alive, owner_scope, owner_within,
};

use crate::context::{layout_generation, record_nodes, remove_nodes};

reactive_core::dropless_thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
    static RETIRED: released Vec<Retired> = const { Vec::new() };
}

struct Retired {
    owners: Vec<OwnerId>,
    nodes: Vec<NodeId>,
    surface: Option<SurfaceHandle>,
    generation: u64,
}

/// Frees what `owners` built, children let go of together, and their layout nodes, once nothing is executing inside them.
pub(crate) fn retire(owners: impl IntoIterator<Item = OwnerId>, nodes: Vec<NodeId>) {
    schedule(Retired {
        owners: owners.into_iter().collect(),
        nodes,
        surface: current_surface(),
        generation: layout_generation(),
    });
}

/// What a build made under an owner of its own — that owner, and the layout nodes the build created — freed together when this drops, as a retired child is. Disposing the owner frees only the reactive half: a layout node is freed by [`remove_nodes`] and nothing else, so a tree torn down by its owner alone leaves its nodes laid out with their rect signals freed under them, and the next pass over them panics.
#[must_use = "dropping the build frees what it made"]
pub struct OwnedBuild {
    owner: OwnerId,
    roots: Vec<NodeId>,
    surface: Option<SurfaceHandle>,
    generation: u64,
}

impl OwnedBuild {
    /// Runs `build` under a fresh owner, recording the layout nodes it creates.
    pub fn run<T>(build: impl FnOnce() -> T) -> (T, Self) {
        let scope = owner_scope();
        let recording = record_nodes();
        let built = build();
        let roots = recording.keep_roots();
        let owner = scope.id();
        drop(scope);
        let owned = Self {
            owner,
            roots,
            surface: current_surface(),
            generation: layout_generation(),
        };
        (built, owned)
    }
}

impl Drop for OwnedBuild {
    fn drop(&mut self) {
        schedule(Retired {
            owners: vec![self.owner],
            nodes: std::mem::take(&mut self.roots),
            surface: self.surface,
            generation: self.generation,
        });
    }
}

/// Panics, in a debug build, while a node on the layout runtime about to be reset was built by an owner still running. The reset hands that node's id to the next tree, so whatever the owner still runs — an effect styling a node, a list hanging its rows — lands on the next tree's nodes, and nothing fails where it goes wrong. A build already retired is exempt: its teardown disposes its owner and frees no node of a later tree.
///
/// A tree an [`OwnedBuild`] holds is dropped first, as the runner drops one it replaces. A tree built under no owner of its own runs in the surface root, which nothing but closing the surface stops, so it cannot be dropped at all.
pub(crate) fn assert_nothing_built_outlives_its_runtime() {
    if !cfg!(debug_assertions) {
        return;
    }
    let retiring: Vec<OwnerId> = RETIRED.with(|retired| {
        retired
            .borrow()
            .iter()
            .flat_map(|retired| retired.owners.clone())
            .collect()
    });
    let running = live_node_builders()
        .into_iter()
        .filter(|builder| match builder {
            None => true,
            Some(owner) => {
                owner_is_alive(*owner)
                    && !retiring
                        .iter()
                        .any(|retired| owner_within(*owner, *retired))
            }
        })
        .count();
    assert!(
        running == 0,
        "the layout runtime was reset under {running} layout node(s) whose build still runs: what it runs would land on the next tree's nodes, which reuse their ids. Build a tree through `telar::testing::mount` or `telar::testing::scoped` (an `OwnedBuild` beneath `telar`), and drop it before the reset"
    );
}

fn schedule(retired: Retired) {
    RETIRED.with(|r| r.borrow_mut().push(retired));
    if DEPTH.with(Cell::get) == 0 {
        drain();
    }
}

/// Frees everything retired, and what freeing it retires in turn, each only once the one before it is freed whole: a child retired by the teardown of another, as a [`Movable`](crate::Movable) built inside it is, keeps its nodes until every cleanup of that teardown has run, as any box inside it does.
fn drain() {
    DEPTH.with(|depth| depth.set(depth.get() + 1));
    let mut panicked = None;
    // Taken rather than drained in place: freeing an owner runs teardown that may retire something else.
    loop {
        let batch = RETIRED.with(|r| std::mem::take(&mut *r.borrow_mut()));
        if batch.is_empty() {
            break;
        }
        for retired in batch {
            free(retired, &mut panicked);
        }
    }
    DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    report(panicked);
}

/// Marks a dispatch walk as running. The outermost guard frees what the walk retired.
///
/// Nesting is the normal case — every container on the path from the event's entry point to the widget that takes it holds one — and only the outermost unwinding means the stack is clear.
#[must_use = "the walk is only marked as running while this guard is alive"]
pub(crate) fn dispatching() -> DispatchGuard {
    DEPTH.with(|depth| depth.set(depth.get() + 1));
    DispatchGuard
}

pub(crate) struct DispatchGuard;

impl Drop for DispatchGuard {
    fn drop(&mut self) {
        let outermost = DEPTH.with(|depth| {
            let left = depth.get().saturating_sub(1);
            depth.set(left);
            left == 0
        });
        if outermost {
            drain();
        }
    }
}

/// Frees one retired child, containing a panic so the rest of a batch is still freed: a teardown that stops early leaks everything after it.
fn free(retired: Retired, panicked: &mut Option<PanicPayload>) {
    let Retired {
        owners,
        nodes,
        surface,
        generation,
    } = retired;
    // Owners before nodes: a node freed first has its id back in circulation while its owner still points at it, which lands the cascade on whatever the id names next.
    for owner in owners {
        enter_surface(surface, || contain(panicked, || dispose_owner(owner)));
    }
    // A node id names a node only in its own surface's tree, a batch may be freed on another surface's turn, and a surface torn down first or a reset took its tree with it.
    enter_surface_if_alive(surface, || {
        if layout_generation() == generation {
            contain(panicked, || remove_nodes(nodes));
        }
    });
}

fn contain(first: &mut Option<PanicPayload>, f: impl FnOnce()) {
    if let Err(payload) = catch_unwind(AssertUnwindSafe(f)) {
        first.get_or_insert(payload);
    }
}

/// Resumes the first panic a teardown contained, unless one is already unwinding through here: a second panic out of a `Drop` aborts the process.
fn report(panicked: Option<PanicPayload>) {
    if let Some(payload) = panicked
        && !std::thread::panicking()
    {
        resume_unwind(payload);
    }
}

#[cfg(test)]
#[path = "disposal.test.rs"]
mod tests;
