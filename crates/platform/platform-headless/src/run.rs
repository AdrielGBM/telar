//! A single-surface run under way: one window, the app driving it, and the turns of the loop between them.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use platform_core::{
    AppAttention, Connection, Event, EventHandler, Location, PlatformError, SurfaceId, Window,
    WindowConfig,
};
use web_time::Instant;

use crate::platform::{FRAME_BUDGET, SEAT_PATIENCE, SEAT_WAIT, seat_stalled};
use crate::{FrameSink, HeadlessPlatform, HeadlessSeat, HeadlessWindow, SeatEvent, SeatStep};

/// A shared slot [`HeadlessPlatform::keep_run_in`] leaves a run in, since [`Platform::run`](platform_core::Platform::run) yields no value.
pub type RunSink = Rc<RefCell<Option<HeadlessRun>>>;

/// An app running with no window, driven turn by turn by whoever holds it. What reaches the app is what its seat's script and [`resize`](Self::resize) say, through the same [`EventHandler`] calls a window system makes. Dropping it ends the run.
pub struct HeadlessRun {
    handler: Box<dyn EventHandler<HeadlessWindow>>,
    window: HeadlessWindow,
    seat: HeadlessSeat,
    surface: SurfaceId,
    resizes: VecDeque<(u32, u32)>,
    location_changes: VecDeque<Vec<Location>>,
    attention_changes: VecDeque<Vec<AppAttention>>,
    connection_changes: VecDeque<Connection>,
    closed: bool,
}

impl HeadlessRun {
    pub(crate) fn start(
        platform: HeadlessPlatform,
        config: &WindowConfig,
        handler: Box<dyn EventHandler<HeadlessWindow>>,
    ) -> Result<Self, PlatformError> {
        let window = HeadlessWindow::new(platform.width, platform.height);
        if let Some(clock) = platform.clock {
            window.run_on(clock);
        }
        if let Some(sink) = platform.title_sink {
            window.record_titles_into(sink);
        }
        window.set_title(config.shown_title());
        window.attach_to(platform.seat.clone(), platform.surface);
        let mut run = Self {
            handler,
            window,
            seat: platform.seat,
            surface: platform.surface,
            resizes: platform.resizes.into(),
            location_changes: platform.location_changes.into(),
            attention_changes: platform.attention_changes.into(),
            connection_changes: platform.connection_changes.into(),
            closed: false,
        };
        // Mirror the winit loop's iteration shape (new_events → dispatch → about_to_wait) so the handler's reactive batching brackets stay balanced exactly as they do under winit.
        run.handler.new_events();
        run.deliver(Event::SystemPreferencesChanged {
            preferences: platform.system_preferences,
        });
        run.deliver(Event::PointerHoverChanged {
            hover: platform.pointer_hover,
        });
        run.deliver(Event::AppAttentionChanged {
            attention: platform.attention,
        });
        run.deliver(Event::ConnectionChanged {
            connection: platform.connection,
        });
        let resumed = run.handler.on_resume(&run.window);
        run.handler.about_to_wait();
        run.close_if_asked();
        if !resumed {
            return Err(PlatformError(
                "headless on_resume returned false (renderer initialization failed)".to_string(),
            ));
        }
        Ok(run)
    }

    /// The window the app runs on: its size, its title, its clock and what the app asked of it.
    pub fn window(&self) -> &HeadlessWindow {
        &self.window
    }

    /// The seat whose script drives the window.
    pub fn seat(&self) -> &HeadlessSeat {
        &self.seat
    }

    /// The id the window answers to on its seat, which a step of its script names.
    pub fn surface(&self) -> SurfaceId {
        self.surface
    }

    /// The app as its platform drives it, for what it answers about itself: what a reader is told, the last frame's pixels.
    pub fn handler(&self) -> &dyn EventHandler<HeadlessWindow> {
        &*self.handler
    }

