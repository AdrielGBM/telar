//! The backend the runtime drives, and the wgpu device it is waiting for.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use renderer_core::{
    BuiltRenderer, Color, DrawCommand, RenderBackend, RendererBuild, RendererError, RendererFactory,
};
use renderer_hardware::{HardwareRenderer, HardwareRendererConfig};

use crate::canvas::CanvasSurface;

type Gpu = HardwareRenderer<CanvasSurface>;

/// What the device build left behind.
enum Device {
    /// The promise is still in flight. There is nothing to draw a frame on yet, and saying so is what keeps the runtime owing one to the device that lands.
    Building,
    Ready {
        gpu: Box<Gpu>,
        /// Set once the browser takes the device back.
        is_lost: Arc<AtomicBool>,
    },
    /// The browser refused, or took back the device it gave. Recorded rather than retried: a machine with no WebGPU adapter will not grow one while the page is open, and a frame loop retrying a failing device every 16ms is a hot loop.
    Failed,
}

/// Draws Telar's frames into a canvas through wgpu.
pub struct WebGpuRenderer {
    device: Rc<RefCell<Device>>,
    canvas: CanvasSurface,
    pictures: crate::pictures::Pictures,
}

impl WebGpuRenderer {
    /// Starts the device coming up and returns a renderer that is usable — and empty — immediately.
    pub fn new(
        canvas: CanvasSurface,
        fonts: renderer_core::FontConfig,
        config: HardwareRendererConfig,
    ) -> Self {
        let device = Rc::new(RefCell::new(Device::Building));
        let build_into = Rc::clone(&device);
        let build_on = canvas.clone();
        let notice_on = canvas.clone();
        wasm_bindgen_futures::spawn_local(async move {
            // Asked before wgpu, so a browser that cannot draw says so in words rather than throwing a `TypeError` out of the generated glue. See `probe`.
            if let Err(reason) = crate::webgpu_available().await {
                tracing::error!("telar cannot draw here: {}", reason.message());
                report_on_page(&build_on, reason.message());
                *build_into.borrow_mut() = Device::Failed;
                return;
            }
            let font_config = renderer_text::TextShaperConfig {
                font: fonts,
                ..Default::default()
            };
            let built = HardwareRenderer::new_async(
                build_on,
                // No shader cache: the browser has no directory to keep one in, and the device reports no `PIPELINE_CACHE` feature to fill it with anyway.
                None,
                false,
                font_config,
                config,
            )
            .await;
            *build_into.borrow_mut() = match built {
                Ok(renderer) => Device::Ready {
                    gpu: Box::new(renderer),
                    is_lost: tell_once_lost(notice_on),
                },
                Err(e) => {
                    tracing::error!("the browser could not open a GPU device: {e}");
                    Device::Failed
                }
            };
            // The loop stopped asking for frames while there was nothing to draw them with.
            if let Some(wake) = platform_core::loop_waker() {
                wake();
            }
        });
        Self {
            device,
            canvas,
            pictures: Default::default(),
        }
    }
}

const DEVICE_LOST: &str = "the browser took the GPU away from this page, which happens when its GPU process or \
     the graphics driver restarts, or when it has no way to put what the GPU draws on the page. \
     Reloading the page asks for it again.";

/// Says on the page that the browser took the GPU device back once it does, and answers with what says so to the renderer drawing with it.
fn tell_once_lost(canvas: CanvasSurface) -> Arc<AtomicBool> {
    let is_lost = Arc::new(AtomicBool::new(false));
    let telling = is_lost.clone();
    if let Some(gpu) = renderer_hardware::gpu::shared() {
        gpu.device.set_device_lost_callback(move |_, message| {
            tracing::error!("the browser took the GPU device away: {message}");
            telling.store(true, Ordering::Relaxed);
            report_on_page(&canvas, DEVICE_LOST);
        });
    }
    is_lost
}

impl RenderBackend for WebGpuRenderer {
    fn begin_frame(
        &mut self,
        width: u32,
        height: u32,
        scale_factor: f32,
        generation: u64,
    ) -> Result<(), RendererError> {
        // The backing store follows the surface even while the device is coming up, so the first frame that lands finds a canvas already the right size rather than one it has to resize mid-frame.
        self.canvas.resize(width, height);
        let device = &mut *self.device.borrow_mut();
        match device {
            // A browser throws when a device it took back is asked for a buffer, which wgpu turns into a panic, and a panic ends the page's module.
            Device::Ready { is_lost, .. } if is_lost.load(Ordering::Relaxed) => {
                *device = Device::Failed;
                Ok(())
            }
            Device::Ready { gpu, .. } => gpu.begin_frame(width, height, scale_factor, generation),
            Device::Building | Device::Failed => Ok(()),
        }
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        clear_color: Option<Color>,
    ) -> Result<(), RendererError> {
        match &mut *self.device.borrow_mut() {
            Device::Ready { gpu, .. } => {
                gpu.render_frame(&self.pictures.resolve(commands), clear_color)?;
                self.canvas.release_served();
                Ok(())
            }
            Device::Building => Err(RendererError::SurfaceUnavailable(
                "the browser is still opening the GPU device".into(),
            )),
            // Nothing drawn again would ever be shown, so no frame is asked for.
            Device::Failed => Ok(()),
        }
    }

    /// True whether or not the device has landed: the answer decides whether the frame pipeline pre-scales every command, and it must not change under it halfway through a run.
    fn applies_scale_factor(&self) -> bool {
        true
    }
}

/// Builds a [`WebGpuRenderer`] on a canvas chosen before the app starts.
///
/// The canvas is held rather than derived from the window the runtime passes, which is what keeps this crate from having to know anything about the browser platform: whoever wires the two together picks the element.
pub struct WebGpuRendererFactory {
    canvas: CanvasSurface,
}

impl WebGpuRendererFactory {
    /// A factory whose renderers draw into `canvas`.
    pub fn new(canvas: CanvasSurface) -> Self {
        Self { canvas }
    }
}

impl<W: 'static> RendererFactory<W> for WebGpuRendererFactory {
    fn build(&self, _window: &W, build: RendererBuild<'_>) -> Result<BuiltRenderer, RendererError> {
        Ok(BuiltRenderer::Inline(Box::new(WebGpuRenderer::new(
            self.canvas.clone(),
            build.fonts.clone(),
            HardwareRendererConfig {
                transparent: build.transparent,
                debug: build.debug,
            },
        ))))
    }

    /// The glyph shaper over the faces this renderer draws in.
    fn text_metrics(&self) -> std::sync::Arc<dyn renderer_core::TextMetrics> {
        std::sync::Arc::new(renderer_text::ShaperMetrics)
    }

    fn label(&self) -> &'static str {
        "canvas (wgpu)"
    }
}

/// Puts the reason a frame will never arrive where somebody looking at the page can read it.
///
/// A console message is not enough on its own: the visible result of a device that will not open is a blank area, and a blank area reads as a bug in the application rather than as a browser that cannot draw.
fn report_on_page(canvas: &CanvasSurface, message: &str) {
    let Some(host) = canvas.canvas().parent_element() else {
        return;
    };
    let Some(notice) = host.owner_document() else {
        return;
    };
    let Ok(element) = notice.create_element("div") else {
        return;
    };
    element.set_text_content(Some(message));
    let _ = element.set_attribute(
        "style",
        "position:absolute;inset:0;display:flex;align-items:center;justify-content:center;\
         padding:2rem;font:14px/1.6 system-ui,sans-serif;text-align:center;color:#c33",
    );
    let _ = host.append_child(&element);
}

#[cfg(test)]
#[path = "renderer.test.rs"]
mod tests;
