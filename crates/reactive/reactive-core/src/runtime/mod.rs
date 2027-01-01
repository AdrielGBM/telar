//! The runtime itself: the arenas holding signals, effects, owners and the values owners keep, and the thread-local cell they live in.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::panic::Location;
use std::rc::{Rc, Weak};

use rustc_hash::{FxHashMap, FxHashSet};
use slotmap::SlotMap;

mod cells;
mod effects;
mod flush;
mod owner;
#[cfg(debug_assertions)]
mod reruns;
mod signals;
mod site_cell;
mod surface;
mod wakes;

pub use cells::live_cell_count;
pub(crate) use cells::{Slot, is_tearing_down};
pub use effects::settle_memos;
pub(crate) use effects::{
    force_run_effect, pull_pending_memos, reads_state, register_effect, register_memo_effect,
    reschedule_memo, run_effect, untracked,
};
pub(crate) use flush::batch_contained;
pub use flush::{OpenBatch, after_settle, batch, reset_runtime, set_flush_notify};
pub use owner::{
    OwnerGuard, OwnerId, PanicCatch, PanicPayload, context_provided_here, current_owner,
    dispose_owner, dispose_surface, dispose_surface_owners, find_context, in_surface_world,
    live_effect_count, live_owner_count, live_signal_count, on_cleanup, owner_in_force,
    owner_is_alive, owner_is_root, owner_scope, owner_within, provide_context, root_scope,
    set_panic_catch, with_context, with_owner,
};
pub(crate) use owner::{
    OwnerKey, answered_above, contain, home_in_force, is_surface_disposed, resume_unless_unwinding,
    under_owner,
};
pub(crate) use signals::{
    claim_transaction, create_shared_storage, create_signal_storage, notify_signal,
    release_transaction, set_signal_value, shared_storage, signal_has_subscribers, signal_is_alive,
    signal_version, track_signal, try_update_signal_value, try_with_signal_value,
    update_signal_value, with_signal_value,
};
pub(crate) use site_cell::{HeldAt, SiteCell};
#[cfg(test)]
pub(crate) use surface::set_current_surface;
pub use surface::{
    SurfaceHandle, current_surface, enter_surface, enter_surface_if_alive, set_surface_enter_hook,
    with_current_surface,
};
pub(crate) use wakes::MadeAt;
use wakes::Wakes;

// Versioned, not raw arena indices: a freed slot is handed straight back, so under a plain index a handle outliving its signal addressed whatever moved in — same type, same index, wrong signal, no panic.
slotmap::new_key_type! {
    pub(crate) struct EffectId;
    pub(crate) struct SignalId;
    pub(crate) struct CellId;
}

/// The value of a memo, which cannot be worked out while it is being, nor while a read has it lent.
pub(crate) trait Recomputed {
    fn can_recompute(&self) -> bool;
}

pub(crate) struct EffectEntry {
    pub(crate) callback: Rc<dyn Fn()>,
    // The surface active when this effect was registered; the flush re-enters it before running the callback, so a cross-surface write resolves the effect against its own surface's world.
    pub(crate) surface: Option<SurfaceHandle>,
    /// The owner active at registration, re-entered for each run so a re-run creates and registers under the scope that built it rather than under whatever the flush happens to be inside.
    pub(crate) owner: Option<OwnerKey>,
    /// The memo this effect recomputes, if it is one; memos run in height order, before every user effect.
    pub(crate) produces: Option<SignalId>,
    pub(crate) last_run_epoch: u64,
    /// Whether this memo may be out of date. A queued one is, and so is every memo that reads one that is, so what is not marked can be read as it stands.
    pub(crate) unsettled: bool,
    /// What it recomputes, if it is a memo's.
    pub(crate) recomputed: Option<Weak<dyn Recomputed>>,
    pub(crate) sources: Vec<SignalId>,
    pub(crate) source_slots: Vec<usize>,
    /// The version of each source as it was first read, so one that moves later in the same run is seen to have moved.
    pub(crate) source_versions: Vec<u64>,
    pub(crate) made_at: MadeAt,
    #[cfg(debug_assertions)]
    has_run: bool,
    /// 0 with no sources, otherwise one above the highest memo it reads, a plain signal counting as 0.
    pub(crate) height: u32,
}

