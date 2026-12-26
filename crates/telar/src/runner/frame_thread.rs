//! The frame pipeline's render thread: the worker every backend hands its composed commands to.
//!
//! Lives here rather than in `hot_host`, which is compiled only under `dev` and named for hot reload — this is the always-compiled core of the frame loop, and `handler.rs` imports it on every build.

use renderer_core::{RenderBackend, RendererError};

use super::FRAME_BUDGET;

pub(super) struct FrameMsg {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) scale_factor: f32,
    pub(super) generation: u64,
    pub(super) commands: Vec<renderer_core::DrawCommand>,
    pub(super) clear: Option<renderer_core::Color>,
    pub(super) timestamp: web_time::Instant,
    // Must reach the compositor even if it changes nothing, so it is never dropped as stale.
    pub(super) owed: bool,
}

/// What the UI thread hands the render thread, handled in the order it was sent.
pub(super) enum RenderMsg {
    Frame(FrameMsg),
    /// Drop everything kept of the frames drawn so far, then answer: once the answer arrives, nothing on the render thread holds a value any of those frames carried.
    Forget(std::sync::mpsc::Sender<()>),
}

/// Drives `renderer` on a thread of its own, fed one [`RenderMsg`] at a time.
///
/// Generic over the backend so the software rasterizer gets the same pipeline the hardware one has always had — stale-frame dropping, buffer recycling, `catch_unwind`, and an ADPF session keyed to the thread that actually does the work. Staying generic (rather than boxing) is what lets `on_suspend` join and reclaim the *concrete* renderer, which is how the hardware path keeps its device, pipelines and caches warm.
///
/// **Frames here are droppable.** Anything added to this loop has to tolerate a frame never arriving: the stale-frame gate below skips whole frames whenever the UI thread outruns the renderer, so no step may leave a side effect half-applied for the next one to finish.
///
/// Nothing reactive crosses: every runtime handle is `!Send`, so the `Send` bounds on `R` and the channels are the proof that only flat data and `Arc`s arrive.
pub(super) fn spawn_render_thread<R>(
    renderer: R,
) -> (
    std::sync::mpsc::SyncSender<RenderMsg>,
    std::sync::mpsc::Receiver<Vec<renderer_core::DrawCommand>>,
    std::thread::JoinHandle<R>,
)
where
    R: RenderBackend + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::sync_channel::<RenderMsg>(1);
    // Handed back to the UI thread so it refills the same allocation instead of allocating a fresh Vec each frame.
    let (ret_tx, ret_rx) = std::sync::mpsc::channel::<Vec<renderer_core::DrawCommand>>();
    let join = std::thread::Builder::new()
        .name("telar-render".to_string())
        .spawn(move || {
            let mut renderer = renderer;
            // Whatever per-thread state the constructor set up on the UI thread has to exist here too, or the first frame finds it empty and improvises.
            renderer.bind_to_render_thread();
            let mut current_width = 0u32;
            let mut current_height = 0u32;
            // For backends that do not fold it into a shader, kept off the UI thread: on the software path it is the largest per-frame cost that would otherwise sit in front of input.
            let mut scale_scratch = renderer_core::ScaleScratch::new();
            let scales_itself = renderer.applies_scale_factor();
            // The hint session must carry this thread's own TID, so `reportActualWorkDuration` drives the scheduler for the thread that submits the work. It is not `Send`, so it is created, used and dropped here.
            #[cfg(all(feature = "android-bare", target_os = "android"))]
            let hint_session = platform_android::AdpfSession::new(16_666_667, None);
            let idle_steps = idle_steps(&renderer);
            loop {
                let msg = match next_message(&rx, &mut renderer, &idle_steps) {
                    Some(RenderMsg::Frame(msg)) => msg,
                    Some(RenderMsg::Forget(answer)) => {
                        renderer.forget_frames();
                        scale_scratch.forget();
                        let _ = answer.send(());
                        continue;
                    }
                    None => break,
                };
                // Never skip a frame that resizes: the surface is reconfigured inside `begin_frame`, so dropping one leaves it at the old size and the window shows clipped content until the next accepted frame.
                let size_changed = msg.width != current_width || msg.height != current_height;
                if !size_changed && !msg.owed && msg.timestamp.elapsed() > FRAME_BUDGET {
                    let _ = ret_tx.send(msg.commands);
                    continue;
                }
                #[cfg(all(feature = "android-bare", target_os = "android"))]
                let frame_start = web_time::Instant::now();
                // `begin_frame` reconfigures the swapchain, and a wgpu fatal error there is a panic rather than an `Err`, so catch it and drop the frame instead of unwinding into an abort.
                let began = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    renderer.begin_frame(msg.width, msg.height, msg.scale_factor, msg.generation)
                }));
                if !frame_step_succeeded("begin_frame", began) {
                    let _ = ret_tx.send(msg.commands);
                    continue;
                }
                current_width = msg.width;
                current_height = msg.height;
                if msg.owed {
                    renderer.owe_present();
                }
                // A wgpu validation error is fatal by default and would abort the process from this render thread, so the frame is dropped and the app recovers on the next correctly-sized one. Recovery needs `panic=unwind`, which the consuming binary's profile decides.
                let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let commands: &[renderer_core::DrawCommand] =
                        if scales_itself || msg.scale_factor == 1.0 {
                            &msg.commands
                        } else {
                            scale_scratch.scale_into(&msg.commands, msg.scale_factor)
                        };
                    renderer.render_frame(commands, msg.clear)
                }));
                frame_step_succeeded("render_frame", rendered);
                #[cfg(all(feature = "android-bare", target_os = "android"))]
                if let Some(session) = &hint_session {
                    let duration_ns = frame_start.elapsed().as_nanos() as i64;
                    session.report(duration_ns);
                }
                // Recycled for the UI thread to refill; a send failure just drops it.
                let _ = ret_tx.send(msg.commands);
            }
            // Kept warm, it may not draw again for as long as the app is out of sight.
            renderer.release_idle_buffers();
            // `hint_session` drops here, on this thread, before it exits. The renderer is returned so `on_suspend` can reclaim it and keep warm caches across resume.
            renderer
        })
        .expect("failed to spawn render thread");
    (tx, ret_rx, join)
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

