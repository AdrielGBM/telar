//! What Windows tells a process it is about to end: a console of its handlers, and a session that ends of the windows on it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, PoisonError};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Console::{
    CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, SetConsoleCtrlHandler,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
    WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
};
use windows_sys::core::BOOL;

use crate::OnRequest;

/// The console's handler and the window are the process's, so what stands behind them is too.
static WATCHING: Mutex<Option<Arc<Watching>>> = Mutex::new(None);

struct Watching {
    on_request: OnRequest,
    /// Whether Ctrl+C or Ctrl+Break came since the watch began.
    is_asked: AtomicBool,
    is_over: Mutex<bool>,
    ended: Condvar,
}

pub(crate) fn begin(on_request: OnRequest) {
    let begun = Arc::new(Watching {
        on_request,
        is_asked: AtomicBool::new(false),
        is_over: Mutex::new(false),
        ended: Condvar::new(),
    });
    let replaced = lock().replace(begun);
    if let Some(replaced) = replaced {
        replaced.finish();
    }
    static LISTENING: Once = Once::new();
    LISTENING.call_once(listen);
}

pub(crate) fn end(watched: &OnRequest) {
    let ended = lock().take_if(|watching| Arc::ptr_eq(&watching.on_request, watched));
    if let Some(ended) = ended {
        ended.finish();
    }
}

fn lock() -> MutexGuard<'static, Option<Arc<Watching>>> {
    WATCHING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn watching() -> Option<Arc<Watching>> {
    lock().clone()
}

impl Watching {
    fn finish(&self) {
        *self.is_over.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.ended.notify_all();
    }

    /// Asks for the end and waits until the watch is over, since Windows ends the process as soon as whoever it told answers.
    fn ask_and_wait(&self) {
        (self.on_request)();
        let is_over = self.is_over.lock().unwrap_or_else(PoisonError::into_inner);
        drop(
            self.ended
                .wait_while(is_over, |is_over| !*is_over)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

fn listen() {
    // SAFETY: the handler is a function of this module, which is never unloaded while the process has a loop of its own to end.
    if unsafe { SetConsoleCtrlHandler(Some(on_console), 1) } == 0 {
        tracing::warn!(
            "could not listen to the console: {}",
            std::io::Error::last_os_error()
        );
    }
    let spawned = std::thread::Builder::new()
        .name("telar-termination".into())
        .spawn(hold_window);
    if let Err(e) = spawned {
        tracing::warn!("could not listen for the session ending: {e}");
    }
}

/// Windows runs this on a thread it starts for it.
unsafe extern "system" fn on_console(control: u32) -> BOOL {
    let Some(watching) = watching() else {
        return 0;
    };
    match control {
        CTRL_C_EVENT | CTRL_BREAK_EVENT => {
            if watching.is_asked.swap(true, Ordering::Relaxed) {
                return 0;
            }
            (watching.on_request)();
            1
        }
        CTRL_CLOSE_EVENT => {
            watching.ask_and_wait();
            1
        }
        _ => 0,
    }
}

/// Holds a window nobody sees and answers what is sent to it, for as long as the process lives: only a top-level window hears that the session ends, and a console application has none.
fn hold_window() {
    let class: Vec<u16> = "TelarTermination\0".encode_utf16().collect();
    // SAFETY: `class` is null-terminated and outlives every call naming it, and the window and its messages stay on this thread.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..WNDCLASSW::default()
        });
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            tracing::warn!(
                "could not listen for the session ending: {}",
                std::io::Error::last_os_error()
            );
            return;
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            // Zero says that another application kept the session from ending.
            if wparam != 0
                && let Some(watching) = watching()
            {
                watching.ask_and_wait();
            }
            0
        }
        // SAFETY: the arguments are the ones the window was sent.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