pub(crate) struct SignalStorage {
    pub(crate) value: Rc<dyn std::any::Any>,
    pub(crate) version: u64,
    pub(crate) subscribers: Vec<EffectId>,
    // For each subscriber, the index in that effect's `source_slots` recording this signal.
    pub(crate) observer_slots: Vec<usize>,
    /// The effect recomputing this value, when it is a memo's.
    pub(crate) producer: Option<EffectId>,
    pub(crate) made_at: MadeAt,
}

pub(crate) struct Runtime {
    pub(crate) observer_stack: Vec<EffectId>,
    /// Whether the innermost [`reads_state`](effects::reads_state) has seen a read yet, `None` outside one. A `Cell` because a read only borrows the runtime.
    pub(crate) probe: Cell<Option<bool>>,
    /// How many effect runs are on the call stack. Not the observer stack's length: `untracked` hides that stack while the run that called it is still executing.
    pub(crate) running_effects: usize,
    pub(crate) owners: SlotMap<OwnerKey, owner::OwnerEntry>,
    pub(crate) owner_stack: Vec<OwnerKey>,
    /// The owners put on the stack in the place of ones disposed under an open scope, each ended as the last scope open under it closes.
    pub(crate) stand_ins: Vec<OwnerKey>,
    /// The owner everything created outside every scope belongs to, one per surface, minted on demand.
    pub(crate) roots: FxHashMap<Option<SurfaceHandle>, OwnerKey>,
    /// The owner a surface's own worlds belong to, disposed after everything else on the surface: see [`in_surface_world`](owner::in_surface_world).
    pub(crate) worlds: FxHashMap<Option<SurfaceHandle>, OwnerKey>,
    /// Every surface [`dispose_surface`](owner::dispose_surface) has torn down, so a callback queued against one before it settles (see [`after_settle`](flush::after_settle)) can tell its surface is gone rather than running under whatever world happens to be active. Surface ids are never reused, so this only grows.
    pub(crate) disposed_surfaces: FxHashSet<SurfaceHandle>,
    pub(crate) effects: SlotMap<EffectId, EffectEntry>,
    pub(crate) signals: SlotMap<SignalId, SignalStorage>,
    /// The values owners keep, which nothing subscribes to.
    cells: SlotMap<CellId, Rc<dyn std::any::Any>>,
    pub(crate) batch_depth: usize,
    pub(crate) pending: Vec<EffectId>,
    pub(crate) memo_pending: BinaryHeap<(Reverse<u32>, EffectId)>,
    pub(crate) pending_set: FxHashSet<EffectId>,
    /// The signals a [`crate::Transaction`] is open on, so a second one on the same signal is refused.
    pub(crate) transactions: FxHashSet<SignalId>,
    // Reused to copy a signal's subscribers out before scheduling, instead of allocating per write.
    subscriber_scratch: Vec<EffectId>,
    flush_callbacks: Vec<(u64, Rc<dyn Fn()>)>,
    /// Work that waits for every write so far to reach its effects: see [`after_settle`](flush::after_settle).
    pub(crate) settle_queue: Vec<flush::Settle>,
    next_flush_callback_id: u64,
    /// How many teardowns are in flight. Non-zero means the arenas are mid-surgery — see `owner::Disposing` — and `flush` stays out until it is back to zero.
    pub(crate) disposing: usize,
    pub(crate) tearing_down: bool,
    pub(crate) released_mid_teardown: Vec<OwnerKey>,
    pub(crate) flushing: bool,
    flush_epoch: u64,
    /// Set by a read that gave up on a memo that never settles, for the flush under way to stop and report it.
    endless: bool,
    /// What woke what, while the last rounds of a flush that may not end are watched.
    wakes: Option<Wakes>,
    /// The (effect, signal) pairs already reported as waking themselves, so the warning is said once rather than on every pass of a loop that has no other end.
    #[cfg(debug_assertions)]
    pub(crate) self_waking: FxHashSet<(EffectId, SignalId)>,
    #[cfg(debug_assertions)]
    running: Vec<reruns::Running>,
    /// The effects, and the places a handle is made at, already reported as making one more each run.
    #[cfg(debug_assertions)]
    piling_up: FxHashSet<(EffectId, MadeAt)>,
}

