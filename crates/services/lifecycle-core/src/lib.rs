//! What the system says about the running application, as reactive state: whether anybody is looking at it ([`use_app_attention`]) and whether there is a network ([`use_connection`]), written by the runner from `Event::AppAttentionChanged` and `Event::ConnectionChanged`. Beside them, [`on_leaving`]: the last moment it is sure to run.
//!
//! Its own crate so what stands below the facade can follow it without the facade, and so `platform-core` stays clear of the reactive runtime. The registry behind [`on_leaving`] is `reactive-core`'s, whose own [`Pace`](reactive_core::Pace) is told by it.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod attention;
mod connection;

pub use attention::{
    AppAttentionContext, AppReturnsContext, mirror_app_attention, peek_app_attention,
    peek_app_returns, set_app_attention, set_surface_app_attention, use_app_attention,
    use_app_returns,
};
pub use connection::{
    ConnectionContext, peek_connection, set_connection, set_surface_connection, use_connection,
};
pub use platform_core::{AppAttention, Connection};
pub use reactive_core::{on_leaving, tell_leaving};
