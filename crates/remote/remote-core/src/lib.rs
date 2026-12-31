//! What an application reads over a network, held once however many places read it: declared by the type of its key ([`Fetch`]), read from a component with [`remote`](remote()), and told what changed by what is written there ([`Mutate`]) or through the [`RemoteCache`].
//!
//! A key is asked for when something reads it and what is held of it is not fresh; asked again when somebody comes back to the application, when the network returns and as its [`Policy`] says; retried when its [`Failure`] says it may answer later; and given up on, by dropping its future, once nothing reads it. All of it happens on the UI thread and on its clock, the same on every target.
//!
//! Its own crate so what stands below the facade, the asset loader first, can stand on the same entries.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod asking;
mod cache;
mod changed;
mod drafts;
mod failure;
mod family;
mod feed;
mod fetch;
mod keep;
mod lane;
#[cfg(feature = "storage")]
mod lasting;
mod life;
mod mutation;
#[cfg(feature = "storage")]
mod outbox;
mod page;
mod pages;
mod remote;
mod remote_pages;
mod run_id;
mod runs;
mod state;
mod store;
#[cfg(test)]
#[path = "server.test.rs"]
mod test_server;
mod told;

/// What a crate below the facade stands on for a kind of resource of its own, whose keys are values and not types.
pub mod engine {
    pub use crate::asking::Tries;

    pub use crate::cache::{Leaves, forget_left, leave_page, take_page_up, take_up};
    pub use crate::family::{Family, Home};
    pub use crate::keep::{write_down, write_page_down};
    pub use crate::life::Rules;
    pub use crate::page::{PageRequests, page_requests, write_page};
    #[cfg(feature = "panels")]
    pub use crate::told::{
        Held, MakeWitness, Resource, Standing, Told, Witness, Write, WriteStanding, witness_caches,
    };
}

pub use cache::{
    RemoteCache, RemoteCacheContext, open_surface_cache, remote_cache, share_surface_cache,
    surface_cache,
};
pub use changed::Changed;
pub use drafts::Drafts;
pub use failure::{Failure, Retry};
pub use feed::Feed;
pub use fetch::{Fetch, LocalFuture, Policy};
pub use keep::Keep;
pub use lane::Lane;
pub use mutation::{Mutate, Mutation, MutationPolicy, mutation};
#[cfg(feature = "storage")]
pub use outbox::{Outbox, RefusedRun};
pub use pages::{FetchPages, Page, Pages};
pub use remote::{Remote, remote, remote_when};
pub use remote_pages::{RemotePages, remote_pages, remote_pages_when};
pub use run_id::RunId;
pub use state::{Activity, RemoteState};
#[cfg(all(feature = "storage", target_arch = "wasm32"))]
pub use store::BrowserCache;
#[cfg(all(feature = "storage", not(target_arch = "wasm32")))]
pub use store::DiskCache;
#[cfg(feature = "storage")]
pub use store::MemoryCache;
pub use store::{ByteStore, StoreKey};
