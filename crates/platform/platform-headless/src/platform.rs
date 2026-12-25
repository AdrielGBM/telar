//! The headless runner: no compositor, a frame's time passing on the run's own clock before each frame, and a loop with nothing due sleeping until woken, for tests and offscreen rendering.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use platform_core::{
    Event, EventHandler, FixedLocation, HistorySink, KeyboardConvention, Location, LocationSource,
    MultiSurfacePlatform, Platform, PlatformError, PointerHover, SurfaceConventions, SurfaceId,
    SystemPreferences, Window, WindowConfig,
};

use crate::HeadlessClock;
use crate::seat::HeadlessSeat;
use crate::window::{HeadlessWindow, TitleSink, Wake};

// How much time a run lets pass on its clock before each frame, the 60fps budget a handler paces its frames by, so every redraw of a run rasterizes; and how long of real time a frame with nothing due sleeps for work on another thread to wake it, as long as the frame would last on a screen.
const FRAME_BUDGET: Duration = Duration::from_nanos(1_000_000_000 / 60);

// How many frames past its own count a run plays on a seat that still has something for one of its surfaces, before calling the script stuck.
const SEAT_PATIENCE: u32 = 600;

// How long a run waits on a seat whose next step is for a surface of a run on another thread, before calling the script stuck: a surface it names that never attaches. Real time, because what it waits on is another thread.
const SEAT_WAIT: Duration = Duration::from_secs(10);

/// A shared slot the platform writes the final frame's pixels into. `Platform::run` yields no value, so a caller that wants the rendered pixels passes one of these via [`HeadlessPlatform::capture_into`] and reads it after `run` returns.
pub type FrameSink = Arc<Mutex<Option<Vec<u8>>>>;

/// The multi-surface analog of [`FrameSink`]: each surface's final frame keyed by its [`SurfaceId`]. Passed via [`HeadlessPlatform::capture_surfaces_into`] and read after [`MultiSurfacePlatform::run_surfaces`] returns.
pub type SurfaceFrameSink = Arc<Mutex<HashMap<SurfaceId, Vec<u8>>>>;

/// A first-class, windowless [`Platform`] backend: it drives the exact same [`EventHandler`] seam as the winit backend (`on_resume` → `on_redraw`s → `on_suspend`) against a [`HeadlessWindow`], with no event loop, GPU swapchain, or display server. Because the handler builds an offscreen renderer for a headless window, this routes a *real* app end-to-end (reactive → layout → render → pixels) and is both the reference `Platform` impl and a deterministic integration-test harness.
///
/// Construct it with the surface size and optionally a frame count and a sink to capture the final frame's pixels; then drive it via [`crate::run`-style entry points] — e.g. `telar::backend::run_with_platform(HeadlessPlatform::new(w, h).capture_into(sink), …)`.
pub struct HeadlessPlatform {
    width: u32,
    height: u32,
    frames: u32,
    sink: Option<FrameSink>,
    surface_sink: Option<SurfaceFrameSink>,
    system_preferences: SystemPreferences,
    pointer_hover: PointerHover,
    resizes: Vec<(u32, u32)>,
    location: Vec<Location>,
    location_sink: Option<HistorySink>,
    location_changes: Vec<Vec<Location>>,
    title_sink: Option<TitleSink>,
    seat: Option<HeadlessSeat>,
    surface: SurfaceId,
}

