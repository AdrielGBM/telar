//! The connectivity hint of the IP helper, which Windows has since Windows 10 version 2004.

use std::ffi::c_void;

use platform_core::Connection;
use windows_sys::Win32::Foundation::{HANDLE, WIN32_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK;
use windows_sys::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess,
    NetworkConnectivityLevelHintInternetAccess, NetworkConnectivityLevelHintNone,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

type OnChange = Box<dyn Fn(Connection) + Send>;

type NotifyHintChange = unsafe extern "system" fn(
    PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK,
    *const c_void,
    u8,
    *mut HANDLE,
) -> WIN32_ERROR;

pub fn watch_system(on_change: impl Fn(Connection) + Send + 'static) {
    let Some(notify) = notify_hint_change() else {
        return;
    };
    // Never freed: the system may call back for as long as the process lives.
    let on_change = Box::into_raw(Box::new(Box::new(on_change) as OnChange));
    let mut watch: HANDLE = std::ptr::null_mut();
    // SAFETY: `notify` is the system function of that name, `on_change` outlives every call of `hinted`, and `watch` is written before the call returns.
    unsafe { notify(Some(hinted), on_change.cast(), 1, &mut watch) };
}

/// The function, looked up rather than linked: an application linked to one its Windows lacks does not start.
fn notify_hint_change() -> Option<NotifyHintChange> {
    // SAFETY: the name is a string that ends in a zero, and the system's own directory is the only one searched.
    let library = unsafe {
        LoadLibraryExW(
            windows_sys::core::w!("iphlpapi.dll"),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if library.is_null() {
        return None;
    }
    // SAFETY: `library` was just loaded and is never freed, and the name is a string that ends in a zero.
    let found = unsafe {
        GetProcAddress(
            library,
            c"NotifyNetworkConnectivityHintChange".as_ptr().cast(),
        )
    }?;
    // SAFETY: the system documents the function of that name with this signature.
    Some(unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, NotifyHintChange>(found)
    })
}

unsafe extern "system" fn hinted(context: *const c_void, hint: NL_NETWORK_CONNECTIVITY_HINT) {
    // SAFETY: `context` is the pointer `watch_system` handed over, which is never freed. The system serializes these calls.
    let on_change = unsafe { &*context.cast::<OnChange>() };
    // Unwinding into the system's thread is not allowed.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        on_change(connection_of(hint))
    }));
}

fn connection_of(hint: NL_NETWORK_CONNECTIVITY_HINT) -> Connection {
    #[allow(non_upper_case_globals)]
    match hint.ConnectivityLevel {
        NetworkConnectivityLevelHintNone => Connection::Offline,
        NetworkConnectivityLevelHintInternetAccess
        | NetworkConnectivityLevelHintConstrainedInternetAccess => Connection::Online,
        _ => Connection::Unknown,
    }
}
