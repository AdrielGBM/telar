//! The headless runner: no compositor, a frame's time passing on the run's own clock before each frame, and a loop with nothing due sleeping until woken, for tests and offscreen rendering.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use platform_core::{
    AppAttention, Connection, Event, EventHandler, FixedLocation, HistorySink, KeyboardConvention,
    Location, LocationSource, MultiSurfacePlatform, Platform, PlatformError, PointerHover,
    SurfaceConventions, SurfaceId, SystemPreferences, Window, WindowConfig,
};

use crate::HeadlessClock;
use crate::run::{HeadlessRun, RunSink};
use crate::seat::{HeadlessSeat, SeatEvent};
use crate::window::{HeadlessWindow, TitleSink, Wake};

// How much time a run lets pass on its clock before each frame, the 60fps budget a handler paces its frames by, so every redraw of a run rasterizes; and how long of real time a frame with nothing due sleeps for work on another thread to wake it, as long as the frame would last on a screen.
pub(crate) const FRAME_BUDGET: Duration = Duration::from_nanos(1_000_000_000 / 60);

// How many frames past its own count a run plays on a seat that still has something for one of its surfaces, before calling the script stuck.
pub(crate) const SEAT_PATIENCE: u32 = 600;

// How long a run waits on a seat whose next step is for a surface of a run on another thread, before calling the script stuck: a surface it names that never attaches. Real time, because what it waits on is another thread.
pub(crate) const SEAT_WAIT: Duration = Duration::from_secs(10);

/// A shared slot the platform writes the final frame's pixels into. `Platform::run` yields no value, so a caller that wants the rendered pixels passes one of these via [`HeadlessPlatform::capture_into`] and reads it after `run` returns.
pub type FrameSink = Arc<Mutex<Option<Vec<u8>>>>;

/// The multi-surface analog of [`FrameSink`]: each surface's final frame keyed by its [`SurfaceId`]. Passed via [`HeadlessPlatform::capture_surfaces_into`] and read after [`MultiSurfacePlatform::run_surfaces`] returns.
pub type SurfaceFrameSink = Arc<Mutex<HashMap<SurfaceId, Vec<u8>>>>;

/// A first-class, windowless [`Platform`] backend: it drives the exact same [`EventHandler`] seam as the winit backend (`on_resume` → `on_redraw`s → `on_suspend`) against a [`HeadlessWindow`], with no event loop, GPU swapchain, or display server. Because the handler builds an offscreen renderer for a headless window, this routes a *real* app end-to-end (reactive → layout → render → pixels) and is both the reference `Platform` impl and a deterministic integration-test harness.
///
/// Construct it with the surface size and optionally a frame count and a sink to capture the final frame's pixels; then drive it via [`crate::run`-style entry points] — e.g. `telar::backend::run_with_platform(HeadlessPlatform::new(w, h).capture_into(sink), …)`.
pub struct HeadlessPlatform {
    pub(crate) width: u32,
    pub(crate) height: u32,
    frames: u32,
    sink: Option<FrameSink>,
    surface_sink: Option<SurfaceFrameSink>,
    run_sink: Option<RunSink>,
    pub(crate) system_preferences: SystemPreferences,
    pub(crate) pointer_hover: PointerHover,
    pub(crate) attention: AppAttention,
    pub(crate) attention_changes: Vec<Vec<AppAttention>>,
    pub(crate) connection: Connection,
    pub(crate) connection_changes: Vec<Connection>,
    pub(crate) resizes: Vec<(u32, u32)>,
    location: Vec<Location>,
    location_sink: Option<HistorySink>,
    pub(crate) location_changes: Vec<Vec<Location>>,
    pub(crate) title_sink: Option<TitleSink>,
    pub(crate) seat: HeadlessSeat,
    pub(crate) surface: SurfaceId,
    pub(crate) clock: Option<HeadlessClock>,
    conventions: SurfaceConventions,
}

