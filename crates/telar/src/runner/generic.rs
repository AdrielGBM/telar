//! The backend-agnostic entry point: the runner a frontend hands its own platform to.

use platform_core::{Platform, PlatformError};
use renderer_core::RendererFactory;
use services_core::AppPathsProvider;
use std::sync::Arc;
use ui_tree::DevOverlay;

use crate::app::App;
use crate::app_config::AppConfig;
use crate::app_identity::AppIdentity;

use super::boot::{StoredChoices, SurfaceBoot, split_config};
use super::host::{SurfaceRenderer, SurfaceWindow};
use super::location::LocationBinding;

/// Drive a full rsx app on an arbitrary [`Platform`] backend. This is the backend-agnostic entry point: an out-of-tree backend (e.g. a Wayland layer-shell `Platform`) constructs its own platform and paths provider and calls this, with no winit dependency. [`crate::run_app`] is the winit-defaulting convenience wrapper over it.
///
/// The whole event → reactive → layout → render → present bridge (`AppHandler`) is already generic over the window type, so this simply reads the stored backend, resolves the renderer backend, applies the app's optional [`App::window_config`] override, and hands a fresh handler to `platform.run`.
///
/// The window has to be a [`SurfaceWindow`]: this entry point draws with the renderers Telar ships, and both need a real surface behind it. A backend whose window is not one uses [`run_with_platform_and_renderer`].
pub fn run_with_platform<P, A, D>(
    platform: P,
    config: AppConfig,
    paths: Arc<dyn AppPathsProvider>,
    app: A,
    identity: AppIdentity,
) -> Result<(), PlatformError>
where
    P: Platform,
    P::Window: SurfaceWindow,
    A: App,
    D: DevOverlay,
{
    run_on_platform::<P, A, D>(
        platform,
        config,
        paths,
        app,
        identity,
        SurfaceRenderer::builtin(),
        None,
        None,
    )
}

/// The same, drawing through a renderer you install rather than one of Telar's.
///
/// The seam for a frontend Telar knows nothing about: the factory is handed the platform's own window and returns any [`renderer_core::RenderBackend`], which the frame pipeline drives on its own thread exactly as it drives the built-in pair. Nothing here asks the window for a GPU surface, so a terminal backend can implement plain [`platform_core::Window`] and stop there.
///
/// Two consequences: `RendererChoice` and the `telar.backend` preference are ignored, and `AppContext`'s raw window/display handles come back `None`, since this path never required the window to have any.
pub fn run_with_platform_and_renderer<P, F, A, D>(
    platform: P,
    factory: F,
    config: AppConfig,
    paths: Arc<dyn AppPathsProvider>,
    app: A,
    identity: AppIdentity,
) -> Result<(), PlatformError>
where
    P: Platform,
    P::Window: Clone + 'static,
    F: RendererFactory<P::Window>,
    A: App,
    D: DevOverlay,
{
    run_on_platform::<P, A, D>(
        platform,
        config,
        paths,
        app,
        identity,
        SurfaceRenderer::installed(factory),
        None,
        None,
    )
}

/// The boot every runner shares. `location` is the address the caller keeps for this platform; `None` asks the platform for its own. `hydration` is the prerendered page the surface takes over, whose inputs the first tree is built from.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_on_platform<P, A, D>(
    mut platform: P,
    config: AppConfig,
    paths: Arc<dyn AppPathsProvider>,
    app: A,
    identity: AppIdentity,
    renderer: SurfaceRenderer<P::Window>,
    location: Option<LocationBinding>,
    hydration: Option<super::hydration::Hydration>,
) -> Result<(), PlatformError>
where
    P: Platform,
    P::Window: Clone + 'static,
    A: App,
    D: DevOverlay,
{
    let (window, fonts, uri_schemes) = split_config(config);
    let choices = match hydration {
        Some(_) => StoredChoices::AfterHydration,
        None => StoredChoices::Now,
    };
    let boot = SurfaceBoot::new(
        identity.name(),
        Some(identity.id()),
        paths,
        fonts,
        uri_schemes,
        choices,
        super::debug_settings::process_debug_settings(),
    );
    let window = super::resolved_window(window, app.window_config(), &identity);
    let location = location.or_else(|| platform.location_source().map(LocationBinding::new));
    let mut handler = boot.handler::<P::Window, D>(
        Box::new(crate::app_runtime::LocalApp(app)),
        window.shown_title(),
        renderer,
    );
    handler.conventions = platform.surface_conventions();
    handler.location = location;
    handler.hydration = hydration;
    platform.run(window, handler)
}
