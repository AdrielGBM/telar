//! Which frontend an app runs on.
//!
//! The three predicates below are spelled out at every use rather than named once, because a `cfg` attribute takes no macro: `all(feature = "desktop-bare", not(target_os = "android"), not(target_arch = "wasm32"))` is a window, `all(feature = "web-dom", target_arch = "wasm32")` is a page, and `feature = "tui"` is a terminal.

use crate::app::App;
use crate::app_config::AppConfig;
use crate::app_identity::AppIdentity;

/// Runs `app` on the frontend this build has.
///
/// Which one that is is a *build* decision: a binary compiled with `desktop` opens a window, a `wasm32` one compiled with `web` mounts on a page, one compiled with only `tui` runs in the terminal it was launched from. Both a window and a terminal being compiled in is the case a dev session wants — switching frontend without a rebuild — and there `TELAR_TARGET=tui` picks the terminal, with the window remaining the default.
///
/// This is what [`telar::app!`](telar_macros::app)'s generated `run()` calls, so a `.rsx` app reaches every frontend from one entry point and one source tree.
///
/// A build with `prerender`, started by `cargo telar build --prerender`, writes the page it was asked for instead and exits (see `docs/prerender.md`).
///
/// It draws no overlay. An application that declares `telar-devtools` as an optional dependency gets one through [`run_app_with_devtools`], which `telar::app!` names once `cargo telar dev` or `cargo telar preview` turns that feature on.
pub fn run_app<A: App>(config: AppConfig, app: A, identity: AppIdentity) {
    run_app_with_devtools::<A, ()>(config, app, identity)
}

/// The same, with a devtools overlay of your own drawn over the application.
///
/// The seam is [`DevOverlay`](crate::backend::DevOverlay), and it was reachable only by building a platform by hand: the frame loop has always been generic over the overlay, but every entry point that opens a window for you named the built-in one. This is that entry point with the choice left open.
///
/// Every frontend draws it: over a window's pixels, beside a document's boxes, over a canvas and in a terminal's cells.
pub fn run_app_with_devtools<A: App, D: crate::backend::DevOverlay>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
) {
    #[cfg(all(feature = "prerender", not(target_arch = "wasm32")))]
    if let Some(request) = super::prerender::requested() {
        super::prerender::run(config, app, identity, request);
    }
    #[cfg(feature = "tui")]
    if tui_selected() {
        super::tui::run_tui_app_with_devtools::<A, D>(
            config,
            super::TuiOptions::default(),
            app,
            identity,
        );
        return;
    }
    run_default_frontend::<A, D>(config, app, identity)
}

/// Where the frontend [`run_app`] starts keeps an application's files, for [`install_application`](super::install_application): the system's own directories for a window and a terminal, and nowhere for a browser, which keeps preferences by itself, or for a build that writes a page. A run that shows previews has those directories and reaches nothing else of the person's.
#[cfg(not(target_os = "android"))]
pub fn frontend_paths() -> std::sync::Arc<dyn services_core::AppPathsProvider> {
    #[cfg(all(feature = "prerender", not(target_arch = "wasm32")))]
    if super::prerender::requested().is_some() {
        return std::sync::Arc::new(services_core::NoPaths);
    }
    #[cfg(all(
        feature = "preview",
        any(feature = "desktop-bare", feature = "tui"),
        not(target_arch = "wasm32")
    ))]
    if std::env::var_os(telar_protocol::PREVIEW_VAR).is_some() {
        return std::sync::Arc::new(services_core::PreviewPaths);
    }
    #[cfg(all(
        any(feature = "desktop-bare", feature = "tui"),
        not(target_arch = "wasm32")
    ))]
    let paths = services_core::SystemPaths;
    #[cfg(not(all(
        any(feature = "desktop-bare", feature = "tui"),
        not(target_arch = "wasm32")
    )))]
    let paths = services_core::NoPaths;
    std::sync::Arc::new(paths)
}