    /// Gives the window a new size, which the app hears of in the next turn, as from a person dragging its edge.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.resizes.push_back((width, height));
    }

    /// Says who looks at the app now, which it hears of in the next turn, as from a person who left for another window or came back.
    pub fn set_attention(&mut self, attention: AppAttention) {
        self.attention_changes.push_back(vec![attention]);
    }

    /// Says what becomes of the network, which the app hears of in the next turn.
    pub fn set_connection(&mut self, connection: Connection) {
        self.connection_changes.push_back(connection);
    }

    /// Whether its window closed, by the app or by the person who asked it to, which ended the run: it takes no more turns, and nothing its seat does over the window reaches it.
    pub fn has_closed(&self) -> bool {
        self.closed
    }

    /// One turn of the loop: what happened to the window is delivered, `passing` goes by on its clock, and the app gets its chance to draw, which it takes when a frame is due. Answers when the app next wants a turn, on that clock; `None` while it waits for something to happen, and once its window [closed](Self::has_closed).
    pub fn turn(&mut self, passing: Duration) -> Option<Instant> {
        if self.closed {
            return None;
        }
        self.handler.new_events();
        if let Some((width, height)) = self.resizes.pop_front() {
            self.window.resize(width, height);
            let scale = self.window.scale_factor();
            self.deliver(Event::WindowResized {
                width: platform_core::logical_extent(width, scale),
                height: platform_core::logical_extent(height, scale),
            });
        }
        if let Some(history) = self.location_changes.pop_front() {
            self.deliver(Event::LocationChanged { history });
        }
        for attention in self.attention_changes.pop_front().unwrap_or_default() {
            self.deliver(Event::AppAttentionChanged { attention });
        }
        if let Some(connection) = self.connection_changes.pop_front() {
            self.deliver(Event::ConnectionChanged { connection });
        }
        for event in self.seat.take_events(self.surface) {
            match event {
                SeatEvent::Event(event) => self.deliver(event),
                SeatEvent::CloseRequest => {
                    if self.handler.on_close_requested(&self.window) {
                        self.handler.about_to_wait();
                        self.close();
                        return None;
                    }
                }
            }
        }
        self.window.clock().advance(passing);
        self.handler.on_redraw(&self.window);
        let next = self.handler.about_to_wait();
        self.close_if_asked();
        next.filter(|_| !self.closed)
    }

    /// A [`turn`](Self::turn) in which no time passes and the app draws whatever it has to, however soon after its last frame.
    pub fn draw(&mut self) -> Option<Instant> {
        self.handler.allow_frame();
        self.turn(Duration::ZERO)
    }

    /// Queues `steps` on the seat and takes turns, none of which lets time pass, until the seat has nothing left for anyone. Fails where a step waits on a surface that never takes it: one no run has, or one of another run on this thread, which takes no turns meanwhile.
    pub fn perform<S: Into<SeatStep>>(
        &mut self,
        steps: impl IntoIterator<Item = S>,
    ) -> Result<(), PlatformError> {
        self.seat.script(steps);
        let mut turns = 0;
        while !self.closed && self.seat.is_busy() {
            self.wait_on_seat(turns)?;
            self.turn(Duration::ZERO);
            turns += 1;
        }
        Ok(())
    }

    /// Waits out a step of the seat another thread's run has to take, or fails with the script stuck, `turns` having been taken on it.
    fn wait_on_seat(&self, turns: u32) -> Result<(), PlatformError> {
        match turns < SEAT_PATIENCE && self.seat.wait_on_others(&[self.surface], SEAT_WAIT) {
            true => Ok(()),
            false => Err(seat_stalled()),
        }
    }

    fn close_if_asked(&mut self) {
        if self.handler.take_exit_request() {
            self.close();
        }
    }

    fn close(&mut self) {
        self.closed = true;
        self.handler.on_leaving();
        self.seat.close(self.surface);
    }

    fn deliver(&mut self, event: Event) {
        self.handler
            .on_event(event, self.window.now(), &self.window);
    }

    /// Drives the run a frame at a time to its end: at least `frames` of them, one for each scripted resize, move of the history and change of who looks or of the network, and as many more as the seat still has something to say in, or until the app closes its window.
    pub(crate) fn play_out(
        mut self,
        frames: u32,
        sink: Option<FrameSink>,
    ) -> Result<(), PlatformError> {
        let frames = frames
            .max(self.resizes.len() as u32)
            .max(self.location_changes.len() as u32)
            .max(self.attention_changes.len() as u32)
            .max(self.connection_changes.len() as u32);
        let mut frame = 0;
        while !self.closed && (frame < frames || self.seat.is_busy()) {
            if let Some(turns) = frame.checked_sub(frames) {
                self.wait_on_seat(turns)?;
            }
            if self.turn(FRAME_BUDGET).is_none() {
                self.window.wake().sleep(FRAME_BUDGET);
            }
            frame += 1;
        }
        if let Some(sink) = sink
            && let Some(pixels) = self.handler.last_frame_rgba()
        {
            *sink.lock().unwrap() = Some(pixels);
        }
        Ok(())
    }
}

impl Drop for HeadlessRun {
    fn drop(&mut self) {
        if !self.closed {
            self.handler.on_leaving();
        }
        self.handler.on_suspend();
        self.seat.close(self.surface);
    }
}

#[cfg(test)]
#[path = "run.test.rs"]
mod tests;
