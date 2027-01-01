//! The Android backend: an `android-activity` loop, plus the platform facts the NDK answers for.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

#[cfg(all(target_os = "android", feature = "a11y"))]
mod accessibility;
#[cfg(target_os = "android")]
mod adpf;
#[cfg(target_os = "android")]
mod bars;
#[cfg(any(test, target_os = "android"))]
mod dialog_requests;
#[cfg(target_os = "android")]
mod dialogs;
#[cfg(target_os = "android")]
pub mod fonts;
#[cfg(target_os = "android")]
mod hover;
#[cfg(target_os = "android")]
mod insets;
#[cfg(target_os = "android")]
mod intent;
#[cfg(target_os = "android")]
mod navigation;
#[cfg(target_os = "android")]
mod network;
#[cfg(target_os = "android")]
mod paths;
#[cfg(target_os = "android")]
pub mod platform;
#[cfg(any(test, target_os = "android"))]
mod preference_values;
#[cfg(target_os = "android")]
mod preferences;
#[cfg(target_os = "android")]
mod sys_prop;
#[cfg(target_os = "android")]
mod window;

#[cfg(target_os = "android")]
pub use adpf::AdpfSession;
#[cfg(target_os = "android")]
pub use android_activity::AndroidApp;
#[cfg(target_os = "android")]
pub use intent::{AndroidUriOpener, IntentLocation};
#[cfg(target_os = "android")]
pub use paths::AndroidPathsProvider;
#[cfg(target_os = "android")]
pub use platform::AndroidPlatform;
#[cfg(target_os = "android")]
pub use sys_prop::read_sys_prop;
#[cfg(target_os = "android")]
pub use window::AndroidWindow;
