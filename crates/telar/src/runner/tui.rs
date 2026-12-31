//! Starting an app on the terminal backend.

use std::sync::Arc;

use geometry_core::CellSize;
use platform_tui::{OscClipboard, TuiPlatform, TuiPlatformConfig};
use renderer_tui::{CellMetrics, ColorDepth, TuiConfig, TuiRendererFactory};
use services_core::{AppPathsProvider, SystemPaths};
use ui_tree::DevOverlay;

use crate::app::App;
use crate::app_config::AppConfig;
use crate::app_identity::AppIdentity;

/// How a terminal app is set up. Everything here is a property of the *terminal*, not of the application, which is why none of it lives in [`AppConfig`].
#[derive(Clone, Debug)]
pub struct TuiOptions {
    /// How many logical pixels one character cell stands for. Raising it makes a layout authored for the desktop occupy fewer cells; the default is the proportion of a typical monospace face.
    pub cell: CellSize,
    /// `None` asks the terminal what it can do. Set it to override a terminal that under-reports.
    pub depth: Option<ColorDepth>,
    /// Whether the mouse is reported to the app.
    pub mouse: bool,
    /// Whether Ctrl+C asks the app to close. See `TuiPlatformConfig::quit_on_ctrl_c`.
    pub quit_on_ctrl_c: bool,
}

impl Default for TuiOptions {
    fn default() -> Self {
        Self {
            cell: CellSize::default(),
            depth: None,
            mouse: true,
            quit_on_ctrl_c: true,
        }
    }
}

/// Makes the active surface measure its text in terminal cells, as everything built after it expects to.
pub(super) fn install_cell_measure(cell: CellSize) {
    ui_core::init_surface_text_metrics(Arc::new(CellMetrics::new(cell)));
}

/// Runs an app in the terminal it was launched from.
///
/// The one thing that has to happen before anything else is the measurer: layout asks how wide a string is while the tree is being built, and the answer here is a count of cells rather than a shaped advance.
pub fn run_tui_app<A: App>(config: AppConfig, options: TuiOptions, app: A, identity: AppIdentity) {
    run_tui_app_with_devtools::<A, ()>(config, options, app, identity);
}

/// The same, drawing `D` over the application in cells. `TELAR_DEVTOOLS=0` turns it off, as it does over a window.
pub(super) fn run_tui_app_with_devtools<A: App, D: DevOverlay>(
    config: AppConfig,
    options: TuiOptions,
    app: A,
    identity: AppIdentity,
) {
    if super::overlay_disabled() {
        run_tui_with_overlay::<A, ()>(config, options, app, identity);
    } else {
        run_tui_with_overlay::<A, D>(config, options, app, identity);
    }
}

fn run_tui_with_overlay<A: App, D: DevOverlay>(
    config: AppConfig,
    options: TuiOptions,
    app: A,
    identity: AppIdentity,
) {
    super::logging::install_file(&SystemPaths, identity.name());
    install_cell_measure(options.cell);
    services_core::set_clipboard(Arc::new(OscClipboard::new(std::io::stdout())));
    services_core::set_uri_opener(Arc::new(services_core::SystemOpener));

    let paths: Arc<dyn AppPathsProvider> = Arc::new(SystemPaths);
    let platform = TuiPlatform::new(TuiPlatformConfig {
        cell: options.cell,
        mouse: options.mouse,
        quit_on_ctrl_c: options.quit_on_ctrl_c,
        termination: config.termination,
        ..TuiPlatformConfig::default()
    });
    let factory = TuiRendererFactory::new(TuiConfig {
        cell: options.cell,
        depth: options.depth.unwrap_or_else(ColorDepth::detect),
        ..TuiConfig::default()
    });

    if let Err(e) = super::generic::run_on_platform::<_, A, D>(
        platform,
        config,
        paths,
        app,
        identity,
        super::host::SurfaceRenderer::installed(factory),
        Some(super::location::LocationBinding::remembered(Box::new(
            platform_core::ArgumentLocation::from_env(),
        ))),
        None,
    ) {
        // The terminal is restored by the platform's own teardown and by its panic hook, so by the time this prints, the message lands on a shell the user can read it in.
        eprintln!("telar: {e}");
        std::process::exit(1);
    }
}