impl HeadlessPlatform {
    /// A `width`×`height` offscreen surface at scale 1.0, one render frame, the system preferences of [`SystemPreferences::headless`], a pointer that hovers, somebody using the app and nothing known of a network.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            frames: 1,
            sink: None,
            surface_sink: None,
            run_sink: None,
            system_preferences: SystemPreferences::headless(),
            pointer_hover: PointerHover::Available,
            attention: AppAttention::Focused,
            attention_changes: Vec::new(),
            connection: Connection::Unknown,
            connection_changes: Vec::new(),
            resizes: Vec::new(),
            location: Vec::new(),
            location_sink: None,
            location_changes: Vec::new(),
            title_sink: None,
            seat: HeadlessSeat::new(),
            surface: SurfaceId(0),
            clock: None,
            conventions: SurfaceConventions {
                keyboard: KeyboardConvention::Pc,
                ..SurfaceConventions::default()
            },
        }
    }

    /// Shows every surface as a document, which scrolls and selects by itself and reads the elements of a frame, for a run whose frames are given to a renderer that writes one. See [`SurfaceConventions::as_document`].
    pub fn as_document(mut self) -> Self {
        self.conventions = self.conventions.as_document();
        self
    }

    /// Attaches every window of the run to `seat`, so its script drives their pointer, keyboard and drags. Each window answers to its surface id: the one [`with_surface_id`](Self::with_surface_id) names for a single-surface run, its own in a multi-surface one. The run lasts until the seat has nothing left for anyone, past its frame count if need be.
    pub fn with_seat(mut self, seat: HeadlessSeat) -> Self {
        self.seat = seat;
        self
    }

    /// The id a single-surface run's window answers to on its seat; `SurfaceId(0)` unless named.
    pub fn with_surface_id(mut self, surface: SurfaceId) -> Self {
        self.surface = surface;
        self
    }

    /// Runs on `clock` rather than on time of its own that starts as the run does, for a run that keeps the time of something else on its thread.
    pub fn with_clock(mut self, clock: HeadlessClock) -> Self {
        self.clock = Some(clock);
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

    /// Who every surface is told is looking at the app, delivered before it first resumes; [`AppAttention::Focused`] unless declared.
    pub fn with_attention(mut self, attention: AppAttention) -> Self {
        self.attention = attention;
        self
    }

    /// Who comes to look at the app from then on, one entry before each frame in order. An entry with several is heard within one turn of the loop, as a browser that ran no turn while its page was hidden reports the leaving and the return together. The run drives at least one frame per entry. Only the single-surface run follows them.
    pub fn with_attention_changes(
        mut self,
        changes: impl IntoIterator<Item = Vec<AppAttention>>,
    ) -> Self {
        self.attention_changes = changes.into_iter().collect();
        self
    }

    /// Whether every surface is told there is a network, delivered before it first resumes; [`Connection::Unknown`] unless declared, there being no system here to ask.
    pub fn with_connection(mut self, connection: Connection) -> Self {
        self.connection = connection;
        self
    }

    /// What becomes of the network from then on, one change before each frame in order. The run drives at least one frame per change. Only the single-surface run follows them.
    pub fn with_connection_changes(
        mut self,
        changes: impl IntoIterator<Item = Connection>,
    ) -> Self {
        self.connection_changes = changes.into_iter().collect();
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

    /// Starts the run and leaves it in `sink` once its app has resumed, rather than driving it to its end, for a caller that drives it turn by turn as it reads what the app shows. Only the single-surface run is kept, and neither its frame count nor [`capture_into`](Self::capture_into) says anything of one that is.
    pub fn keep_run_in(mut self, sink: RunSink) -> Self {
        self.run_sink = Some(sink);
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

pub(crate) fn seat_stalled() -> PlatformError {
    PlatformError("the seat still has steps for a surface that never took them".to_string())
}

/// Whether the window of `surface` closes, because the person `was_let_go` or its app asked for it, which the seat is told and the app let go of as a window that closes does, the last of them ending the application.
fn closed<H: EventHandler<HeadlessWindow>>(
    seat: &HeadlessSeat,
    surface: SurfaceId,
    handler: &mut H,
    was_let_go: bool,
    is_last: bool,
) -> bool {
    let closes = handler.take_exit_request() || was_let_go;
    if closes {
        if is_last {
            handler.on_leaving();
        }
        handler.on_suspend();
        seat.close(surface);
    }
    closes
}

/// Ends the application of every window still open, telling it once that it will not run again.
fn end<H: EventHandler<HeadlessWindow>>(states: &mut [(SurfaceId, HeadlessWindow, H)]) {
    if let Some((_, _, handler)) = states.first_mut() {
        handler.on_leaving();
    }
    for (_, _, handler) in states {
        handler.on_suspend();
    }
}

impl Platform for HeadlessPlatform {
    type Window = HeadlessWindow;

    /// The same on every machine, so a frame rendered headless does not depend on where it was rendered.
    fn surface_conventions(&self) -> SurfaceConventions {
        self.conventions
    }

    fn location_source(&mut self) -> Option<Box<dyn LocationSource>> {
        let location = FixedLocation::new(std::mem::take(&mut self.location));
        Some(Box::new(match self.location_sink.take() {
            Some(sink) => location.recording_into(sink),
            None => location,
        }))
    }

    fn run<H: EventHandler<HeadlessWindow> + 'static>(
        mut self,
        config: WindowConfig,
        handler: H,
    ) -> Result<(), PlatformError> {
        let kept = self.run_sink.take();
        let frames = self.frames.max(1);
        let sink = self.sink.take();
        let run = HeadlessRun::start(self, &config, Box::new(handler))?;
        match kept {
            Some(kept) => {
                *kept.borrow_mut() = Some(run);
                Ok(())
            }
            None => run.play_out(frames, sink),
        }
    }
}

impl MultiSurfacePlatform for HeadlessPlatform {
    type Window = HeadlessWindow;

    fn surface_conventions(&self) -> SurfaceConventions {
        self.conventions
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
        let (attention, connection) = (self.attention, self.connection);
        let seat = self.seat;
        let clock = self.clock.unwrap_or_default();
        let wake = Arc::new(Wake::default());

        // Build every handler and window up front, on this thread.
        let mut states: Vec<(SurfaceId, HeadlessWindow, H)> = Vec::with_capacity(surfaces.len());
        for (id, config) in surfaces {
            let window = HeadlessWindow::new(config.width, config.height);
            window.run_on(clock.clone());
            window.wake_through(Arc::clone(&wake));
            window.set_title(config.shown_title());
            window.attach_to(seat.clone(), id);
            states.push((id, window, factory(id)));
        }

        // A surface whose renderer fails or whose build panics is dropped rather than being fatal to the run. The `new_events`/`about_to_wait` bracket keeps the reactive batch balanced even then, since `about_to_wait` runs regardless and a handler that is dropped ends the batch it holds. Effective only under `panic=unwind`.
        let mut open = states.len();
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
                for reported in [
                    Event::PointerHoverChanged { hover },
                    Event::AppAttentionChanged { attention },
                    Event::ConnectionChanged { connection },
                ] {
                    handler.on_event(reported, window.now(), window);
                }
                handler.on_resume(window)
            }));
            let _ =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler.about_to_wait()));
            if resumed.is_err() {
                tracing::error!(?id, "the surface panicked during build; unmounting it");
            }
            let stays =
                matches!(resumed, Ok(true)) && !closed(&seat, *id, handler, false, open == 1);
            open -= usize::from(!stays);
            stays
        });

        // Drive the scripted frame count: let a frame's time pass once per round, for every surface at once, then redraw every surface. A surface that panics mid-frame is unmounted so the rest keep rendering.
        let mut frame = 0;
        while !states.is_empty() && (frame < frames || seat.is_busy()) {
            let ids: Vec<SurfaceId> = states.iter().map(|(id, ..)| *id).collect();
            let others_stalled = frame >= frames && !seat.wait_on_others(&ids, SEAT_WAIT);
            if frame >= frames + SEAT_PATIENCE || others_stalled {
                end(&mut states);
                return Err(seat_stalled());
            }
            frame += 1;
            clock.advance(FRAME_BUDGET);
            let mut idle = true;
            states.retain_mut(|(id, window, handler)| {
                handler.new_events();
                let events = seat.take_events(*id);
                let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    for event in events {
                        match event {
                            SeatEvent::Event(event) => {
                                handler.on_event(event, window.now(), window)
                            }
                            SeatEvent::CloseRequest => {
                                if handler.on_close_requested(window) {
                                    return true;
                                }
                            }
                        }
                    }
                    handler.on_redraw(window);
                    false
                }));
                let waits = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    handler.about_to_wait()
                }));
                idle &= matches!(waits, Ok(None));
                if drawn.is_err() {
                    tracing::error!(?id, "the surface panicked during redraw; unmounting it");
                }
                let stays = drawn
                    .is_ok_and(|was_let_go| !closed(&seat, *id, handler, was_let_go, open == 1));
                open -= usize::from(!stays);
                stays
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

        end(&mut states);
        Ok(())
    }
}

#[cfg(test)]
#[path = "platform.test.rs"]
mod tests;
