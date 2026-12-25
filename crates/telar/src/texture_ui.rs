//! A Telar UI that composes into a texture the application owns, at a resolution the application picks.
//!
//! The mirror of [`gpu::image`](crate::gpu::image). There, an application fills a texture and Telar places it in its frame; here, Telar draws inside a picture the application is assembling. Both directions leave Telar not knowing what the rest of the picture is of, which is the whole of the arrangement: it needs a *where* and a *how big*, never a *what*.
//!
//! Three independent axes fall out of it, and they are deliberately not packaged together:
//!
//! - **Where Telar composes.** Into a window, or into somebody else's texture. A shell treating its UI as a layer it composites itself, a video editor putting its UI in the frame it encodes, a thumbnail with no window and no trip through the CPU.
//! - **At what resolution.** A [`TextureUi`] lays out against its own target, so a UI at 320×180 and the window chrome around it are two trees at two resolutions in one window. A viewport that renders at half resolution while it is being dragged is the same axis from the other end.
//! - **On which grid the text lands.** That one is a `TextStyle` axis ([`Raster`](crate::Raster)), not a property of this type, so it is available to a window tree as much as to this one.
//!
//! The tree here is a real Telar tree: layout, hit-testing, scroll, overlays, motion and i18n all work. It owns its own [`Surface`], so its layout world, overlay registry and focus are its own — that is what lets it live beside a window tree on the same thread without the two reaching into each other.
//!
//! The application drives it. There is no event loop and no window: [`render`](TextureUi::render) composes one frame when asked, and [`on_event`](TextureUi::on_event) takes events the application forwards, mapped back through [`place_in`](TextureUi::place_in) into the texture's own coordinates.

use geometry_core::{Rect, Size, Transform};
use layout_core::LayoutError;
use platform_core::Event;
use renderer_core::{Color, RenderBackend, RendererError};
use renderer_hardware::HardwareRenderer;
use renderer_hardware::gpu::wgpu;
use ui_core::{EventResult, LayoutItem, SurfaceCanvas};

/// Why a [`TextureUi`] could not be built.
#[derive(Debug)]
pub enum TextureUiError {
    /// The content's layout tree could not be assembled.
    Layout(LayoutError),
    /// No GPU renderer could be built against the shared device.
    Renderer(RendererError),
}

impl std::fmt::Display for TextureUiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Layout(e) => write!(f, "texture UI layout failed: {e}"),
            Self::Renderer(e) => write!(f, "texture UI renderer failed: {e:?}"),
        }
    }
}

impl std::error::Error for TextureUiError {}

impl From<LayoutError> for TextureUiError {
    fn from(e: LayoutError) -> Self {
        Self::Layout(e)
    }
}

impl From<RendererError> for TextureUiError {
    fn from(e: RendererError) -> Self {
        Self::Renderer(e)
    }
}

/// A Telar UI composed into an application-owned texture. See the module documentation.
pub struct TextureUi {
    renderer: HardwareRenderer<platform_headless::HeadlessWindow>,
    canvas: SurfaceCanvas,
    width: u32,
    height: u32,
    pixel_ratio: f32,
    clear_color: Color,
}

