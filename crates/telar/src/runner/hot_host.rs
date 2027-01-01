//! The `cargo telar dev` host: a binary that loads the app from a dylib and reloads it in place.

use std::sync::Arc;

use platform_core::Platform;
use platform_desktop::{DesktopPathsProvider, WinitWindow};
use telar_protocol::HOT_PORT_VAR;

use crate::app_runtime::AppRuntime;

use crate::app_identity::AppIdentity;

use super::boot::{StoredChoices, SurfaceBoot, split_config};

/// Runs the dev host: a window whose application comes from a dylib and is swapped on each rebuild, with `D` drawn over it.
///
/// `D` lives in the host and survives every swap. `telar::app!` names `telar-devtools` here when the application declares it, and `()` otherwise. `TELAR_DEVTOOLS=0` installs no overlay, whichever `D` is.
pub fn run_hot_reload_host<D: ui_tree::DevOverlay>(
    lib_path: &str,
    hot_port: &str,
    config: crate::app_config::AppConfig,
    identity: AppIdentity,
) {
    if super::overlay_disabled() {
        run_hot_reload_host_with::<()>(lib_path, hot_port, config, identity);
    } else {
        run_hot_reload_host_with::<D>(lib_path, hot_port, config, identity);
    }
}

fn run_hot_reload_host_with<D: ui_tree::DevOverlay>(
    lib_path: &str,
    hot_port: &str,
    config: crate::app_config::AppConfig,
    identity: AppIdentity,
) {
    let platform = super::desktop::start_desktop(config.termination);
    let Ok(port) = hot_port.parse::<u16>() else {
        tracing::error!("invalid {HOT_PORT_VAR} value: {hot_port}");
        std::process::exit(1);
    };
    let paths: Arc<dyn services_core::AppPathsProvider> = Arc::new(DesktopPathsProvider);
    let (window, fonts, uri_schemes) = split_config(super::dev_window::with_dev_overrides(config));
    // Installed before the library loads, because the guest is handed the fonts, paths and store installed here.
    #[cfg(feature = "shaper")]
    super::font_config::install_window_fonts(&fonts, paths.as_ref());
    let boot = SurfaceBoot::new(
        identity.name(),
        Some(identity.id()),
        paths,
        fonts,
        uri_schemes,
        StoredChoices::Now,
        super::debug_settings::process_debug_settings(),
    );
    // SAFETY: the library is the one `cargo telar dev` built from this app against this telar and named to the host it started.
    let initial_app = match unsafe { crate::hot::load_hot_app(std::path::Path::new(lib_path)) } {
        Ok(app) => app,
        Err(e) => {
            tracing::error!("failed to load dylib: {e}");
            std::process::exit(1);
        }
    };
    let hot = crate::hot::listen_hot_reload(port);
    let window = super::resolved_window(window, initial_app.window_config(), &identity);
    let mut handler = boot.handler::<WinitWindow, D>(
        Box::new(initial_app),
        window.shown_title(),
        super::host::SurfaceRenderer::builtin(),
    );
    handler.conventions = platform.surface_conventions();
    handler.hot = Some(hot);
    handler.location = Some(super::location::LocationBinding::for_window(Box::new(
        platform_core::ArgumentLocation::from_env(),
    )));
    super::desktop::exit_on_error(platform.run(window, handler));
}