/// Whether this run should go to the terminal: because it is the only frontend compiled in, or because it was asked for.
///
/// # Panics
///
/// When [`TARGET_VAR`](telar_protocol::TARGET_VAR) names no [`Frontend`](telar_protocol::Frontend).
#[cfg(feature = "tui")]
fn tui_selected() -> bool {
    use telar_protocol::{Frontend, TARGET_VAR};
    let asked = std::env::var(TARGET_VAR)
        .ok()
        .map(|word| Frontend::parse(&word).unwrap_or_else(|error| panic!("{TARGET_VAR}: {error}")));
    let has_window = cfg!(all(
        feature = "desktop-bare",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ));
    let has_page = cfg!(all(feature = "web-dom", target_arch = "wasm32"));
    !has_window && !has_page || asked == Some(Frontend::Tui)
}

#[cfg_attr(
    not(any(
        all(
            feature = "desktop-bare",
            not(target_os = "android"),
            not(target_arch = "wasm32")
        ),
        all(feature = "web-dom", target_arch = "wasm32")
    )),
    allow(
        clippy::extra_unused_type_parameters,
        reason = "a build with no frontend has nothing to hand the overlay to"
    )
)]
fn run_default_frontend<A: App, D: crate::backend::DevOverlay>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
) {
    #[cfg(all(
        feature = "desktop-bare",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    super::desktop::run_desktop_app_with_devtools::<A, D>(config, app, identity);
    #[cfg(all(
        feature = "web-dom",
        target_arch = "wasm32",
        not(all(
            feature = "desktop-bare",
            not(target_os = "android"),
            not(target_arch = "wasm32")
        ))
    ))]
    super::run_web_app::<A, D>(config, super::WebOptions::default(), app, identity);
    #[cfg(not(any(
        all(
            feature = "desktop-bare",
            not(target_os = "android"),
            not(target_arch = "wasm32")
        ),
        all(feature = "web-dom", target_arch = "wasm32")
    )))]
    {
        let _ = (config, app, identity);
        panic!(
            "this build of telar has no frontend to run on — enable `desktop` for a window, `web` for a page, \
             or `tui` for the terminal"
        );
    }
}

/// Installs what lays text out for the frontend a `cargo telar test` run stands in for, since no runner is going to.
///
/// A terminal build measures in cells, exactly as [`run_tui_app`](super::run_tui_app) does. Anything else measures with the glyph shaper over the faces `config` declares (`[[telar.fonts]]` arrives here through `telar::app!`), so a preview's text takes the room it takes in the window rather than room from a stand-in that could hide an overflow.
#[cfg(all(feature = "previews", not(target_os = "android")))]
pub(crate) fn install_preview_text_metrics(config: &AppConfig) {
    #[cfg(feature = "tui")]
    if tui_selected() {
        super::tui::install_cell_measure(geometry_core::CellSize::default());
        return;
    }
    super::font_config::install_shaper_fonts(config.clone());
}

/// What the surface a `cargo telar test` run stands in for says about itself: a terminal build lays previews out on the cells [`install_preview_text_metrics`] measures in, anything else on pixels, and shortcuts read the same whichever system the run is on.
#[cfg(all(feature = "previews", not(target_os = "android")))]
pub(crate) fn preview_conventions() -> platform_core::SurfaceConventions {
    let conventions = platform_core::SurfaceConventions {
        keyboard: platform_core::KeyboardConvention::Pc,
        ..platform_core::SurfaceConventions::default()
    };
    if previews_measure_in_cells() {
        platform_core::SurfaceConventions {
            grid: geometry_core::LayoutGrid::from(geometry_core::CellSize::default()),
            smooth_wheel: false,
            ..conventions
        }
    } else {
        conventions
    }
}

/// Whether [`install_preview_text_metrics`] measures in terminal cells, where a picture of the preview drawn with glyphs would not be what the terminal shows.
#[cfg(all(feature = "previews", feature = "tui", not(target_os = "android")))]
pub(crate) fn previews_measure_in_cells() -> bool {
    tui_selected()
}

#[cfg(all(feature = "previews", not(feature = "tui"), not(target_os = "android")))]
pub(crate) fn previews_measure_in_cells() -> bool {
    false
}
