//! Telar's browser platform: a surface, input, and the animation-frame loop that drives them.
//!
//! Compiles to nothing off `wasm32`, so the crate can sit in the workspace and be checked by a host build without pulling `web-sys` into one.
//!
//! What it deliberately does *not* do is decide how a frame is drawn. It hands a host element to whichever renderer was installed — a canvas the GPU presents into, or the DOM itself — exactly as the terminal and desktop platforms hand over a window.

#![cfg(target_arch = "wasm32")]
#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod clipboard;
mod dialogs;
mod dom;
mod hover;
mod keyboard;
mod lifecycle;
mod location;
mod log;
mod map;
mod platform;
mod preferences;
mod reserved_keys;
mod served;
mod storage;
mod time;
mod uri;
mod window;

pub use clipboard::WebClipboard;
pub use dialogs::WebFileDialogs;
pub use dom::{host as host_element, page_setting, safe_area_insets, set_document_language};
pub use hover::{hover_of, read as read_pointer_hover};
pub use keyboard::keyboard_convention;
pub use location::WebLocation;
pub use log::install_console_logging;
pub use platform::{IDLE_ATTRIBUTE, PageNames, WebPlatform, WebPlatformConfig};
pub use preferences::{MediaAnswers, read as read_system_preferences};
pub use reserved_keys::{in_a_tab as keys_reserved_in_a_tab, read as read_reserved_keys};
pub use served::{ServedState, parse_served_state, served_state};
pub use storage::WebStorage;
pub use uri::WebUriOpener;
pub use window::{Measured, WebWindow};
