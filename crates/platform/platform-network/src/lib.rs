//! Whether the system has a network, for the platforms that run as a process of their own on a desktop system.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

use platform_core::Connection;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(all(target_os = "linux", feature = "portal"))]
mod portal;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
use macos::watch_system;
#[cfg(all(target_os = "linux", feature = "portal"))]
use portal::watch_system;
#[cfg(target_os = "windows")]
use windows::watch_system;

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    all(target_os = "linux", feature = "portal")
)))]
fn watch_system(_on_change: impl Fn(Connection) + Send + 'static) {}

/// Calls `on_change` with what the system says of the network, from a thread of its own, as soon as it answers and again as that changes, for as long as the process lives. Never calls it where the system has nobody to ask, which leaves the application at [`Connection::Unknown`].
pub fn watch(on_change: impl Fn(Connection) + Send + 'static) {
    watch_system(on_change);
}
