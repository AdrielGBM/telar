//! Secrets an application keeps from one run to the next, where the system keeps them: the Secret Service on Linux, the keychain on macOS, the credential manager on Windows and the keystore on Android.
//!
//! A [`Secret`] is declared and read as a [`Stored`](telar::Stored) preference is, and each of its three operations is a future, since the system may have to ask the person first:
//!
//! ```no_run
//! use telar::{signal, spawn_future};
//! use telar_secrets::{Secret, SecretError, SecretValue};
//!
//! const TOKEN: Secret<String> = Secret::new("session.token", 1);
//!
//! let session = signal(None::<SecretValue<String>>);
//! spawn_future(TOKEN.read(), move |found| match found {
//!     Ok(token) => session.set(Some(token)),
//!     Err(SecretError::NothingKept) => session.set(None),
//!     Err(error) => tracing::warn!("the session was not read: {error}"),
//! });
//! ```
//!
//! [docs/secrets.md](https://github.com/AdrielGBM/telar/blob/main/docs/secrets.md) goes through signing in, staying signed in and signing out.
//!
//! # What is promised
//!
//! - **Nothing is written to a plain file.** Where the system has no store the error is [`SecretError::NoStore`], and what to do then is the application's to choose.
//! - **The value is not printed.** [`SecretValue`] and [`SecretBytes`] say in their `Debug` only that they hold something, no [`SecretError`] and no log line quotes a value, and the devtools list which secrets were asked for and how that went.
//! - **The text this crate writes a value as, and the one it reads it from, are cleared from memory** once they are used. The value itself is the application's, which may copy it, and so are the copies the system's own client makes on the way: neither is cleared.
//! - **Another program of the same person may read it** wherever the system allows that, which Linux and Windows do. A store of the system protects what is kept from other people and from whoever takes the disk, not from what the person runs.
//!
//! # In tests and previews
//!
//! What a test, a preview or a page written ahead of time keeps stays in memory and never reaches the system. [`set_secret_store`] puts another store in place, to try a refusal among others.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

#[cfg(target_arch = "wasm32")]
compile_error!(
    "telar-secrets does not build for a browser, which has nowhere to keep a secret that the scripts of the page cannot read. Have the server set the session as a cookie with `HttpOnly`, `Secure` and `SameSite`, which the browser sends by itself and no script reads, and depend on this crate under `[target.'cfg(not(target_arch = \"wasm32\"))'.dependencies]`."
);

#[cfg(all(test, not(target_arch = "wasm32")))]
mod driven;
#[cfg(not(target_arch = "wasm32"))]
mod error;
#[cfg(not(target_arch = "wasm32"))]
mod panel;
#[cfg(not(target_arch = "wasm32"))]
mod secret;
#[cfg(not(target_arch = "wasm32"))]
mod store;
#[cfg(not(target_arch = "wasm32"))]
mod system;
#[cfg(not(target_arch = "wasm32"))]
mod value;
#[cfg(not(target_arch = "wasm32"))]
mod work;
#[cfg(not(target_arch = "wasm32"))]
mod written;

#[cfg(not(target_arch = "wasm32"))]
pub use error::SecretError;
#[cfg(not(target_arch = "wasm32"))]
pub use secret::Secret;
#[cfg(not(target_arch = "wasm32"))]
pub use store::{MemorySecrets, SecretStore, set_secret_store};
#[cfg(not(target_arch = "wasm32"))]
pub use value::{SecretBytes, SecretValue};
#[cfg(not(target_arch = "wasm32"))]
pub use written::MAX_SIZE;
