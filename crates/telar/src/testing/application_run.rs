//! A whole application under a [`Visitor`]: started by the entry point a window starts it by, on a platform with no window, and driven a frame at a time.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use platform_core::{AppAttention, Connection, PlatformError, SurfaceId, Window};
use platform_headless::{HeadlessClock, HeadlessPlatform, HeadlessRun, KeyStep, RunSink, SeatStep};
use renderer_core::{
    BuiltRenderer, RenderBackend, RendererBuild, RendererError, RendererFactory, TextMetrics,
};
use ui_core::Surface;
use ui_core::accessibility::{Located, located};

use crate::runner::{install_application, resolved_window, run_with_platform_and_renderer};
use crate::{AccessNode, App, Application, Color, DrawCommand, NoPaths, Size, focus, motion};

use super::stage::{Stage, without_motion};
use super::visitor::SETTLE_ROUNDS;
use super::{CaughtFailures, Frame, FrameAccess, Picture, PlayError, PlayResult, Visitor};

impl Visitor {
    /// Starts `application` in a window of the size it asks for, on a platform that shows it to no one, and waits for its first frame.
    ///
    /// An application whose crate calls [`telar::app!`](macro@crate::app) is handed as `crate::application()`, with everything its `run()` sets up; an [`App`] on its own starts with nothing set up around it, which leaves a test to install the theme it draws with. It is the application the runner of a window would drive: what the visitor does reaches it as a window system's events do, and time passes in its window as the visitor says. It keeps no file: no directory is its own, so what it stores lasts as long as the process, and is shared by every application the process starts. Its remote data is its own.
    pub fn of<A: App>(application: impl Into<Application<A>>) -> Result<Self, PlayError> {
        ApplicationRun::start(None, application.into())
    }

    /// [`of`](Self::of) on `platform`, for a window of another size, a page opened at an address, or the preferences of another system.
    pub fn on<A: App>(
        platform: HeadlessPlatform,
        application: impl Into<Application<A>>,
    ) -> Result<Self, PlayError> {
        ApplicationRun::start(Some(platform), application.into())
    }
}

impl<V> Visitor<V> {
    /// What is on screen now, as a picture: see [`Picture::save`].
    pub fn picture(&self) -> Result<Picture, PlayError> {
        Picture::of(&self.frame())
    }
}

/// The last frame the application drew.
#[derive(Clone, Default)]
struct Shown {
    /// How many it drew before.
    frame: usize,
    commands: Arc<[DrawCommand]>,
    background: Option<Color>,
}

/// The renderer of a window no one looks at: it keeps the frame it was handed.
#[derive(Clone, Default)]
struct Screen(Rc<RefCell<Shown>>);

impl RenderBackend for Screen {
    fn begin_frame(&mut self, _: u32, _: u32, _: f32, _: u64) -> Result<(), RendererError> {
        Ok(())
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        clear_color: Option<Color>,
    ) -> Result<(), RendererError> {
        let mut shown = self.0.borrow_mut();
        *shown = Shown {
            frame: shown.frame + 1,
            commands: commands.into(),
            background: clear_color,
        };
        Ok(())
    }

    /// Kept in logical pixels, as the tree composed it and the visitor points at it.
    fn applies_scale_factor(&self) -> bool {
        true
    }
}

impl<W> RendererFactory<W> for Screen {
    fn build(&self, _: &W, _: RendererBuild<'_>) -> Result<BuiltRenderer, RendererError> {
        Ok(BuiltRenderer::Inline(Box::new(self.clone())))
    }

    fn text_metrics(&self) -> Arc<dyn TextMetrics> {
        Arc::new(renderer_text::ShaperMetrics)
    }
}

/// A run of an application, on a surface of its own so that nothing of another one on the thread reaches it.
struct ApplicationRun {
    run: RefCell<Option<HeadlessRun>>,
    screen: Screen,
    surface: Rc<Surface>,
}

impl ApplicationRun {
    fn start<A: App>(
        platform: Option<HeadlessPlatform>,
        application: Application<A>,
    ) -> Result<Visitor, PlayError> {
        let surface = Surface::new();
        let screen = Screen::default();
        let kept = RunSink::default();
        surface
            .with_entered(|| {
                reactive_core::hold_tasks(surface.handle());
                remote_core::open_surface_cache(remote_core::engine::Leaves::InMemory);
                crate::stored::start_run();
                let identity = application.identity().clone();
                // Another run on the thread may have left the date somewhere else, and the setup may ask what day it is.
                reactive_core::advance_clock_to(
                    reactive_core::thread_clock_now(),
                    reactive_core::scripted_date(),
                );
                install_application(&identity, Arc::new(NoPaths));
                let (config, app) = application.start();
                let clock = HeadlessClock::starting_at(reactive_core::thread_clock_now());
                let platform = platform.unwrap_or_else(|| {
                    let window =
                        resolved_window(config.window.clone(), app.window_config(), &identity);
                    HeadlessPlatform::new(window.width, window.height)
                });
                run_with_platform_and_renderer::<_, _, _, ()>(
                    platform.with_clock(clock).keep_run_in(Rc::clone(&kept)),
                    screen.clone(),
                    config,
                    Arc::new(NoPaths),
                    app,
                    identity,
                )
            })
            .map_err(|PlatformError(error)| {
                PlayError::new(format!("the application did not start: {error}"))
            })?;
        let stage = Self {
            run: RefCell::new(kept.take()),
            screen,
            surface,
        };
        stage.settle();
        Ok(Visitor::on_stage(
            Box::new(stage),
            CaughtFailures::default(),
            (),
        ))
    }

