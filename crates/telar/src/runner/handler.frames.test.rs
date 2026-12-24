use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use super::*;
use crate::app::App;
use crate::app_runtime::LocalApp;
use crate::runner::FRAME_BUDGET;
use renderer_core::{BuiltRenderer, Color, DrawCommand, RendererBuild, RendererError};

const PATIENCE: Duration = Duration::from_secs(10);

/// An app of one rectangle, whose red is the last step written.
struct Stepped(reactive_core::RwSignal<f32>);

impl App for Stepped {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let step = self.0;
        Box::new(
            ui_core::Rectangle::new(
                layout_core::LayoutStyle::new().width(10.0).height(10.0),
                move || {
                    renderer_core::RectStyle::filled(Color::rgba(step.get(), 0.0, 0.0, 1.0), 0.0)
                },
            )
            .expect("a rectangle builds"),
        )
    }
}

/// A window on screen whose time is moved by hand.
#[derive(Clone)]
struct OnScreen {
    now: Rc<Cell<web_time::Instant>>,
    size: Rc<Cell<(u32, u32)>>,
    wakes: Arc<AtomicU32>,
}

impl OnScreen {
    fn new() -> Self {
        Self {
            now: Rc::new(Cell::new(web_time::Instant::now())),
            size: Rc::new(Cell::new((120, 80))),
            wakes: Arc::default(),
        }
    }
}

impl platform_core::Window for OnScreen {
    fn width(&self) -> u32 {
        self.size.get().0
    }

    fn height(&self) -> u32 {
        self.size.get().1
    }

    fn request_redraw(&self) {}

    fn now(&self) -> web_time::Instant {
        self.now.get()
    }

    fn wall_now(&self) -> web_time::SystemTime {
        web_time::SystemTime::now()
    }

    fn redraw_waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        let wakes = Arc::clone(&self.wakes);
        Some(Arc::new(move || {
            wakes.fetch_add(1, Ordering::SeqCst);
        }))
    }
}

/// What a renderer was handed for one frame it was let through.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Presented {
    step: f32,
    size: (u32, u32),
}

/// A renderer that holds each frame until it is let through, so how far behind the display it runs is the test's to say.
struct Gated {
    begun: Sender<()>,
    let_through: Receiver<()>,
    presented: Sender<Presented>,
    size: (u32, u32),
}

fn step_of(commands: &[DrawCommand]) -> f32 {
    commands
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { style, .. } => match style.fill {
                Some(renderer_core::Paint::Solid(color)) => Some(color.r),
                _ => None,
            },
            _ => None,
        })
        .expect("the app's rectangle is in the frame")
}

impl RenderBackend for Gated {
    fn begin_frame(&mut self, w: u32, h: u32, _: f32, _: u64) -> Result<(), RendererError> {
        self.size = (w, h);
        Ok(())
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        _clear: Option<Color>,
    ) -> Result<(), RendererError> {
        let _ = self.begun.send(());
        let _ = self.let_through.recv();
        let _ = self.presented.send(Presented {
            step: step_of(commands),
            size: self.size,
        });
        Ok(())
    }
}

type MakeRenderer = Box<dyn FnMut() -> BuiltRenderer>;

struct Installed(RefCell<MakeRenderer>);

impl renderer_core::RendererFactory<OnScreen> for Installed {
    fn build(&self, _: &OnScreen, _: RendererBuild<'_>) -> Result<BuiltRenderer, RendererError> {
        Ok((self.0.borrow_mut())())
    }

    fn text_metrics(&self) -> Arc<dyn renderer_core::TextMetrics> {
        Arc::new(renderer_text::ShaperMetrics)
    }

    fn shapes_text(&self) -> bool {
        false
    }
}

struct Running {
    handler: AppHandler<OnScreen, ()>,
    window: OnScreen,
    step: reactive_core::RwSignal<f32>,
}

