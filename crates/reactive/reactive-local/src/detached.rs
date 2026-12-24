//! State whose handle outlives the build that first reached for it — kept in a thread-local or a store keyed by slot — must be created here, or that build's disposal frees it and every later reader holds a dead handle; nor does the surface active then free it, owners opened here included, since such a handle is read from every surface; state that lives as long as one surface wants `reactive_core::in_surface_world` instead.

use std::cell::Cell;

crate::dropless_thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// Runs `f` with anything it creates belonging to no reactive owner.
pub fn detached<R>(f: impl FnOnce() -> R) -> R {
    at_depth(DEPTH.with(Cell::get) + 1, f)
}

/// Runs `f` as though no [`detached`] were around the call, for one that names the owner of what it creates.
pub fn attached<R>(f: impl FnOnce() -> R) -> R {
    at_depth(0, f)
}

fn at_depth<R>(depth: usize, f: impl FnOnce() -> R) -> R {
    // Balanced across an unwind, to the standard the owner stack and `batch_depth` both meet: leaving this raised would detach every creation for the rest of the thread's life, and a leak surfaces nowhere near what caused it.
    struct Restore(usize);
    impl Drop for Restore {
        fn drop(&mut self) {
            DEPTH.with(|depth| depth.set(self.0));
        }
    }
    let _restore = Restore(DEPTH.with(|current| current.replace(depth)));
    f()
}

/// Whether the caller is inside [`detached`].
pub fn is_detached() -> bool {
    DEPTH.with(Cell::get) > 0
}

#[cfg(test)]
#[path = "detached.test.rs"]
mod tests;
