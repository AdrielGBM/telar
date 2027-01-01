//! The store each system has.

use std::sync::Arc;

use telar::AppId;

use crate::SecretStore;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "windows", test))]
mod parts;
#[cfg(not(any(
    target_os = "android",
    target_os = "linux",
    target_os = "macos",
    target_os = "windows"
)))]
mod unsupported;
#[cfg(target_os = "windows")]
mod windows;

/// The system's store, for the application it knows as `id`.
pub(crate) fn store(id: &AppId) -> Arc<dyn SecretStore> {
    #[cfg(target_os = "android")]
    let store = android::Keystore;
    #[cfg(target_os = "linux")]
    let store = linux::SecretServiceStore::of_session(id);
    #[cfg(target_os = "macos")]
    let store = macos::Keychain::new(id);
    #[cfg(target_os = "windows")]
    let store = parts::Parts::new(id, windows::Credentials);
    #[cfg(not(any(
        target_os = "android",
        target_os = "linux",
        target_os = "macos",
        target_os = "windows"
    )))]
    let store = unsupported::Unsupported;
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let _ = id;
    Arc::new(store)
}