impl Running {
    fn on(make: impl FnMut() -> BuiltRenderer + 'static) -> Self {
        let step = reactive_core::signal(0.0f32);
        let mut handler = build_app_handler::<OnScreen, ()>(
            Box::new(LocalApp(Stepped(step))),
            Arc::new(services_core::NoPaths),
            crate::runner::font_config::FontSetup::default(),
            RendererChoice::Software,
            renderer_core::DebugSettings::default(),
            "frames-test".to_string(),
            SurfaceRenderer::installed(Installed(RefCell::new(Box::new(make)))),
        );
        let window = OnScreen::new();
        handler.new_events();
        assert!(handler.on_resume(&window), "the installed renderer starts");
        handler.about_to_wait();
        Self {
            handler,
            window,
            step,
        }
    }

    /// One turn of the loop, a frame's budget after the last. Answers when the loop is to wake next.
    fn turn(&mut self) -> Option<web_time::Instant> {
        self.turn_at(self.window.now.get() + FRAME_BUDGET)
    }

    fn turn_at(&mut self, at: web_time::Instant) -> Option<web_time::Instant> {
        self.window.now.set(at);
        self.handler.new_events();
        self.handler.on_redraw(&self.window);
        self.handler.about_to_wait()
    }

    fn show(&mut self, step: f32) -> Option<web_time::Instant> {
        self.step.set(step);
        self.turn()
    }
}

struct Gate {
    begun: Receiver<()>,
    let_through: Sender<()>,
    presented: Receiver<Presented>,
}

impl Gate {
    fn wait_until_drawing(&self) {
        self.begun.recv_timeout(PATIENCE).expect("a frame is drawn");
    }

    /// Lets every frame through from here on.
    fn open(self) -> Receiver<Presented> {
        for _ in 0..1000 {
            let _ = self.let_through.send(());
        }
        self.presented
    }
}

fn gated() -> (Running, Gate) {
    let (begun, was_begun) = channel();
    let (let_through, lets_through) = channel();
    let (presented, was_presented) = channel();
    let mut only = Some(Gated {
        begun,
        let_through: lets_through,
        presented,
        size: (0, 0),
    });
    let running = Running::on(move || {
        BuiltRenderer::Threaded(Box::new(only.take().expect("one renderer is built")))
    });
    (
        running,
        Gate {
            begun: was_begun,
            let_through,
            presented: was_presented,
        },
    )
}

fn everything(presented: &Receiver<Presented>, last: f32) -> Vec<Presented> {
    let mut seen = Vec::new();
    while seen.last().is_none_or(|p: &Presented| p.step != last) {
        match presented.recv_timeout(PATIENCE) {
            Ok(frame) => seen.push(frame),
            Err(_) => panic!("{last} never reached the screen, which showed {seen:?}"),
        }
    }
    seen
}

#[test]
fn what_was_composed_last_is_presented_by_a_renderer_that_fell_behind() {
    let (mut running, gate) = gated();
    running.show(0.1);
    gate.wait_until_drawing();
    for step in [0.2, 0.3, 0.4] {
        running.show(step);
    }

    let seen = everything(&gate.open(), 0.4);
    assert_eq!(
        seen.iter().map(|p| p.step).collect::<Vec<_>>(),
        [0.1, 0.4],
        "the frames a newer one took the place of are not drawn late"
    );
}

#[test]
fn a_frame_that_waited_long_for_the_renderer_is_presented_when_no_other_follows() {
    let (mut running, gate) = gated();
    running.show(0.1);
    gate.wait_until_drawing();
    running.show(0.2);
    std::thread::sleep(FRAME_BUDGET * 3);

    everything(&gate.open(), 0.2);
}

#[test]
fn a_resize_is_not_lost_behind_a_frame_still_being_drawn() {
    let (mut running, gate) = gated();
    running.show(0.1);
    gate.wait_until_drawing();
    running.window.size.set((640, 480));
    running.show(0.2);
    running.show(0.3);

    let seen = everything(&gate.open(), 0.3);
    assert_eq!(seen.last().map(|p| p.size), Some((640, 480)));
}

