//! The frame pipeline's render thread: the worker every backend hands its composed commands to.
//!
//! Lives here rather than in `hot_host`, which is compiled only under `dev` and named for hot reload — this is the always-compiled core of the frame loop, and `handler.rs` imports it on every build.

use std::time::Duration;

use renderer_core::{RenderBackend, RendererError};
use web_time::Instant;

use super::FRAME_BUDGET;
use super::frame_queue::{FrameMsg, RenderThread, Waker, Work, frame_queue};

/// Drives `renderer` on a thread of its own, one frame at a time, and wakes the UI loop with `wake` should that thread die.
///
/// Generic over the backend so the software rasterizer gets the same pipeline the hardware one has always had — buffer recycling, `catch_unwind`, and an ADPF session keyed to the thread that actually does the work. Staying generic (rather than boxing) is what lets `on_suspend` join and reclaim the *concrete* renderer, which is how the hardware path keeps its device, pipelines and caches warm.
///
/// **What was composed last reaches the screen.** A frame is skipped only for a newer one, and one the renderer could not show, or not whole, is drawn again, as [`Retry`] says, until it is or a newer one comes.
///
/// Nothing reactive crosses: every runtime handle is `!Send`, so the `Send` bound on `R` and what the queue holds are the proof that only flat data and `Arc`s arrive.
pub(super) fn spawn_render_thread<R>(
    renderer: R,
    wake: Option<Waker>,
) -> (RenderThread, std::thread::JoinHandle<R>)
where
    R: RenderBackend + Send + 'static,
{
    let (thread, end) = frame_queue(wake);
    let join = std::thread::Builder::new()
        .name("telar-render".to_string())
        .spawn(move || {
            // Moved in here, so a panic anywhere below drops it and the UI thread hears.
            let end = end;
            let mut renderer = renderer;
            // Whatever per-thread state the constructor set up on the UI thread has to exist here too, or the first frame finds it empty and improvises.
            renderer.bind_to_render_thread();
            // For backends that do not fold it into a shader, kept off the UI thread: on the software path it is the largest per-frame cost that would otherwise sit in front of input.
            let mut scale_scratch = renderer_core::ScaleScratch::new();
            // The hint session must carry this thread's own TID, so `reportActualWorkDuration` drives the scheduler for the thread that submits the work. It is not `Send`, so it is created, used and dropped here.
            #[cfg(all(feature = "android-bare", target_os = "android"))]
            let hint_session = platform_android::AdpfSession::new(16_666_667, None);
            let mut idle = Idle::new(&renderer);
            let mut unsettled: Option<FrameMsg> = None;
            let mut retry = Retry::default();
            loop {
                let (frame, is_new) =
                    match end.next(idle.next_at().into_iter().chain(retry.at()).min()) {
                        Work::Frame(frame) => match unsettled.take() {
                            Some(older) => {
                                let frame = frame.in_place_of(&older);
                                end.give_back(older.commands);
                                (frame, true)
                            }
                            None => (frame, true),
                        },
                        Work::Forget(answer) => {
                            if let Some(frame) = unsettled.take() {
                                end.give_back(frame.commands);
                            }
                            retry = Retry::default();
                            renderer.forget_frames();
                            scale_scratch.forget();
                            let _ = answer.send(());
                            idle.restart();
                            continue;
                        }
                        Work::TimeUp => match unsettled.take_if(|_| retry.is_due(Instant::now())) {
                            Some(frame) => (frame, false),
                            None => {
                                idle.run_due(&mut renderer);
                                continue;
                            }
                        },
                        Work::Closed => break,
                    };
                #[cfg(all(feature = "android-bare", target_os = "android"))]
                let frame_start = Instant::now();
                // A wgpu validation error is fatal by default and would abort the process from this render thread, so the panic it is raised as ends the frame and not the thread. That needs `panic=unwind`, which the consuming binary's profile decides.
                let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    draw(&mut renderer, &frame, &mut scale_scratch)
                }));
                #[cfg(all(feature = "android-bare", target_os = "android"))]
                if let Some(session) = &hint_session {
                    let duration_ns = frame_start.elapsed().as_nanos() as i64;
                    session.report(duration_ns);
                }
                let settled = retry.settle(drawn, Instant::now());
                if settled {
                    end.give_back(frame.commands);
                } else {
                    unsettled = Some(frame);
                }
                // A surface that shows nothing for long is idle, however often its frame is tried again.
                if is_new || settled {
                    idle.restart();
                }
            }
            // Kept warm, it may not draw again for as long as the app is out of sight.
            renderer.release_idle_buffers();
            // `hint_session` drops here, on this thread, before it exits. The renderer is returned so `on_suspend` can reclaim it and keep warm caches across resume.
            renderer
        })
        .expect("failed to spawn render thread");
    (thread, join)
}

/// How a frame on the screen stands.
pub(super) enum Shown {
    Whole,
    /// Short of something still being made: see [`RenderBackend::is_unfinished`].
    Unfinished,
}

/// Draws `frame`, the same on a render thread and inline.
pub(super) fn draw<R: RenderBackend + ?Sized>(
    renderer: &mut R,
    frame: &FrameMsg,
    scale_scratch: &mut renderer_core::ScaleScratch,
) -> Result<Shown, RendererError> {
    renderer.begin_frame(
        frame.width,
        frame.height,
        frame.scale_factor,
        frame.generation,
    )?;
    if frame.owed {
        renderer.owe_present();
    }
    let commands = if renderer.applies_scale_factor() || frame.scale_factor == 1.0 {
        &frame.commands
    } else {
        scale_scratch.scale_into(&frame.commands, frame.scale_factor)
    };
    renderer.render_frame(commands, frame.clear)?;
    Ok(if renderer.is_unfinished() {
        Shown::Unfinished
    } else {
        Shown::Whole
    })
}

