//! What reaches the application over a network, how it is asked for, and whether there is a network to reach it over.
//!
//! [`Fetch`](crate::Fetch) declares a resource and [`remote`](crate::remote()) reads it; [`Mutate`](crate::Mutate) declares a write and [`mutation`](crate::mutation()) runs it. Here is what a declaration says beyond the request itself, and what goes on around it.
//!
//! ```
//! use telar::remote::{Connection, use_connection};
//!
//! fn notice() -> Option<&'static str> {
//!     (use_connection() == Connection::Offline).then_some("Working offline")
//! }
//! ```

pub use lifecycle_core::{Connection, peek_connection, set_connection, use_connection};
#[cfg(all(feature = "remote-storage", target_arch = "wasm32"))]
pub use remote_core::BrowserCache;
#[cfg(all(feature = "remote-storage", not(target_arch = "wasm32")))]
pub use remote_core::DiskCache;
pub use remote_core::{
    Activity, ByteStore, Changed, Drafts, Failure, Feed, Keep, Lane, LocalFuture, MutationPolicy,
    Page, Pages, Policy, Retry, RunId, StoreKey,
};
#[cfg(feature = "remote-storage")]
pub use remote_core::{MemoryCache, Outbox, RefusedRun};
