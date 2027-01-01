//! Factory functions (`signal`, `effect`, `memo`) create nodes in the reactive graph. Struct constructors (`Runtime::new`, etc.) own their state. Free functions (`batch`, `set_flush_notify`) operate on the thread-local runtime.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod clock;
mod effect;
mod home;
mod kept;
mod leased;
mod leaving;
mod memo;
mod owner_cell;
mod pace;
mod reactive;
mod row_source;
pub use reactive_local::{reentry, thread_exit, threads};
mod binding;
mod runtime;
mod signal;
#[macro_use]
mod surface_scoped;
mod transaction;
#[macro_use]
mod task;
mod timer;
mod wait;

pub use binding::Binding;
pub use clock::{
    Moment, advance_clock, advance_clock_to, advance_surface_clock, clock_now, during_event,
    event_time, nest_surface_clock, scripted_date, thread_clock_now, wall_now,
};
pub use effect::{effect, reads_state, untrack, without_state};
pub use home::Home;
pub use kept::{KEEP_GIVES, Kept};
pub use leased::{Leased, WeakLeased};
pub use leaving::{on_leaving, tell_leaving};
pub use memo::{Memo, memo};
pub use owner_cell::OwnerCell;
pub use pace::{AtDisposal, Pace, PaceEdge, Paced, delayed};
pub use reactive::{IntoReactive, Reactive, ReactiveSource};
pub use reactive_local::{
    DroplessKey, SurfaceSlot, detached, dropless_thread_local, released_static, surface_local,
};
pub use row_source::{LentRows, RowSource};
#[cfg(test)]
use runtime::set_current_surface;
pub use runtime::{
    FlushNotifyHandle, OpenBatch, OwnerGuard, OwnerId, PanicCatch, PanicPayload, SurfaceHandle,
    after_settle, batch, context_provided_here, current_owner, current_surface, dispose_owner,
    dispose_surface, dispose_surface_owners, enter_surface, enter_surface_if_alive, find_context,
    in_surface_world, live_cell_count, live_effect_count, live_owner_count, live_signal_count,
    on_cleanup, owner_in_force, owner_is_alive, owner_is_root, owner_scope, owner_within,
    provide_context, reset_runtime, root_scope, set_flush_notify, set_panic_catch,
    set_surface_enter_hook, settle_memos, with_context, with_current_surface, with_owner,
};
pub use signal::{ReadSignal, RwSignal, signal};
pub use surface_scoped::SurfaceScoped;
pub use task::{
    AnswerSender, Canceled, Emitter, Task, TaskEnding, TaskEvent, TaskId, TaskInfo, TaskKind,
    TaskOrigin, TaskRegistration, Unanswered, WorkerFuture, accepts_tasks, answer, cancel_task,
    drain_tasks, hold_tasks, observe_tasks, release_tasks, reset_tasks, run_held_tasks,
    run_on_worker, running_tasks, set_task_waker, spawn_future, spawn_stream, spawn_task,
};
pub use timer::{
    Timer, cancel_timers_for, fire_timers, next_timer_due, next_timer_in, reset_timers, run_after,
};
pub use transaction::{Transaction, TransactionError, TransactionGesture};
pub use wait::wait;

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;

#[cfg(doctest)]
#[path = "thread_bound.test.rs"]
mod thread_bound_tests;
