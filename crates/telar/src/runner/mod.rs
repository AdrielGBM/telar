//! The runners: what turns a mounted tree, a platform and a renderer into a running application.

#[cfg(all(feature = "android-bare", target_os = "android"))]
mod android;
mod boot;
mod debug_settings;
#[cfg(all(
    feature = "desktop-bare",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
mod desktop;
#[cfg(any(
    all(
        feature = "desktop-bare",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ),
    all(feature = "android-bare", target_os = "android")
))]
mod dev_window;
pub mod font_config;
mod frame_queue;
mod frame_thread;
mod state;
#[cfg(feature = "hardware")]
pub(crate) use debug_settings::process_debug_settings;
#[cfg(feature = "hardware")]
pub(crate) use font_config::offscreen_hardware_font_config;
mod entry;
mod generic;
mod handler;
mod host;
#[cfg(all(
    feature = "desktop-bare",
    feature = "dev",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
mod hot_host;
mod hydration;
mod location;
#[cfg(any(
    feature = "tui",
    all(
        feature = "desktop-bare",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    )
))]
mod logging;
mod multi;
#[cfg(all(feature = "prerender", not(target_arch = "wasm32")))]
mod page_links;
#[cfg(all(feature = "prerender", not(target_arch = "wasm32")))]
mod prerender;
#[cfg(feature = "tui")]
mod tui;
#[cfg(all(feature = "web-dom", target_arch = "wasm32"))]
mod web;

/// The window an app opens with: `from_app`, what `App::window_config` answers, outright replaces whatever the caller passed, including the `[telar.dev.window]` overrides. See [`dev_window::with_dev_overrides`] for why that order. A window that names no application belongs to `identity`, which an untitled one is titled after too.
pub(crate) fn resolved_window(
    from_config: platform_core::WindowConfig,
    from_app: Option<platform_core::WindowConfig>,
    identity: &crate::app_identity::AppIdentity,
) -> platform_core::WindowConfig {
    described_window(from_config, from_app, identity.name()).belonging_to_or(identity.id().clone())
}

/// [`resolved_window`] of an application not named, whose window has no id where neither configuration names one.
fn described_window(
    from_config: platform_core::WindowConfig,
    from_app: Option<platform_core::WindowConfig>,
    app_name: &str,
) -> platform_core::WindowConfig {
    let app_id = from_config.app_id.clone();
    let mut window = from_app.unwrap_or(from_config).titled_or(app_name);
    window.app_id = window.app_id.or(app_id);
    window
}

#[cfg(any(
    all(
        feature = "desktop-bare",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ),
    all(feature = "android-bare", target_os = "android"),
    feature = "tui"
))]
pub(crate) fn overlay_disabled() -> bool {
    std::env::var(telar_protocol::DEVTOOLS_VAR)
        .is_ok_and(|value| telar_protocol::decode_flag(&value) == Ok(false))
}

pub(crate) const FRAME_BUDGET: std::time::Duration =
    std::time::Duration::from_nanos(1_000_000_000 / 60);

// Long, because what it guards against is somebody walking away from a window they left open, and what it must not do is punish somebody who paused to read: a screen being read produces no frames, so timing this from the last frame slept while they were still there.
const IDLE_GRACE: std::time::Duration = std::time::Duration::from_secs(60);

// Enforced in `on_redraw` as well as reported by `about_to_wait`, because a platform may call `on_redraw` on every loop turn rather than only when a frame is due.
const HW_KEEPALIVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

// Only the in-flight frame and the one the render thread is consuming are ever live, so the free-list stays tiny; a larger cap would only hold memory.
const COMMAND_BUF_POOL_CAP: usize = 3;

#[cfg(all(feature = "android-bare", target_os = "android"))]
pub use android::{run_android_app, run_android_app_with_devtools};
pub use boot::{install_application, start_clock};
#[cfg(all(
    feature = "desktop-bare",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
pub use desktop::{open_window, run_desktop_app, run_multi_window_app};
#[cfg(not(target_os = "android"))]
pub use entry::frontend_paths;
#[cfg(all(feature = "previews", not(target_os = "android")))]
pub(crate) use entry::{
    install_preview_text_metrics, preview_conventions, previews_measure_in_cells,
};
pub use entry::{run_app, run_app_with_devtools};
pub use generic::{run_with_platform, run_with_platform_and_renderer};
pub use host::SurfaceWindow;
#[cfg(all(
    feature = "desktop-bare",
    feature = "dev",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
pub use hot_host::run_hot_reload_host;
pub use multi::{build_surface_handler, run_multi_with_platform};
#[cfg(all(feature = "prerender", not(target_arch = "wasm32")))]
pub use prerender::{prerender_page, prerender_views};
#[cfg(feature = "tui")]
pub use tui::{TuiOptions, run_tui_app};
#[cfg(all(feature = "web-dom", target_arch = "wasm32"))]
pub use web::{WebOptions, run_web_app};