    /// Hands `act` the run, with its world entered and its window's time no earlier than the thread's, which a run on the thread that no visitor drives may have moved.
    fn with_run<R>(&self, act: impl FnOnce(&mut HeadlessRun) -> R) -> R {
        self.surface.with_entered(|| {
            let mut run = self.run.borrow_mut();
            let run = run.as_mut().expect("a run lasts as long as its visitor");
            let window = run.window();
            let behind = reactive_core::thread_clock_now().saturating_duration_since(window.now());
            window.clock().advance(behind);
            act(run)
        })
    }

    fn shown(&self) -> Shown {
        self.screen.0.borrow().clone()
    }
}

impl Stage for ApplicationRun {
    fn name(&self) -> &'static str {
        "window"
    }

    fn id(&self) -> SurfaceId {
        self.with_run(|run| run.surface())
    }

    fn size(&self) -> Size {
        self.with_run(|run| {
            let window = run.window();
            let scale = window.scale_factor();
            Size::new(
                platform_core::logical_extent(window.width(), scale) as f32,
                platform_core::logical_extent(window.height(), scale) as f32,
            )
        })
    }

    fn frame(&self) -> Frame {
        let shown = self.shown();
        let size = self.size();
        self.surface.with_entered(|| {
            let access = FrameAccess::read(&shown.commands);
            Frame::new(shown.commands, size)
                .with_direction(crate::peek_direction())
                .with_lang(i18n_core::peek_locale())
                .with_background(shown.background)
                .with_access(Some(access))
        })
    }

    fn snapshot(&self) -> Vec<AccessNode> {
        self.with_run(|run| run.handler().accessibility())
    }

    fn located(&self) -> Vec<Located> {
        let shown = self.shown();
        self.surface.with_entered(|| located(&shown.commands))
    }

    fn enter(&self, act: &mut dyn FnMut()) {
        self.surface.with_entered(act);
    }

    fn perform(&self, steps: Vec<SeatStep>) -> PlayResult {
        self.with_run(|run| run.perform(steps))
            .map_err(|PlatformError(error)| PlayError::new(error))
    }

    fn tab(&self, steps: Vec<SeatStep>) -> Result<bool, PlayError> {
        let leaves = self.surface.with_entered(focus::tab_leaves);
        let is_back = steps.iter().any(|step| {
            matches!(step, SeatStep::Key(KeyStep::Hold { modifiers, .. }) if modifiers.is_shift)
        });
        self.perform(steps)?;
        Ok(match is_back {
            true => leaves.backward,
            false => leaves.forward,
        })
    }

    fn pass(&self, by: Duration) {
        reactive_core::advance_surface_clock(self.surface.handle(), by);
    }

    fn next_timer(&self) -> Option<Duration> {
        reactive_core::next_timer_in(self.surface.handle())
    }

    fn settle(&self) {
        without_motion(|| {
            for round in 1..=SETTLE_ROUNDS {
                let shown = self.screen.0.borrow().frame;
                self.with_run(|run| run.draw());
                let has_drawn = self.screen.0.borrow().frame != shown;
                let is_moving = motion::has_active() || self.next_timer() == Some(Duration::ZERO);
                // Something that repaints itself every frame, as a video does, always draws another; a second frame still draws what the first one's layout changed.
                let endless = motion::has_continuous() && round > 1;
                if !is_moving && (!has_drawn || endless) {
                    break;
                }
            }
        });
    }

    fn has_closed(&self) -> bool {
        self.with_run(|run| run.has_closed())
    }

    fn run_tasks(&self) -> bool {
        reactive_core::run_held_tasks(self.surface.handle())
    }

    fn set_app_attention(&self, attention: AppAttention) {
        self.with_run(|run| run.set_attention(attention));
    }

    fn set_connection(&self, connection: Connection) {
        self.with_run(|run| run.set_connection(connection));
    }

    fn resize(&self, size: Size) {
        self.with_run(|run| {
            let scale = run.window().scale_factor();
            let physical = |extent: f32| (f64::from(extent) * scale).round() as u32;
            run.resize(physical(size.width), physical(size.height));
        });
    }
}

impl Drop for ApplicationRun {
    fn drop(&mut self) {
        let run = self.run.get_mut().take();
        self.surface.with_entered(|| drop(run));
    }
}