impl HeadlessPlatform {
    /// A `width`×`height` offscreen surface at scale 1.0, one render frame, the system preferences of [`SystemPreferences::headless`] and a pointer that hovers.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            frames: 1,
            sink: None,
            surface_sink: None,
            system_preferences: SystemPreferences::headless(),
            pointer_hover: PointerHover::Available,
            resizes: Vec::new(),
            location: Vec::new(),
            location_sink: None,
            location_changes: Vec::new(),
            title_sink: None,
            seat: None,
            surface: SurfaceId(0),
        }
    }

    /// Attaches every window of the run to `seat`, so its script drives their pointer and drags. Each window answers to its surface id: the one [`with_surface_id`](Self::with_surface_id) names for a single-surface run, its own in a multi-surface one. The run lasts until the seat has nothing left for anyone, past its frame count if need be.
    pub fn with_seat(mut self, seat: HeadlessSeat) -> Self {
        self.seat = Some(seat);
        self
    }

    /// The id a single-surface run's window answers to on its seat; `SurfaceId(0)` unless named.
    pub fn with_surface_id(mut self, surface: SurfaceId) -> Self {
        self.surface = surface;
        self
    }

    /// The preferences every surface is told the user has, delivered before it first resumes. There is no user here to ask, so a test or a prerender declares them; left alone, they are [`SystemPreferences::headless`]: every field unknown but the date, fixed so a run draws the same whatever day it runs on.
    pub fn with_system_preferences(mut self, preferences: SystemPreferences) -> Self {
        self.system_preferences = preferences;
        self
    }

    /// Whether every surface is told its pointer can hover, delivered before it first resumes; [`PointerHover::Available`] unless declared, as a seat's mouse does.
    pub fn with_pointer_hover(mut self, hover: PointerHover) -> Self {
        self.pointer_hover = hover;
        self
    }

    /// Sizes the window is dragged to, one before each frame in order, delivered as the resize a windowing system would send. The run drives at least one frame per resize. Only the single-surface run follows them.
    pub fn with_resizes(mut self, sizes: impl IntoIterator<Item = (u32, u32)>) -> Self {
        self.resizes = sizes.into_iter().collect();
        self
    }

    /// The history the app opens on, root-first — the fixed location a test or a prerender of one page declares. Left alone, the platform names none and the app opens at its own root.
    pub fn with_location(mut self, history: impl IntoIterator<Item = Location>) -> Self {
        self.location = history.into_iter().collect();
        self
    }

    /// Writes the app's history into `sink` as it opens and after every move it makes, for a caller that asserts on where the app went.
    pub fn record_location_into(mut self, sink: HistorySink) -> Self {
        self.location_sink = Some(sink);
        self
    }

    /// Histories the platform moves to by itself, one before each frame in order — what a browser's back and forward look like to the app. The run drives at least one frame per change. Only the single-surface run follows them.
    pub fn with_location_changes(
        mut self,
        changes: impl IntoIterator<Item = Vec<Location>>,
    ) -> Self {
        self.location_changes = changes.into_iter().collect();
        self
    }

    /// Writes every title the window is given into `sink`, oldest first: the one it opens with, then each the app derives as it moves — what a prerender reads a page's title from. Only the single-surface run records them.
    pub fn record_titles_into(mut self, sink: TitleSink) -> Self {
        self.title_sink = Some(sink);
        self
    }

    /// How many render frames to drive. Defaults to 1. Use more to let animations or multi-pass reactive settling converge before the final pixels are captured.
    pub fn with_frames(mut self, frames: u32) -> Self {
        self.frames = frames;
        self
    }

    /// Capture the final frame's premultiplied RGBA8 pixels into `sink`, readable after `run` returns.
    pub fn capture_into(mut self, sink: FrameSink) -> Self {
        self.sink = Some(sink);
        self
    }

    /// Capture each surface's final frame into `sink`, keyed by [`SurfaceId`], readable after [`MultiSurfacePlatform::run_surfaces`] returns. Only consulted by the multi-surface path.
    pub fn capture_surfaces_into(mut self, sink: SurfaceFrameSink) -> Self {
        self.surface_sink = Some(sink);
        self
    }
}

fn headless_conventions() -> SurfaceConventions {
    SurfaceConventions {
        keyboard: KeyboardConvention::Pc,
        ..SurfaceConventions::default()
    }
}

impl Platform for HeadlessPlatform {
    type Window = HeadlessWindow;

