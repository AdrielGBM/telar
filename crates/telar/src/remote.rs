//! What reaches the application over a network, and whether there is one to reach it over.
//!
//! ```
//! use telar::remote::{Connection, use_connection};
//!
//! fn notice() -> Option<&'static str> {
//!     (use_connection() == Connection::Offline).then_some("Working offline")
//! }
//! ```

pub use lifecycle_core::{Connection, peek_connection, set_connection, use_connection};