const LONGEST_RETRY: Duration = Duration::from_secs(1);

/// When to draw again a frame that did not reach the screen, or not whole: one frame budget later, then twice as long each time up to [`LONGEST_RETRY`], since what keeps it off the screen can be over at once, as a surface being resized, or last, as a window out of sight.
#[derive(Default)]
pub(super) struct Retry {
    failures: u32,
    at: Option<Instant>,
    reported: Option<String>,
}

impl Retry {
    /// Takes in how drawing a frame ended at `now`, and answers whether that is the end of it. What kept it off the screen is logged once, not at every retry.
    pub(super) fn settle(
        &mut self,
        outcome: std::thread::Result<Result<Shown, RendererError>>,
        now: Instant,
    ) -> bool {
        match outcome {
            Ok(Ok(Shown::Whole)) => {
                *self = Self::default();
                return true;
            }
            Ok(Ok(Shown::Unfinished)) => self.reported = None,
            Ok(Err(e)) => self.report(
                e.to_string(),
                matches!(e, RendererError::SurfaceUnavailable(_)),
            ),
            Err(payload) => {
                let reason = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("non-string panic payload");
                self.report(format!("the renderer panicked: {reason}"), false);
            }
        }
        let wait = FRAME_BUDGET
            .saturating_mul(1 << self.failures.min(10))
            .min(LONGEST_RETRY);
        self.failures += 1;
        self.at = Some(now + wait);
        false
    }

    fn report(&mut self, reason: String, is_passing: bool) {
        if self.reported.as_ref() == Some(&reason) {
            return;
        }
        if is_passing {
            tracing::warn!("a frame has to be drawn again: {reason}");
        } else {
            tracing::error!("a frame could not be drawn: {reason}");
        }
        self.reported = Some(reason);
    }

    pub(super) fn at(&self) -> Option<Instant> {
        self.at
    }

    fn is_due(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| at <= now)
    }
}

const MAX_CONSECUTIVE_RESTARTS: u32 = 3;

pub(super) enum Recovery {
    Restart,
    RestartOnSoftware,
    GiveUp,
}

/// Bounds how often a render thread that keeps dying is rebuilt: software takes over after a run of failures, and a run of failures there ends the retries.
#[derive(Default)]
pub(super) struct RenderRecovery {
    restarts: u32,
    frames_since_restart: u32,
    software_forced: bool,
    abandoned: bool,
}

impl RenderRecovery {
    pub(super) fn software_forced(&self) -> bool {
        self.software_forced
    }

    pub(super) fn abandoned(&self) -> bool {
        self.abandoned
    }

    /// The thread accepting a second frame after a restart proves it outlived the first; one accepted frame proves nothing, since a thread can die right after taking it.
    pub(super) fn frame_accepted(&mut self) {
        self.frames_since_restart = self.frames_since_restart.saturating_add(1);
        if self.frames_since_restart >= 2 {
            self.restarts = 0;
        }
    }

    pub(super) fn thread_lost(&mut self, running_software: bool) -> Recovery {
        self.frames_since_restart = 0;
        self.restarts += 1;
        if self.restarts <= MAX_CONSECUTIVE_RESTARTS {
            return Recovery::Restart;
        }
        if running_software || self.software_forced {
            self.abandoned = true;
            return Recovery::GiveUp;
        }
        self.software_forced = true;
        self.restarts = 0;
        Recovery::RestartOnSoftware
    }
}

#[derive(Clone, Copy)]
enum IdleStep {
    ReleaseBuffers,
    SweepCaches,
}

/// What is left to do while no frame comes. Each step runs once per idle stretch, or again when a release asks to be retried, and then the thread waits for as long as it takes: a repeating timer would wake it forever on a screen nobody is looking at.
struct Idle {
    steps: Vec<(Duration, IdleStep)>,
    due: Vec<(Instant, IdleStep)>,
}

impl Idle {
    fn new<R: RenderBackend>(renderer: &R) -> Self {
        let steps = [
            (renderer.idle_release_after(), IdleStep::ReleaseBuffers),
            (renderer.idle_sweep_after(), IdleStep::SweepCaches),
        ];
        let mut idle = Self {
            steps: steps
                .into_iter()
                .filter_map(|(after, step)| Some((after?, step)))
                .collect(),
            due: Vec::new(),
        };
        idle.restart();
        idle
    }

    fn restart(&mut self) {
        let now = Instant::now();
        self.due.clear();
        self.due
            .extend(self.steps.iter().map(|&(after, step)| (now + after, step)));
    }

    fn next_at(&self) -> Option<Instant> {
        self.due.iter().map(|&(at, _)| at).min()
    }

    fn run_due<R: RenderBackend>(&mut self, renderer: &mut R) {
        let now = Instant::now();
        while let Some(next) = (0..self.due.len())
            .filter(|&i| self.due[i].0 <= now)
            .min_by_key(|&i| self.due[i].0)
        {
            let (_, step) = self.due.swap_remove(next);
            match step {
                IdleStep::ReleaseBuffers => {
                    if let Some(retry) = renderer.release_idle_buffers() {
                        self.due.push((Instant::now() + retry, step));
                    }
                }
                IdleStep::SweepCaches => renderer.sweep_idle_caches(),
            }
        }
    }
}

#[cfg(test)]
#[path = "frame_thread.test.rs"]
mod tests;
