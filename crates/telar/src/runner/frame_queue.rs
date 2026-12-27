//! Where the UI thread leaves its frames for the render thread: room for one, the newest.
//!
//! A frame is skipped only by the one that takes its place, so what was composed last is always there to be drawn, the UI thread never waits for the renderer, and a renderer slower than the display never works through frames nobody needs any more.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use renderer_core::DrawCommand;

pub(super) type Waker = Arc<dyn Fn() + Send + Sync>;

pub(super) struct FrameMsg {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) scale_factor: f32,
    pub(super) generation: u64,
    pub(super) commands: Vec<DrawCommand>,
    pub(super) clear: Option<renderer_core::Color>,
    // Must reach the compositor even if it changes nothing.
    pub(super) owed: bool,
}

impl FrameMsg {
    /// Stands in for `older`, which will not be drawn, and owes what that one did.
    pub(super) fn in_place_of(mut self, older: &FrameMsg) -> Self {
        self.owed |= older.owed;
        self
    }
}

/// What the render thread finds when it looks for work.
pub(super) enum Work {
    Frame(FrameMsg),
    /// Drop everything kept of the frames drawn so far, then answer: once the answer arrives, nothing on the render thread holds a value any of those frames carried.
    Forget(Sender<()>),
    /// The moment it was to wait for came first.
    TimeUp,
    /// The UI thread let go of the renderer.
    Closed,
}

#[derive(Default)]
struct State {
    frame: Option<FrameMsg>,
    forget: Option<Sender<()>>,
    // Buffers of frames drawn or replaced, for the UI thread to refill instead of allocating one a frame.
    spent: Vec<Vec<DrawCommand>>,
    closed: bool,
    lost: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The UI thread's end. Dropping it ends the render thread, once it has drawn the frame left for it.
pub(super) struct RenderThread(Arc<Shared>);

/// The render thread's end. Dropping it tells the other that nobody draws any more, and wakes the UI loop when that is because of a panic.
pub(super) struct RenderEnd {
    shared: Arc<Shared>,
    wake: Option<Waker>,
}

pub(super) fn frame_queue(wake: Option<Waker>) -> (RenderThread, RenderEnd) {
    let shared = Arc::new(Shared::default());
    (
        RenderThread(Arc::clone(&shared)),
        RenderEnd { shared, wake },
    )
}

impl RenderThread {
    /// Leaves `frame` to be drawn next, in place of one still waiting. `false` when nobody is left to draw it.
    pub(super) fn submit(&self, frame: FrameMsg) -> bool {
        let mut state = self.0.state();
        if state.lost {
            return false;
        }
        state.frame = Some(match state.frame.take() {
            Some(waiting) => {
                let frame = frame.in_place_of(&waiting);
                state.spent.push(waiting.commands);
                frame
            }
            None => frame,
        });
        drop(state);
        self.0.changed.notify_one();
        true
    }

    pub(super) fn take_spent(&self) -> Option<Vec<DrawCommand>> {
        self.0.state().spent.pop()
    }

    /// Whether the thread is gone without having been let go, with whatever frame it held.
    pub(super) fn is_lost(&self) -> bool {
        self.0.state().lost
    }

    /// Returns once nothing of any frame submitted is held here or on the render thread. A thread that is gone holds nothing to wait for.
    pub(super) fn forget_frames(&self) {
        let (answer, answered) = channel();
        {
            let mut state = self.0.state();
            if state.lost {
                drop(answer);
            } else {
                state.forget = Some(answer);
            }
        }
        self.0.changed.notify_one();
        // Fails at once where nobody took the question, and as the thread dies where it was asked.
        let _ = answered.recv();
        while self.take_spent().is_some() {}
    }
}

impl Drop for RenderThread {
    fn drop(&mut self) {
        self.0.state().closed = true;
        self.0.changed.notify_one();
    }
}

impl RenderEnd {
    /// Waits for work until `until`, or for as long as it takes. A frame goes before a forget, since the UI thread submits none while it waits for the answer.
    pub(super) fn next(&self, until: Option<web_time::Instant>) -> Work {
        let mut state = self.shared.state();
        loop {
            if let Some(frame) = state.frame.take() {
                return Work::Frame(frame);
            }
            if let Some(answer) = state.forget.take() {
                return Work::Forget(answer);
            }
            if state.closed {
                return Work::Closed;
            }
            state = match until {
                None => self
                    .shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(until) => {
                    let left = until.saturating_duration_since(web_time::Instant::now());
                    if left.is_zero() {
                        return Work::TimeUp;
                    }
                    self.shared
                        .changed
                        .wait_timeout(state, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
            };
        }
    }

    pub(super) fn give_back(&self, commands: Vec<DrawCommand>) {
        self.shared.state().spent.push(commands);
    }
}

impl Drop for RenderEnd {
    fn drop(&mut self) {
        let left = {
            let mut state = self.shared.state();
            state.lost = true;
            (state.frame.take(), state.forget.take())
        };
        drop(left);
        if std::thread::panicking()
            && let Some(wake) = &self.wake
        {
            wake();
        }
    }
}

#[cfg(test)]
#[path = "frame_queue.test.rs"]
mod tests;
