//! What an application reads over a network, held once however many places read it: declared by the type of its key ([`Fetch`]), read from a component with [`remote`](remote()), and told what changed through the [`RemoteCache`].
//!
//! A key is asked for when something reads it and what is held of it is not fresh; asked again when somebody comes back to the application, when the network returns and as its [`Policy`] says; retried when its [`Failure`] says it may answer later; and given up on, by dropping its future, once nothing reads it. All of it happens on the UI thread and on its clock, the same on every target.
//!
//! Its own crate so what stands below the facade, the asset loader first, can stand on the same entries.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod cache;
mod failure;
mod family;
mod fetch;
mod life;
mod remote;
mod state;
#[cfg(test)]
#[path = "server.test.rs"]
mod test_server;

pub use cache::{
    RemoteCache, RemoteCacheContext, open_surface_cache, remote_cache, share_surface_cache,
    surface_cache,
};
pub use failure::{Failure, Retry};
pub use fetch::{Fetch, Policy};
pub use remote::{Remote, remote, remote_when};
pub use state::{Activity, RemoteState};
