//! The handler's own state, in the groups it actually reads.
//!
//! Split out of `AppHandler`, which had thirty-two loose fields. What moved is what is read *together*: the clocks and flags that decide whether a frame is due, and the three values that say which application this is and where it keeps things. What stayed is what is genuinely on its own — a restart flag, an exit flag, a scratch buffer — because bagging those would name a group nothing reads as one.

use std::sync::Arc;

use services_core::AppPathsProvider;

use super::frame_thread::Retry;
use super::{FRAME_BUDGET, HW_KEEPALIVE_INTERVAL, IDLE_GRACE};

/// The clocks and flags that decide whether a frame is due, and whether the GPU should be held awake between them.
///
/// One value because they are read together and only ever mean something together: `keepalive_due` weighs three of them at once, and each was a loose field on a handler that had thirty of them. Every instant is the platform's ([`Window::now`](platform_core::Window::now)), so a run whose time is scripted paces its frames by its script; `None` is a moment that has not happened yet.
pub(super) struct FramePacer {
    /// Whether the renderer asked to be kept warm — a GPU that sleeps costs the next frame its wake-up.
    pub(super) renderer_keepalive: bool,
    /// Whether this window has the keyboard. The keepalive rides on it: somebody who can type is somebody whose next frame should not wait for the GPU to wake up.
    pub(super) focused: bool,
    /// The platform's time at the event or frame the handler last handled, which is what it counts the next wait from.
    pub(super) read_at: Option<web_time::Instant>,
    /// Opening the window counts, so a window nobody has touched yet still gets the grace a touched one does.
    pub(super) last_input: Option<web_time::Instant>,
    /// Advances on every pass, so the pass costs the same however often the platform calls `on_redraw`.
    pub(super) last_tick: Option<web_time::Instant>,
    /// Content or keepalive; paces the keepalive blit.
    pub(super) last_submit: Option<web_time::Instant>,
    pub(super) frame_owed: bool,
    /// A renderer started with nothing of this tree retained, so the next frame goes out whether or not the tree changed. Cleared once a renderer takes one, not when one is composed: frames composed while a renderer is still being built reach nobody.
    pub(super) presentation_owed: bool,
    /// A control of a panel ran, so the overlay showing it is due a frame with the panel read again, though the app may have drawn nothing new.
    pub(super) panels_owed: bool,
    /// When a frame drawn on this thread that did not reach the screen, or not whole, is composed and drawn again. A render thread keeps its own.
    pub(super) retry: Retry,
}

impl FramePacer {
    /// A pacer for a window nothing has happened on yet. A platform that never reports focus is one whose window is the only thing on screen, so being believed focused is both the safe answer and the true one.
    pub(super) fn new() -> Self {
        Self {
            renderer_keepalive: false,
            focused: true,
            read_at: None,
            last_input: None,
            last_tick: None,
            last_submit: None,
            frame_owed: false,
            presentation_owed: false,
            panels_owed: false,
            retry: Retry::default(),
        }
    }

    /// Whether `now` is still inside the frame budget the last pass opened.
    pub(super) fn inside_budget(&self, now: web_time::Instant) -> bool {
        self.last_tick
            .is_some_and(|tick| now.saturating_duration_since(tick) < FRAME_BUDGET)
    }

    /// When the frame budget the last pass opened ends, which is `now` when no pass has run.
    pub(super) fn budget_ends(&self, now: web_time::Instant) -> web_time::Instant {
        self.last_tick.map_or(now, |tick| tick + FRAME_BUDGET)
    }

    /// Whether a keepalive blit went out less than its interval before `now`.
    pub(super) fn kept_alive_recently(&self, now: web_time::Instant) -> bool {
        self.last_submit
            .is_some_and(|submit| now.saturating_duration_since(submit) < HW_KEEPALIVE_INTERVAL)
    }

    /// Whether somebody gave the window input, or opened it, less than [`IDLE_GRACE`] before `now`.
    pub(super) fn touched_recently(&self, now: web_time::Instant) -> bool {
        self.last_input
            .is_some_and(|input| now.saturating_duration_since(input) < IDLE_GRACE)
    }
}

/// Which application this is, where it keeps things and how it was started: the name it is known by, the directories the platform gave it, and the developer switches its run was given.
pub(super) struct AppEnv {
    pub(super) app_name: String,
    pub(super) paths: Arc<dyn AppPathsProvider>,
    pub(super) debug: renderer_core::DebugSettings,
}

/// The window's title as the handler knows it: the one it was configured with, which is the app's part of every title it derives, and the one the platform shows now.
pub(super) struct WindowTitle {
    pub(super) app: String,
    pub(super) showing: String,
}

impl WindowTitle {
    /// A window the platform opened under its configured title.
    pub(super) fn opened_as(title: &str) -> Self {
        Self {
            app: title.to_owned(),
            showing: title.to_owned(),
        }
    }
}

/// The reactive batch a platform holds open across one turn of its loop, from `new_events` to `about_to_wait`, which a phase that must see its writes' effects inside the turn lifts for a moment.
#[derive(Default)]
pub(super) struct LoopBatch(Option<reactive_core::OpenBatch>);

impl LoopBatch {
    /// Opens the turn's batch, keeping the one already open when the platform starts a turn without ending the last.
    pub(super) fn open(&mut self) {
        self.0.get_or_insert_with(reactive_core::OpenBatch::open);
    }

    pub(super) fn close(&mut self) {
        if let Some(batch) = self.0.take() {
            batch.close();
        }
    }

    /// Flushes what the turn has written so far, keeping the batch open for the rest of it.
    pub(super) fn flush(&mut self) {
        self.lift(|| ());
    }

    /// Runs `f` with the turn's batch closed, so what it writes flushes as it writes, and opens it again afterwards if it was open.
    pub(super) fn lift<R>(&mut self, f: impl FnOnce() -> R) -> R {
        let Some(batch) = self.0.take() else {
            return f();
        };
        batch.close();
        let result = f();
        self.0 = Some(reactive_core::OpenBatch::open());
        result
    }
}