impl TextureUi {
    /// Builds a UI that composes into `target`.
    ///
    /// `build` runs with this UI's surface active, so the content's layout nodes, overlays and effects are allocated in *its* world rather than in whatever surface happened to be active. What it creates lives as long as this UI, not as long as the scope `new` was called in.
    ///
    /// `pixel_ratio` is the target's device-pixel ratio: the tree is laid out at `target size / pixel_ratio` logical pixels and drawn at the target's pixel size. Pass `1.0` for a target whose pixels *are* its layout units — a 320×180 sprite, say.
    ///
    /// Requirements on `target`: it must come from the device Telar lends ([`gpu::shared`](crate::gpu::shared)) and carry `RENDER_ATTACHMENT` usage; its format decides the format this renderer's pipelines are built against, so it must be renderable and blendable. The application keeps ownership in every sense that matters — it decides the size, the format and when the contents change; Telar only draws into it when asked.
    pub fn new(
        target: wgpu::Texture,
        pixel_ratio: f32,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Self, TextureUiError> {
        Self::with_fonts(
            target,
            pixel_ratio,
            crate::runner::font_config::FontSetup::default(),
            build,
        )
    }

    /// [`new`](Self::new) carrying fonts of its own — `faces` embedded or on disk, and `family` naming which of them its text shapes in — in the same shape [`AppConfig`](crate::AppConfig) takes them. The reason to reach for it is a face drawn on a pixel grid, to pair with [`Raster::Pixel`](crate::Raster::Pixel).
    ///
    /// **Loading a face is not choosing it**, which is what `font_family` is for: without it the face is loaded and the platform's own is drawn, which looks like the file failed to load and did not.
    ///
    /// The faces join the one font database every shaper is built from, so they stay loaded for the rest of the process and a window already drawing takes them too. The *family*, though, is this surface's own — the root of its text cascade, changed later with [`set_font_family`](crate::set_font_family) inside it — so a pixel face here and a different one in the window around it are two configurations rather than one process-wide setting they would have to share.
    pub fn with_fonts(
        target: wgpu::Texture,
        pixel_ratio: f32,
        fonts: crate::runner::font_config::FontSetup,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Self, TextureUiError> {
        let (width, height) = (target.width(), target.height());
        let family = fonts.family.clone();
        let renderer = HardwareRenderer::for_texture(
            target,
            None,
            false,
            crate::runner::offscreen_hardware_font_config(fonts),
            crate::runner::process_debug_settings(),
        )?;

        let pixel_ratio = pixel_ratio.max(f32::MIN_POSITIVE);
        let canvas = SurfaceCanvas::new(logical_size(width, height, pixel_ratio), || {
            ui_core::init_surface_text_metrics(std::sync::Arc::new(renderer_text::ShaperMetrics));
            ui_core::init_surface_font_family(family);
            ui_core::set_surface_scale_factor(pixel_ratio);
            build()
        })?;

        let ui = Self {
            renderer,
            canvas,
            width,
            height,
            pixel_ratio,
            // Telar's own target is cleared to transparency so the composed frame carries only what the tree drew; the application's texture then keeps everything the frame left uncovered. A `LoadOp::Load` here instead would read a multisample target the resolve already discarded.
            clear_color: Color::TRANSPARENT,
        };
        ui.lay_out();
        Ok(ui)
    }

    /// The color Telar's own frame starts from before the tree draws, blended into the application's texture afterwards. Transparent by default, which is what composing *into* a picture means; an opaque color makes the UI own every pixel of the target instead.
    ///
    /// A color and not an `Option`: "keep what was there" is what the blend already does, and asking the frame's own target to load instead would read a multisample surface the previous resolve discarded.
    pub fn set_clear_color(&mut self, clear_color: Color) {
        self.clear_color = clear_color;
    }

    /// Points the UI at a new texture and re-lays the tree out — how an application resizes it.
    ///
    /// The new texture must match the format of the one this UI was built with; a different format needs a new [`TextureUi`], because the render pipelines bake it in.
    pub fn resize(&mut self, target: wgpu::Texture, pixel_ratio: f32) {
        self.width = target.width();
        self.height = target.height();
        self.pixel_ratio = pixel_ratio.max(f32::MIN_POSITIVE);
        self.renderer.compose_into(target);
        self.lay_out();
    }

    /// Where the texture is shown, as the rectangle it occupies in the window — the other half of [`resize`](Self::resize), and what makes a pointer land where the user sees it.
    ///
    /// Only the application knows this: it is the one that decided where to draw the texture and how to fit it. Without it the pointer arrives in window coordinates and hit-testing drifts from the picture by exactly the offset and zoom of the placement.
    pub fn place_in(&mut self, dest: Rect) {
        let size = self.logical_size();
        let fit = Transform::scale_around(
            dest.width / size.width.max(f32::MIN_POSITIVE),
            dest.height / size.height.max(f32::MIN_POSITIVE),
            0.0,
            0.0,
        );
        self.canvas
            .set_placement(fit.then(Transform::translate(dest.x, dest.y)));
    }

    /// [`place_in`](Self::place_in) for a placement the application composed itself — a rotation, a flip, a transform it already holds. Maps a point in the UI's logical space to a point in the window.
    pub fn set_placement(&mut self, placement: Transform) {
        self.canvas.set_placement(placement);
    }

    /// Runs `f` with this UI's world — its layout tree, overlay registry, focus and services — active.
    ///
    /// Anything that touches those has to happen inside `f`: they are this UI's, and outside it the ambient ones a window tree uses are what answer. Building a widget to hand to this tree, reading a node's rect, opening one of its overlays.
    pub fn with_entered<R>(&self, f: impl FnOnce() -> R) -> R {
        self.canvas.with_entered(f)
    }

    /// The UI's logical size: the target's pixels divided by its pixel ratio, which is the box the tree lays out against and the space [`on_event`](Self::on_event) delivers pointers in. Reactive.
    pub fn logical_size(&self) -> Size {
        self.canvas.size()
    }

    /// Whether the composition changed since the last [`render`](Self::render) — the gate an application uses to skip re-composing a frame that would come out identical.
    pub fn is_dirty(&self) -> bool {
        self.canvas.is_dirty()
    }

    /// Routes an event into the UI, mapping pointer coordinates back through the placement.
    ///
    /// `true` means the UI consumed it and the application should not act on it as well. Non-pointer events (keys, focus) pass through untransformed; the application decides which of them this UI should see at all, which is the only honest answer when several trees share one window's keyboard.
    ///
    /// The UI holds its keyboard as a window does: a press on nothing focusable lets focus go, and Tab with nothing focused moves to the first focusable, or Shift+Tab to the last.
    pub fn on_event(&mut self, event: &Event) -> bool {
        self.canvas.dispatch(event) == EventResult::Handled
    }

    /// Composes one frame and blends it into the application's texture.
    ///
    /// Blends, rather than replaces: whatever the application drew there survives wherever the UI did not paint. Call it after the application has filled the texture for this frame, and again whenever it refills it — Telar draws when asked and never on its own.
    ///
    /// Animations, timers and background work are not advanced here. The motion engine and the timer and task registries are per-thread, and a windowed application's runner already drives them for every tree on that thread; a windowless one drives them itself, moving the clock with [`advance_clock`](crate::testing::advance_clock) and then calling [`motion::tick`](crate::motion), [`fire_timers`](crate::backend::fire_timers) and [`drain_tasks`](crate::backend::drain_tasks), exactly as it drives this.
    pub fn render(&mut self) -> Result<(), RendererError> {
        self.canvas.with_entered(|| {
            // A reactive change (a list gaining an item, a panel opening) mutates the layout tree without recomputing it; the runner does the same before composing a window frame.
            self.canvas.relayout_if_dirty();
            let generation = self.canvas.generation();
            self.renderer
                .begin_frame(self.width, self.height, self.pixel_ratio, generation)?;
            let commands = self.canvas.frame_commands();
            self.renderer
                .render_frame(&commands, Some(self.clear_color))
        })
    }

    fn lay_out(&self) {
        self.canvas
            .with_entered(|| ui_core::set_surface_scale_factor(self.pixel_ratio));
        self.canvas
            .resize(logical_size(self.width, self.height, self.pixel_ratio));
    }
}

fn logical_size(width: u32, height: u32, pixel_ratio: f32) -> Size {
    Size::new(width as f32 / pixel_ratio, height as f32 / pixel_ratio)
}
