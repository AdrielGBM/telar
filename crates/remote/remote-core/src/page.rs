//! What a page written ahead of time asks for, and waits for.

use std::cell::Cell;

reactive_core::dropless_thread_local! {
    static IS_WRITTEN: Cell<bool> = const { Cell::new(false) };
}

/// Has the thread write a page: nobody is asked for anything but the resources [kept in pages](crate::Keep::in_pages), nothing is followed and no write is sent, so what the page shows is what the browser that opens it starts from.
pub fn write_page() {
    IS_WRITTEN.set(true);
}

pub(crate) fn is_written() -> bool {
    IS_WRITTEN.get()
}

/// What the page being written still waits for, and what it cannot have. Each names its resource and its key.
#[derive(Debug, Default, PartialEq)]
pub struct PageRequests {
    /// Those on their way.
    pub waiting: Vec<String>,
    /// Those that came to nothing, each with why.
    pub failed: Vec<String>,
}

/// Where the requests of the page being written stand.
pub fn page_requests() -> PageRequests {
    crate::cache::page_requests()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "page.test.rs"]
mod tests;
