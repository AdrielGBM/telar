//! Who builds a surface's renderer, and what keeps it running.
//!
//! The frame loop needs a renderer without being allowed to know what one is made of: the two Telar ships need a window that hands out `raw-window-handle` handles, and an installed one may be drawing to a terminal that has none. So [`AppHandler`](super::handler::AppHandler) holds a `dyn RendererHost` built by whichever entry point started the app — the one place where the window type is still concrete enough to say what it can do.
//!
//! The whole renderer lifecycle lives here too: the background build, the device kept warm across a suspend and the render thread are all answers a *particular* renderer gives.

#[cfg(feature = "hardware")]
mod background_build;
mod builtin;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use renderer_core::{RenderBackend, RendererError, RendererFactory};
use telar_protocol::RendererChoice;

use super::frame_queue::{RenderThread, Waker};
use super::frame_thread::spawn_render_thread;

pub(super) use builtin::BuiltinHost;

/// A window the renderers Telar ships can draw on.
///
/// They ask for `raw-window-handle` handles and hold the window from the render thread, which is more than [`platform_core::Window`] promises. Stating it here keeps the requirement with the renderers that have it, rather than on every backend that implements a window.
pub trait SurfaceWindow:
    platform_core::Window + Clone + Send + Sync + HasWindowHandle + HasDisplayHandle + 'static
{
}

impl<W> SurfaceWindow for W where
    W: platform_core::Window + Clone + Send + Sync + HasWindowHandle + HasDisplayHandle + 'static
{
}

/// How a surface answers "what are your OS handles", for an app that embeds native content beside Telar's own frames. Captured as a function pointer by the entry point that knows the window type has any.
pub(super) type RawHandles<W> = fn(&W) -> (Option<RawWindowHandle>, Option<RawDisplayHandle>);

fn raw_handles_of<W: HasWindowHandle + HasDisplayHandle>(
    window: &W,
) -> (Option<RawWindowHandle>, Option<RawDisplayHandle>) {
    (
        window.window_handle().ok().map(|h| h.as_raw()),
        window.display_handle().ok().map(|h| h.as_raw()),
    )
}

/// What depends on the window type: who builds this surface's renderer, and whether it has OS handles to give.
pub(super) struct SurfaceRenderer<W> {
    pub(super) host: Box<dyn RendererHost<W>>,
    pub(super) raw_handles: Option<RawHandles<W>>,
}

impl<W: SurfaceWindow> SurfaceRenderer<W> {
    /// The renderers Telar ships, picked by [`RendererChoice`] and the one the user switched to.
    pub(super) fn builtin() -> Self {
        Self {
            host: Box::new(BuiltinHost::new()),
            raw_handles: Some(raw_handles_of::<W>),
        }
    }
}

impl<W: platform_core::Window + 'static> SurfaceRenderer<W> {
    /// A renderer installed from outside. Raw handles come back `None`: nothing here promises the window has any.
    pub(super) fn installed<F: RendererFactory<W>>(factory: F) -> Self {
        Self {
            host: Box::new(FactoryHost::new(factory)),
            raw_handles: None,
        }
    }
}

/// Wakes the UI loop from any thread: the process's wake where the platform installed one, else the window's own, and none where neither can be handed out.
pub(super) fn loop_wake<W: platform_core::Window>(window: &W) -> Option<Waker> {
    platform_core::loop_waker().or_else(|| window.redraw_waker())
}

/// What a renderer is built from that the handler happens to own: the app's fonts, paths and surface facts.
pub(super) struct RendererRequest<'a> {
    /// Which built-in to build. A host holding a factory ignores it — an installed renderer is not one of these.
    pub(super) backend: RendererChoice,
    pub(super) transparent: bool,
    /// The faces this surface loads and the family it shapes in, from its own `AppConfig`.
    pub(super) fonts: &'a super::font_config::FontSetup,
    pub(super) paths: &'a dyn services_core::AppPathsProvider,
    /// Names the shader-cache directory, which only the hardware build has.
    #[cfg_attr(not(feature = "hardware"), allow(dead_code))]
    pub(super) app_name: &'a str,
    pub(super) debug: renderer_core::DebugSettings,
}

/// What came of asking a host to bring a renderer up.
pub(super) enum RendererStart {
    Started {
        /// Whether to keep submitting frames while the screen is idle. Hardware does, to hold the GPU in an active power state; re-rasterizing an unchanged frame on the CPU buys nothing.
        keepalive: bool,
        label: &'static str,
    },
    /// A build is in flight; until it lands there is no renderer and a frame goes nowhere, so the one that lands is owed one. Only wgpu takes long enough to be worth building in the background.
    #[cfg_attr(not(feature = "hardware"), allow(dead_code))]
    Building,
    Failed(RendererError),
}