impl Runtime {
    fn new() -> Self {
        Runtime {
            observer_stack: Vec::new(),
            probe: Cell::new(None),
            running_effects: 0,
            owners: SlotMap::with_key(),
            owner_stack: Vec::new(),
            stand_ins: Vec::new(),
            roots: FxHashMap::default(),
            worlds: FxHashMap::default(),
            disposed_surfaces: FxHashSet::default(),
            effects: SlotMap::with_key(),
            signals: SlotMap::with_key(),
            cells: SlotMap::with_key(),
            batch_depth: 0,
            pending: Vec::new(),
            memo_pending: BinaryHeap::new(),
            pending_set: FxHashSet::default(),
            transactions: FxHashSet::default(),
            subscriber_scratch: Vec::new(),
            flush_callbacks: Vec::new(),
            settle_queue: Vec::new(),
            next_flush_callback_id: 0,
            disposing: 0,
            tearing_down: false,
            released_mid_teardown: Vec::new(),
            flushing: false,
            flush_epoch: 0,
            endless: false,
            wakes: None,
            #[cfg(debug_assertions)]
            self_waking: FxHashSet::default(),
            #[cfg(debug_assertions)]
            running: Vec::new(),
            #[cfg(debug_assertions)]
            piling_up: FxHashSet::default(),
        }
    }
}

/// What a runtime held for the app, out of its reach.
struct Emptied {
    owners: Vec<owner::OwnerEntry>,
    effects: Vec<EffectEntry>,
    cells: Vec<Rc<dyn std::any::Any>>,
    signals: Vec<SignalStorage>,
    flush_callbacks: Vec<(u64, Rc<dyn Fn()>)>,
    settle_queue: Vec<flush::Settle>,
}

impl Emptied {
    fn drop_each(self, panicked: &mut Option<PanicPayload>) {
        for owner in self.owners {
            owner.drop_held(panicked);
        }
        owner::drop_each(self.effects, panicked);
        owner::drop_each(self.cells, panicked);
        owner::drop_each(self.signals, panicked);
        owner::drop_each(self.flush_callbacks, panicked);
        owner::drop_each(self.settle_queue, panicked);
    }
}

impl Runtime {
    /// Takes everything the app put in it out, for dropping once this runtime is no longer the one in use.
    fn empty(&mut self) -> Emptied {
        Emptied {
            owners: self.owners.drain().map(|(_, owner)| owner).collect(),
            effects: self.effects.drain().map(|(_, effect)| effect).collect(),
            cells: self.cells.drain().map(|(_, cell)| cell).collect(),
            signals: self.signals.drain().map(|(_, signal)| signal).collect(),
            flush_callbacks: std::mem::take(&mut self.flush_callbacks),
            settle_queue: std::mem::take(&mut self.settle_queue),
        }
    }

    /// The runtime that follows `old`, already [emptied](Self::empty), on the same arenas: a key of theirs is never handed out twice, so none that outlived `old` names what this one makes, and the same goes for the flush callbacks' ids.
    fn after(old: &mut Self) -> Self {
        Runtime {
            owners: std::mem::take(&mut old.owners),
            effects: std::mem::take(&mut old.effects),
            signals: std::mem::take(&mut old.signals),
            cells: std::mem::take(&mut old.cells),
            disposed_surfaces: std::mem::take(&mut old.disposed_surfaces),
            next_flush_callback_id: old.next_flush_callback_id,
            ..Runtime::new()
        }
    }
}

// The runtime is a heap Box behind a raw pointer. `*mut T` has no `Drop`, so neither does this, and `thread_local!` registers no TLS destructor — which is what makes dlclosing a hot-reload dylib safe. Null until the thread first reaches it, and again once it is reset or released, so a destructor that reaches it during either gets a fresh one.
struct RuntimeCell {
    ptr: Cell<*mut RefCell<Runtime>>,
    /// Where the last borrow to succeed was taken, so a collision can name what it collided with rather than only itself. See [`crate::reentry`]. `Option<&'static Location>` has no `Drop`, so this keeps the cell free of a TLS destructor.
    last_borrow: Cell<Option<&'static Location<'static>>>,
    /// Whether a release is registered, which frees whichever runtime the cell holds when it runs: one made after a reset needs no second, and one a release found borrowed gets another.
    release_pending: Cell<bool>,
}