    /// The same on every machine, so a frame rendered headless does not depend on where it was rendered.
    fn surface_conventions(&self) -> SurfaceConventions {
        headless_conventions()
    }

    fn location_source(&mut self) -> Option<Box<dyn LocationSource>> {
        let location = FixedLocation::new(std::mem::take(&mut self.location));
        Some(Box::new(match self.location_sink.take() {
            Some(sink) => location.recording_into(sink),
            None => location,
        }))
    }

    fn run<H: EventHandler<HeadlessWindow>>(
        self,
        config: WindowConfig,
        mut handler: H,
    ) -> Result<(), PlatformError> {
        let window = HeadlessWindow::new(self.width, self.height);
        let clock = window.clock();
        if let Some(sink) = &self.title_sink {
            window.record_titles_into(sink.clone());
        }
        window.set_title(config.shown_title());
        if let Some(seat) = &self.seat {
            window.attach_to(seat.clone(), self.surface);
        }

        // Mirror the winit loop's iteration shape (new_events → dispatch → about_to_wait) so the handler's reactive batching brackets stay balanced exactly as they do under winit.
        handler.new_events();
        handler.on_event(
            Event::SystemPreferencesChanged {
                preferences: self.system_preferences.clone(),
            },
            window.now(),
            &window,
        );
        handler.on_event(
            Event::PointerHoverChanged {
                hover: self.pointer_hover,
            },
            window.now(),
            &window,
        );
        let resumed = handler.on_resume(&window);
        handler.about_to_wait();
        if !resumed {
            return Err(PlatformError(
                "headless on_resume returned false (renderer initialization failed)".to_string(),
            ));
        }

        let frames = self
            .frames
            .max(1)
            .max(self.resizes.len() as u32)
            .max(self.location_changes.len() as u32);
        let mut frame = 0;
        while frame < frames || self.seat.as_ref().is_some_and(HeadlessSeat::is_busy) {
            let others_stalled = frame >= frames
                && self
                    .seat
                    .as_ref()
                    .is_some_and(|seat| !seat.wait_on_others(&[self.surface], SEAT_WAIT));
            if frame >= frames + SEAT_PATIENCE || others_stalled {
                handler.on_suspend();
                return Err(PlatformError(
                    "the seat still has steps for a surface that never took them".to_string(),
                ));
            }
            handler.new_events();
            if let Some(&(width, height)) = self.resizes.get(frame as usize) {
                window.resize(width, height);
                let scale = window.scale_factor();
                handler.on_event(
                    Event::WindowResized {
                        width: platform_core::logical_extent(width, scale),
                        height: platform_core::logical_extent(height, scale),
                    },
                    window.now(),
                    &window,
                );
            }
            if let Some(history) = self.location_changes.get(frame as usize) {
                handler.on_event(
                    Event::LocationChanged {
                        history: history.clone(),
                    },
                    window.now(),
                    &window,
                );
            }
            if let Some(seat) = &self.seat {
                for event in seat.take_events(self.surface) {
                    handler.on_event(event, window.now(), &window);
                }
            }
            clock.advance(FRAME_BUDGET);
            handler.on_redraw(&window);
            if handler.about_to_wait().is_none() {
                window.wake().sleep(FRAME_BUDGET);
            }
            frame += 1;
        }

        if let Some(sink) = &self.sink
            && let Some(pixels) = handler.last_frame_rgba()
        {
            *sink.lock().unwrap() = Some(pixels);
        }

        handler.on_suspend();
        Ok(())
    }
}

impl MultiSurfacePlatform for HeadlessPlatform {
    type Window = HeadlessWindow;

    fn surface_conventions(&self) -> SurfaceConventions {
        headless_conventions()
    }

