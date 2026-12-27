//! Starting a desktop app, and opening a second window on the running loop.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use platform_core::{PlatformError, SurfaceId, Termination};
use platform_desktop::{DesktopPathsProvider, WinitPlatform, WinitWindow, request_dynamic_surface};
use services_core::AppPathsProvider;
use ui_tree::DevOverlay;

use crate::app::App;
use crate::app_config::AppConfig;
use crate::app_identity::AppIdentity;
use crate::surface::{SurfaceControl, SurfaceToken};

/// Installs the desktop's logging and services and opens its event loop, ending the process when there is no loop to open.
pub(super) fn start_desktop(termination: Termination) -> WinitPlatform {
    super::logging::install_stderr();
    #[cfg(feature = "dialogs")]
    platform_desktop::DesktopFileDialogs::install();
    #[cfg(feature = "clipboard")]
    platform_desktop::DesktopClipboard::install();
    platform_desktop::DesktopUriOpener::install();
    match WinitPlatform::try_new() {
        Ok(platform) => platform.with_termination(termination),
        Err(e) => {
            tracing::error!("Failed to create event loop: {e}");
            // Exit non-zero so launchers and scripts see the failed startup instead of a clean exit.
            std::process::exit(1);
        }
    }
}

/// Ends the process with a failure when the event loop stopped on an error, so launchers and scripts see it.
pub(super) fn exit_on_error(result: Result<(), PlatformError>) {
    if let Err(e) = result {
        tracing::error!("Event loop exited with error: {e}");
        std::process::exit(1);
    }
}

fn run_desktop_with_overlay<A: App, D: DevOverlay>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
) {
    let platform = start_desktop(config.termination);
    let config = super::dev_window::with_dev_overrides(config);
    exit_on_error(super::generic::run_on_platform::<_, A, D>(
        platform,
        config,
        Arc::new(DesktopPathsProvider),
        app,
        identity,
        super::host::SurfaceRenderer::builtin(),
        Some(super::location::LocationBinding::for_window(Box::new(
            platform_core::ArgumentLocation::from_env(),
        ))),
        None,
    ));
}

/// Starts an application on the desktop backend, with no overlay.
pub fn run_desktop_app<A: App>(config: AppConfig, app: A, identity: AppIdentity) {
    run_desktop_app_with_devtools::<A, ()>(config, app, identity)
}

/// The same, drawing `D` over the application.
///
/// `D` is any [`DevOverlay`]: it is handed the frame's draw commands and returns what to draw in their place, so an inspector of your own — a layout ruler, a state dump, an in-house profiler — composes over the tree exactly as the overlay of [`telar-devtools`](https://docs.rs/telar-devtools) does. `()` installs none.
///
/// `TELAR_DEVTOOLS=0` still turns it off, whichever overlay it is: the variable means *no overlay on this run*, not *not that one*.
pub(super) fn run_desktop_app_with_devtools<A: App, D: DevOverlay>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
) {
    if super::overlay_disabled() {
        run_desktop_with_overlay::<A, ()>(config, app, identity);
    } else {
        run_desktop_with_overlay::<A, D>(config, app, identity);
    }
}

struct WinitSurfaceControl {
    close: Arc<AtomicBool>,
}

impl SurfaceControl for WinitSurfaceControl {
    fn close(&self) {
        self.close.store(true, Ordering::Relaxed);
    }
    fn is_closing(&self) -> bool {
        self.close.load(Ordering::Relaxed)
    }
}

/// Opens a **full `App`** in its own top-level window on the already-running single-thread multi-surface runner — the app is moved in (so it may be `!Send`, e.g. hold `Rc` state), keeps the one shared reactive runtime, and gets its own `Surface` world and `on_frame` driven. It hosts a real `App`, so a caller can move a live sub-app (a detached tab, with its state and background work) into a window. Returns a token; dropping it, or the window's own close, tears the window down. Only meaningful while [`run_multi_window_app`] is running.
///
/// `config` is the window's, as [`run_multi_window_app`] takes one: the app's own [`App::window_config`] wins over its window, whose title falls back to the running app's name, and its faces and family are what the window sets text in. The window is the running app's, so it goes by that app's id unless it names one, keeps its directories and preferences, and is put on the conventions of the surface that opens it, which the same platform shows.
///
/// # Panics
///
/// When no runner has installed the app's name, which [`run_multi_window_app`] does before it opens its first window.
pub fn open_window<A: App>(config: AppConfig, app: A) -> SurfaceToken {
    let app_name = services_core::app_paths::name()
        .expect("open_window opens a window of a running app, so its runner has named it");
    let window = super::described_window(config.window.clone(), app.window_config(), &app_name);
    let handler = super::build_surface_handler::<WinitWindow, _>(
        crate::app_runtime::LocalApp(app),
        Arc::new(DesktopPathsProvider),
        &app_name,
        AppConfig {
            window: window.clone(),
            ..config
        },
        ui_core::surface_conventions(),
    );
    let close = request_dynamic_surface(window, handler);
    SurfaceToken::new(Box::new(WinitSurfaceControl { close }))
}

/// Runs one app in a native window (like [`run_app`](crate::run_app)) but under the single-thread multi-surface runner — so the app can call [`open_window`] to move a live sub-app into a further top-level window that shares its one reactive runtime (e.g. a detached tab). The app may be `!Send`.
pub fn run_multi_window_app<A: App>(config: AppConfig, app: A, identity: AppIdentity) {
    let platform = start_desktop(config.termination);
    let window = super::resolved_window(config.window.clone(), app.window_config(), &identity);
    let config = AppConfig { window, ..config };
    let app = RefCell::new(Some(app));
    exit_on_error(super::run_multi_with_platform(
        platform,
        vec![(SurfaceId(0), config)],
        |_id| Arc::new(DesktopPathsProvider) as Arc<dyn AppPathsProvider>,
        move |_id| {
            app.borrow_mut()
                .take()
                .expect("windowed app factory is called once")
        },
        identity,
    ));
}