/// Whoever knows how to build and drive this surface's renderer.
pub(super) trait RendererHost<W>: 'static {
    /// Brings a renderer up for `window` and puts it on its own thread.
    fn start(&mut self, window: &W, req: &RendererRequest<'_>) -> RendererStart;

    /// Collects a build left running in the background. `None` while there is none or it is still going.
    fn poll(&mut self, _window: &W) -> Option<RendererStart> {
        None
    }

    /// Whether this host's renderer shapes text from font files. See [`RendererFactory::shapes_text`].
    ///
    /// Only the font scan asks, and a build with no shaper has no scan to skip — the question is still worth answering for the hosts that do, so it stays rather than being split across two definitions of the trait.
    #[cfg_attr(not(feature = "shaper"), allow(dead_code))]
    fn shapes_text(&self) -> bool {
        true
    }

    /// What the surface this host draws lays its text out with, opened on it before its tree is built: see [`RendererFactory::text_metrics`]. `None` for a host with no renderer it could build.
    fn text_metrics(&self) -> Option<std::sync::Arc<dyn renderer_core::TextMetrics>>;

    /// The renderer [`start`](Self::start) built that cannot leave the calling thread, for the handler to drive inline. `None` for a host whose renderer went to a thread of its own, which is every native one.
    fn take_inline(&mut self) -> Option<Box<dyn RenderBackend>> {
        None
    }

    /// Whether it builds another renderer when asked for one, as a person who switches does. An installed one is all there is.
    fn can_switch(&self) -> bool {
        false
    }

    /// The thread of the running renderer, or `None` when there is none to leave a frame for.
    fn render_thread(&self) -> Option<&RenderThread>;

    /// Returns only once every renderer this host holds has forgotten them, as [`RenderBackend::forget_frames`] says.
    fn forget_frames(&mut self) {
        if let Some(thread) = self.render_thread() {
            thread.forget_frames();
        }
    }

    /// Retires the render thread, keeping what makes the next [`start`](Self::start) cheap — for hardware, the device with its pipelines and warm caches.
    fn suspend(&mut self);

    /// Retires the render thread and keeps nothing, for a rebuild: transparency and the backend choice are baked into a renderer, so an app that changed its mind must not be handed the old one back.
    fn retire(&mut self);

    /// The renderer for an offscreen surface, driven inline because whoever asked for the frame reads its pixels back in the same call. `None` when this host cannot draw without a surface.
    fn build_offscreen(
        &mut self,
        _window: &W,
        _req: &RendererRequest<'_>,
    ) -> Option<Box<dyn RenderBackend>> {
        None
    }
}

/// Drives an installed [`RendererFactory`] — the host for a frontend Telar knows nothing about.
///
/// Builds inline where the built-in host goes off-thread: a factory's build is its own business, and there is no `Auto` to fall back from and no device worth keeping warm.
pub(super) struct FactoryHost<W, F> {
    factory: F,
    thread: Option<RenderThread>,
    join: Option<std::thread::JoinHandle<Box<dyn RenderBackend + Send>>>,
    /// A renderer that cannot leave this thread, waiting to be taken and driven here.
    inline: Option<Box<dyn RenderBackend>>,
    _window: std::marker::PhantomData<W>,
}

impl<W, F> FactoryHost<W, F> {
    pub(super) fn new(factory: F) -> Self {
        Self {
            factory,
            thread: None,
            join: None,
            inline: None,
            _window: std::marker::PhantomData,
        }
    }
}

impl<W, F> FactoryHost<W, F>
where
    W: 'static,
    F: RendererFactory<W>,
{
    fn build(
        &self,
        window: &W,
        req: &RendererRequest<'_>,
    ) -> Result<renderer_core::BuiltRenderer, RendererError> {
        let fonts = super::font_config::build_font_config(
            req.fonts.clone(),
            &super::font_config::SystemFonts::from_provider(req.paths),
        );
        self.factory.build(
            window,
            renderer_core::RendererBuild {
                fonts: &fonts,
                transparent: req.transparent,
                debug: req.debug,
            },
        )
    }
}

impl<W, F> RendererHost<W> for FactoryHost<W, F>
where
    W: platform_core::Window + 'static,
    F: RendererFactory<W>,
{
    fn start(&mut self, window: &W, req: &RendererRequest<'_>) -> RendererStart {
        let renderer = match self.build(window, req) {
            Ok(renderer) => renderer,
            Err(e) => return RendererStart::Failed(e),
        };
        match renderer {
            renderer_core::BuiltRenderer::Threaded(renderer) => {
                let (thread, join) = spawn_render_thread(renderer, loop_wake(window));
                self.thread = Some(thread);
                self.join = Some(join);
            }
            renderer_core::BuiltRenderer::Inline(renderer) => self.inline = Some(renderer),
        }
        RendererStart::Started {
            keepalive: false,
            label: self.factory.label(),
        }
    }

    fn shapes_text(&self) -> bool {
        self.factory.shapes_text()
    }

    fn text_metrics(&self) -> Option<std::sync::Arc<dyn renderer_core::TextMetrics>> {
        Some(self.factory.text_metrics())
    }

    fn take_inline(&mut self) -> Option<Box<dyn RenderBackend>> {
        self.inline.take()
    }

    fn render_thread(&self) -> Option<&RenderThread> {
        self.thread.as_ref()
    }

    fn suspend(&mut self) {
        self.retire();
    }

    fn retire(&mut self) {
        // The thread waits for frames, so it only ever exits once this end of its queue is gone.
        self.thread = None;
        self.inline = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    fn build_offscreen(
        &mut self,
        window: &W,
        req: &RendererRequest<'_>,
    ) -> Option<Box<dyn RenderBackend>> {
        match self.build(window, req) {
            Ok(renderer_core::BuiltRenderer::Threaded(renderer)) => Some(renderer),
            Ok(renderer_core::BuiltRenderer::Inline(renderer)) => Some(renderer),
            Err(e) => {
                tracing::error!("the installed renderer could not be built offscreen: {e}");
                None
            }
        }
    }
}