    fn run_surfaces<H, F>(
        self,
        surfaces: Vec<(SurfaceId, WindowConfig)>,
        factory: F,
    ) -> Result<(), PlatformError>
    where
        H: EventHandler<HeadlessWindow> + 'static,
        F: Fn(SurfaceId) -> H + 'static,
    {
        // Every surface shares this thread and one reactive runtime. The handler factory gives each its own `Surface` world, activated around every lifecycle call, so they stay isolated without a thread apiece.
        let frames = self.frames.max(1);
        let sink = self.surface_sink.clone();
        let preferences = self.system_preferences;
        let hover = self.pointer_hover;
        let clock = HeadlessClock::new();
        let wake = Arc::new(Wake::default());

        // Build every handler and window up front, on this thread.
        let mut states: Vec<(SurfaceId, HeadlessWindow, H)> = Vec::with_capacity(surfaces.len());
        for (id, config) in surfaces {
            let window = HeadlessWindow::new(config.width, config.height);
            window.run_on(clock.clone());
            window.wake_through(Arc::clone(&wake));
            window.set_title(config.shown_title());
            if let Some(seat) = &self.seat {
                window.attach_to(seat.clone(), id);
            }
            states.push((id, window, factory(id)));
        }

        // A surface whose renderer fails or whose build panics is dropped rather than being fatal to the run. The `new_events`/`about_to_wait` bracket keeps the reactive batch balanced even then, since `about_to_wait` runs regardless and a handler that is dropped ends the batch it holds. Effective only under `panic=unwind`.
        states.retain_mut(|(id, window, handler)| {
            handler.new_events();
            let resumed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                handler.on_event(
                    Event::SystemPreferencesChanged {
                        preferences: preferences.clone(),
                    },
                    window.now(),
                    window,
                );
                handler.on_event(Event::PointerHoverChanged { hover }, window.now(), window);
                handler.on_resume(window)
            }));
            let _ =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler.about_to_wait()));
            if resumed.is_err() {
                tracing::error!(?id, "the surface panicked during build; unmounting it");
            }
            matches!(resumed, Ok(true))
        });

        // Drive the scripted frame count: let a frame's time pass once per round, for every surface at once, then redraw every surface. A surface that panics mid-frame is unmounted so the rest keep rendering.
        let seat = self.seat;
        let mut frame = 0;
        while frame < frames || seat.as_ref().is_some_and(HeadlessSeat::is_busy) {
            let ids: Vec<SurfaceId> = states.iter().map(|(id, ..)| *id).collect();
            let others_stalled = frame >= frames
                && seat
                    .as_ref()
                    .is_some_and(|seat| !seat.wait_on_others(&ids, SEAT_WAIT));
            if frame >= frames + SEAT_PATIENCE || others_stalled {
                for (_, _, handler) in &mut states {
                    handler.on_suspend();
                }
                return Err(PlatformError(
                    "the seat still has steps for a surface that never took them".to_string(),
                ));
            }
            frame += 1;
            clock.advance(FRAME_BUDGET);
            let mut idle = true;
            states.retain_mut(|(id, window, handler)| {
                handler.new_events();
                let events = seat
                    .as_ref()
                    .map(|seat| seat.take_events(*id))
                    .unwrap_or_default();
                let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    for event in events {
                        handler.on_event(event, window.now(), window);
                    }
                    handler.on_redraw(window)
                }));
                let waits = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    handler.about_to_wait()
                }));
                idle &= matches!(waits, Ok(None));
                if drawn.is_err() {
                    tracing::error!(?id, "the surface panicked during redraw; unmounting it");
                }
                drawn.is_ok()
            });
            if idle {
                wake.sleep(FRAME_BUDGET);
            }
        }

        if let Some(sink) = &sink {
            for (id, _, handler) in &mut states {
                if let Some(pixels) = handler.last_frame_rgba() {
                    sink.lock().unwrap().insert(*id, pixels);
                }
            }
        }

        for (_, _, handler) in &mut states {
            handler.on_suspend();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "platform.test.rs"]
mod tests;
