use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use layout_reactive::{LayoutStyle, live_node_count, new_container};
use reactive_core::{on_cleanup, owner_scope};

use super::*;

fn quietly<R>(f: impl FnOnce() -> R) -> std::thread::Result<R> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let outcome = catch_unwind(AssertUnwindSafe(f));
    std::panic::set_hook(hook);
    outcome
}

fn retire_with(cleanup: impl FnOnce() + 'static) {
    let scope = owner_scope();
    on_cleanup(cleanup);
    let owner = scope.id();
    drop(scope);
    let node = new_container(LayoutStyle::new(), &[]).unwrap();
    retire(Some(owner), node);
}

fn message(payload: &PanicPayload) -> &str {
    payload.downcast_ref::<&str>().copied().unwrap_or_default()
}

#[test]
fn a_panicking_teardown_still_frees_the_rest_of_the_batch() {
    let nodes = live_node_count();
    let ran = Rc::new(Cell::new(false));
    let seen = Rc::clone(&ran);

    let outcome = quietly(|| {
        let _walk = dispatching();
        retire_with(|| panic!("cleanup"));
        retire_with(move || seen.set(true));
    });

    let payload = outcome.expect_err("the panic still reaches the dispatch");
    assert_eq!(message(&payload), "cleanup");
    assert!(ran.get(), "the child retired after it was freed too");
    assert_eq!(live_node_count(), nodes, "both nodes were removed");
}

/// Resuming a teardown's panic from a guard dropped by another unwind is a panic out of a `Drop` during a panic, which aborts the process rather than failing the test.
#[test]
fn a_panicking_teardown_during_an_unwind_leaves_that_unwind_alone() {
    let nodes = live_node_count();

    let outcome = quietly(|| {
        let _walk = dispatching();
        retire_with(|| panic!("cleanup"));
        panic!("handler");
    });

    let payload = outcome.expect_err("the handler panicked");
    assert_eq!(message(&payload), "handler");
    assert_eq!(
        live_node_count(),
        nodes,
        "the retired node was still removed"
    );
}

/// Disposing a tree's owner frees only its reactive half: its nodes stayed laid out with their rect signals freed, an open overlay's surface-wide root among them.
#[test]
fn dropping_an_owned_build_frees_its_nodes_its_open_overlay_s_included() {
    use crate::LayoutItem;
    use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
    use layout_core::AvailableSpace;

    reset_layout_runtime();
    crate::context::set_surface_size(geometry_core::Size::new(400.0, 400.0));
    let baseline = live_node_count();
    let (root, built) = OwnedBuild::run(|| {
        let panel =
            crate::Container::new(LayoutStyle::new().width(50.0).height(20.0), vec![]).unwrap();
        let overlay =
            crate::overlay::Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(panel)])).unwrap();
        crate::Container::new(LayoutStyle::new().flex_column(), vec![Box::new(overlay)]).unwrap()
    });
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    relayout_if_dirty();

    drop(built);
    assert_eq!(live_node_count(), baseline, "every node it built is freed");
    relayout_if_dirty();
    drop(root);
}

/// A build dropped mid-dispatch is freed only once the dispatch unwinds, and a handler may have reset the runtime and built the next tree by then.
#[test]
fn an_owned_build_freed_after_a_reset_frees_nothing_of_the_next_tree() {
    use crate::context::reset_layout_runtime;

    reset_layout_runtime();
    let (_, stale) = OwnedBuild::run(|| {
        crate::Container::new(LayoutStyle::new(), vec![]).unwrap();
    });

    let walk = dispatching();
    drop(stale);
    reset_layout_runtime();
    let (kept, fresh) =
        OwnedBuild::run(|| crate::Container::new(LayoutStyle::new(), vec![]).unwrap());
    let nodes = live_node_count();
    drop(walk);

    assert_eq!(live_node_count(), nodes, "the stale build freed no node");
    assert!(
        layout_reactive::track_layout(crate::LayoutItem::layout_node(&kept)).is_some(),
        "the next tree's node is still registered"
    );
    drop(fresh);
    assert_eq!(live_node_count(), 0, "its own build still frees it");
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(
    expected = "the layout runtime was reset under 1 layout node(s) whose build still runs"
)]
fn resetting_the_runtime_under_a_tree_still_built_on_it_fails_loudly() {
    use crate::context::reset_layout_runtime;

    reset_layout_runtime();
    let (_kept, _alive) =
        OwnedBuild::run(|| crate::Container::new(LayoutStyle::new(), vec![]).unwrap());
    reset_layout_runtime();
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(
    expected = "the layout runtime was reset under 1 layout node(s) whose build still runs"
)]
fn resetting_the_runtime_under_a_tree_built_under_no_owner_fails_loudly() {
    use crate::context::reset_layout_runtime;

    reset_layout_runtime();
    let _kept = crate::Container::new(LayoutStyle::new(), vec![]).unwrap();
    reset_layout_runtime();
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(
    expected = "the layout runtime was reset under 1 layout node(s) whose build still runs"
)]
fn resetting_the_runtime_under_a_component_built_under_no_tree_of_its_own_fails_loudly() {
    use crate::context::reset_layout_runtime;

    reset_layout_runtime();
    let _kept = {
        let _component = owner_scope();
        crate::Container::new(LayoutStyle::new(), vec![]).unwrap()
    };
    reset_layout_runtime();
}

#[test]
fn a_build_whose_owner_was_disposed_lets_the_runtime_reset() {
    use crate::context::reset_layout_runtime;

    reset_layout_runtime();
    let scope = owner_scope();
    let kept = crate::Container::new(LayoutStyle::new(), vec![]).unwrap();
    let owner = scope.id();
    drop(scope);
    reactive_core::dispose_owner(owner);
    reset_layout_runtime();
    drop(kept);
}

#[test]
fn a_tree_dropped_before_the_reset_lets_the_runtime_reset() {
    use crate::context::reset_layout_runtime;

    reset_layout_runtime();
    let (kept, built) =
        OwnedBuild::run(|| crate::Container::new(LayoutStyle::new(), vec![]).unwrap());
    drop(kept);
    drop(built);
    reset_layout_runtime();
}
