//! What the browser says of the page as a whole: whether anybody can see it, and whether it is online.

use platform_core::{AppAttention, Connection};

use crate::dom;

/// Whether anybody can see the page now. A browser tells a page it is in front and not whether somebody is on it, so one that shows is one being used.
pub fn read_attention() -> AppAttention {
    match dom::document().hidden() {
        true => AppAttention::Hidden,
        false => AppAttention::Focused,
    }
}

/// Whether the browser has a network now.
pub fn read_connection() -> Connection {
    match dom::window().navigator().on_line() {
        true => Connection::Online,
        false => Connection::Offline,
    }
}