/// Draws on the UI thread, but for the attempts its surface is not there for.
struct Inline {
    refused: Rc<Cell<u32>>,
    presented: Rc<RefCell<Vec<f32>>>,
}

impl RenderBackend for Inline {
    fn begin_frame(&mut self, _: u32, _: u32, _: f32, _: u64) -> Result<(), RendererError> {
        Ok(())
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        _clear: Option<Color>,
    ) -> Result<(), RendererError> {
        if self.refused.get() > 0 {
            self.refused.set(self.refused.get() - 1);
            return Err(RendererError::SurfaceUnavailable("not yet".into()));
        }
        self.presented.borrow_mut().push(step_of(commands));
        Ok(())
    }
}

fn inline() -> (Running, Rc<Cell<u32>>, Rc<RefCell<Vec<f32>>>) {
    let refused = Rc::new(Cell::new(0));
    let presented = Rc::new(RefCell::new(Vec::new()));
    let (refuses, presents) = (Rc::clone(&refused), Rc::clone(&presented));
    let running = Running::on(move || {
        BuiltRenderer::Inline(Box::new(Inline {
            refused: Rc::clone(&refuses),
            presented: Rc::clone(&presents),
        }))
    });
    (running, refused, presented)
}

#[test]
fn a_frame_drawn_on_the_ui_thread_that_was_not_shown_is_drawn_again_with_nothing_changed() {
    let (mut running, refused, presented) = inline();
    assert_eq!(running.show(0.1), None, "shown, the loop sleeps");

    refused.set(3);
    let mut next = running.show(0.2);
    let mut turns = 0;
    while let Some(at) = next {
        next = running.turn_at(at);
        turns += 1;
        assert!(turns < 20, "the loop never settles");
    }
    assert_eq!(
        *presented.borrow(),
        [0.1, 0.2],
        "shown once, and the loop sleeps from then on"
    );
}

#[test]
fn a_window_suspended_with_a_frame_not_shown_lets_the_loop_sleep() {
    let (mut running, refused, presented) = inline();
    refused.set(u32::MAX);
    assert!(running.show(0.1).is_some());

    running.handler.new_events();
    running.handler.on_suspend();
    assert_eq!(running.handler.about_to_wait(), None);

    refused.set(0);
    running.handler.new_events();
    assert!(running.handler.on_resume(&running.window));
    running.handler.about_to_wait();
    running.turn();
    assert_eq!(*presented.borrow(), [0.1], "the resume draws it");
}

/// A renderer whose thread dies before it draws anything.
struct DiesAtOnce;

impl RenderBackend for DiesAtOnce {
    fn bind_to_render_thread(&mut self) {
        panic!("the thread dies");
    }

    fn begin_frame(&mut self, _: u32, _: u32, _: f32, _: u64) -> Result<(), RendererError> {
        unreachable!("it never gets to draw")
    }

    fn render_frame(&mut self, _: &[DrawCommand], _: Option<Color>) -> Result<(), RendererError> {
        unreachable!("it never gets to draw")
    }
}

#[test]
fn a_render_thread_that_dies_with_the_last_frame_is_replaced_and_the_frame_presented() {
    let (begun, _was_begun) = channel();
    let (let_through, lets_through) = channel();
    let (presented, was_presented) = channel();
    let mut renderers = [
        BuiltRenderer::Threaded(Box::new(DiesAtOnce)),
        BuiltRenderer::Threaded(Box::new(Gated {
            begun,
            let_through: lets_through,
            presented,
            size: (0, 0),
        })),
    ]
    .into_iter();
    drop(let_through);
    let mut running = Running::on(move || renderers.next().expect("one death, one replacement"));

    let deadline = std::time::Instant::now() + PATIENCE;
    while running.window.wakes.load(Ordering::SeqCst) == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "nobody heard the thread die"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    running.turn();
    everything(&was_presented, 0.0);
}
