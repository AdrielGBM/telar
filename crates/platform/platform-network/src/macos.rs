//! The path monitor of the Network framework.

use std::ffi::{c_char, c_int, c_void};

use block2::{Block, RcBlock};
use platform_core::Connection;

/// `nw_path_status_satisfied` and `nw_path_status_unsatisfied`; what is left is a path that would have to be asked for first.
const SATISFIED: c_int = 1;
const UNSATISFIED: c_int = 2;

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_path_monitor_create() -> *mut c_void;
    fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: *mut c_void);
    fn nw_path_monitor_set_update_handler(
        monitor: *mut c_void,
        handler: &Block<dyn Fn(*mut c_void)>,
    );
    fn nw_path_monitor_start(monitor: *mut c_void);
    fn nw_path_get_status(path: *mut c_void) -> c_int;
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: *mut c_void) -> *mut c_void;
}

pub fn watch_system(on_change: impl Fn(Connection) + Send + 'static) {
    let handler = RcBlock::new(move |path: *mut c_void| {
        // SAFETY: the monitor hands over a path that lives through this call.
        on_change(connection_of(unsafe { nw_path_get_status(path) }));
    });
    // SAFETY: the monitor copies the block, whose closure is `Send` and is called on the serial queue made here; neither the monitor nor the queue is ever released, so both live as long as the process.
    unsafe {
        let monitor = nw_path_monitor_create();
        if monitor.is_null() {
            return;
        }
        let queue = dispatch_queue_create(c"telar.network".as_ptr(), std::ptr::null_mut());
        nw_path_monitor_set_queue(monitor, queue);
        nw_path_monitor_set_update_handler(monitor, &handler);
        nw_path_monitor_start(monitor);
    }
}

fn connection_of(status: c_int) -> Connection {
    match status {
        SATISFIED => Connection::Online,
        UNSATISFIED => Connection::Offline,
        _ => Connection::Unknown,
    }
}