/// Logs how one renderer call ended and says whether the frame may go on. Shared by the threaded and inline paths so a failing renderer is never silent on either.
pub(super) fn frame_step_succeeded(
    step: &str,
    outcome: std::thread::Result<Result<(), RendererError>>,
) -> bool {
    match outcome {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            tracing::error!("{step} failed: {e}");
            false
        }
        Err(payload) => {
            let reason = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("non-string panic payload");
            tracing::error!("{step} panicked: {reason}");
            false
        }
    }
}

#[derive(Clone, Copy)]
enum IdleStep {
    ReleaseBuffers,
    SweepCaches,
}

fn idle_steps<R: RenderBackend>(renderer: &R) -> Vec<(std::time::Duration, IdleStep)> {
    [
        (renderer.idle_release_after(), IdleStep::ReleaseBuffers),
        (renderer.idle_sweep_after(), IdleStep::SweepCaches),
    ]
    .into_iter()
    .filter_map(|(after, step)| Some((after?, step)))
    .collect()
}

// Each step runs once per idle stretch, or again when a release asks to be retried, then the thread parks on a plain `recv`: a repeating timer would wake it forever on a screen nobody is looking at.
fn next_message<R: RenderBackend>(
    rx: &std::sync::mpsc::Receiver<RenderMsg>,
    renderer: &mut R,
    steps: &[(std::time::Duration, IdleStep)],
) -> Option<RenderMsg> {
    let idle_since = web_time::Instant::now();
    let mut due: Vec<_> = steps
        .iter()
        .map(|&(after, step)| (idle_since + after, step))
        .collect();
    while let Some(next) = (0..due.len()).min_by_key(|&i| due[i].0) {
        let (at, step) = due.swap_remove(next);
        match rx.recv_timeout(at.saturating_duration_since(web_time::Instant::now())) {
            Ok(msg) => return Some(msg),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => match step {
                IdleStep::ReleaseBuffers => {
                    if let Some(retry) = renderer.release_idle_buffers() {
                        due.push((web_time::Instant::now() + retry, step));
                    }
                }
                IdleStep::SweepCaches => renderer.sweep_idle_caches(),
            },
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None,
        }
    }
    rx.recv().ok()
}

#[cfg(test)]
#[path = "frame_thread.test.rs"]
mod tests;