impl RuntimeCell {
    #[track_caller]
    fn borrow_mut(&self) -> RefMut<'_, Runtime> {
        self.enter(unsafe { (*self.runtime()).try_borrow_mut() }.ok())
    }

    #[track_caller]
    fn borrow(&self) -> Ref<'_, Runtime> {
        self.enter(unsafe { (*self.runtime()).try_borrow() }.ok())
    }

    fn runtime(&self) -> *mut RefCell<Runtime> {
        if !self.release_pending.replace(true) {
            crate::thread_exit::on_release_first(dispose_ambient_owners);
            crate::thread_exit::on_release_last(release_runtime);
        }
        let ptr = self.ptr.get();
        if !ptr.is_null() {
            return ptr;
        }
        let fresh = Box::into_raw(Box::new(RefCell::new(Runtime::new())));
        self.ptr.set(fresh);
        fresh
    }

    /// Empties the cell and hands back the old pointer for the caller to drop; whatever reaches the runtime after this, the old one's drop glue included, gets a fresh one. The recorded borrow site goes with it: it names a call into a runtime that no longer exists.
    fn take_ptr(&self) -> *mut RefCell<Runtime> {
        self.last_borrow.set(None);
        self.ptr.replace(std::ptr::null_mut())
    }

    #[track_caller]
    fn enter<G>(&self, borrowed: Option<G>) -> G {
        let here = Location::caller();
        match borrowed {
            Some(guard) => {
                self.last_borrow.set(Some(here));
                guard
            }
            None => crate::reentry::borrow_collision("RUNTIME", self.last_borrow.get(), here),
        }
    }
}

crate::dropless_thread_local! {
    static RUNTIME: RuntimeCell = const {
        RuntimeCell {
            ptr: Cell::new(std::ptr::null_mut()),
            last_borrow: Cell::new(None),
            release_pending: Cell::new(false),
        }
    };
}

/// Ends every scope opened under no surface, as closing a surface ends its own: nothing else would run their cleanups before the runtime they use is freed.
fn dispose_ambient_owners() {
    // Left alone when there is no runtime: reaching for one would make it, and register its release again, without end.
    if RUNTIME.with(|cell| !cell.ptr.get().is_null()) {
        crate::task::with_every_task_ended(|| dispose_surface_owners(None));
    }
}

/// Frees this thread's runtime, every owner, signal and effect in it, unless it is borrowed: a borrow cannot be outlived.
fn release_runtime() {
    let borrowed = RUNTIME.with(|cell| {
        cell.release_pending.set(false);
        let ptr = cell.ptr.get();
        !ptr.is_null() && unsafe { (*ptr).try_borrow_mut() }.is_err()
    });
    if borrowed {
        return;
    }
    reset_runtime();
    let emptied = RUNTIME.with(RuntimeCell::take_ptr);
    if !emptied.is_null() {
        unsafe { drop(Box::from_raw(emptied)) };
    }
}

/// Holds the installed flush callback; dropping it removes the callback, which is why it stays on the thread whose runtime holds it.
pub struct FlushNotifyHandle {
    pub(super) id: u64,
    pub(super) _ui_thread_only: std::marker::PhantomData<*const ()>,
}

impl Drop for FlushNotifyHandle {
    fn drop(&mut self) {
        deregister_flush_notify(self.id);
    }
}

fn deregister_flush_notify(id: u64) {
    // Dropped after the borrow is released, since dropping the caller's closure runs whatever its captures do as they drop.
    let removed = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let at = rt
            .flush_callbacks
            .iter()
            .position(|(entry_id, _)| *entry_id == id)?;
        Some(rt.flush_callbacks.remove(at))
    });
    drop(removed);
}

#[cfg(test)]
#[path = "runtime.test.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "graph.model.test.rs"]
mod model_tests;
