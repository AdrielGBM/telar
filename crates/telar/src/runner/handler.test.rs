use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::app::App;
use crate::app_runtime::LocalApp;
use crate::runner::frame_queue::frame_queue;
use crate::runner::{FRAME_BUDGET, IDLE_GRACE};
use platform_core::KeyPress;
use platform_headless::HeadlessWindow;
use test_process::OwnProcess;

/// An app whose content never changes — a shell's frame ring, a wallpaper, a static diagram. Its tree's own generation is fixed for the life of the tree, which is what makes the collision below reachable.
struct Unchanging;

impl App for Unchanging {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        Box::new(
            ui_core::Rectangle::new(
                layout_core::LayoutStyle::new().width(10.0).height(10.0),
                || renderer_core::RectStyle::filled(renderer_core::Color::BLACK, 0.0),
            )
            .expect("a rectangle builds"),
        )
    }
}

/// A layout node for a test component that draws nothing of its own.
fn leaf() -> layout_core::NodeId {
    ui_core::new_leaf(layout_core::LayoutStyle::new())
        .expect("a leaf builds")
        .0
}

/// The number a frame composed now goes out under.
fn next_generation(handler: &mut AppHandler<HeadlessWindow, ()>) -> u64 {
    let pass = FramePass {
        size: (120, 80),
        has_content: true,
    };
    handler.build_frame(&pass).generation
}

fn handler() -> AppHandler<HeadlessWindow, ()> {
    build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Unchanging)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "generation-test".to_string(),
        SurfaceRenderer::builtin(),
    )
}

/// The keepalive exists so the next frame does not wait for the GPU to clock back up, and only somebody who is there can ask for a next frame. What it used to key on was a timer since the last *frame*, which measures the wrong thing: a screen being read produces no frames at all, so it slept three seconds into somebody looking straight at it.
#[test]
fn the_gpu_is_held_awake_for_whoever_is_there_to_notice() {
    let (mut handler, window) = resumed_and_settled();
    handler.pacer.renderer_keepalive = true;

    window.clock().advance(IDLE_GRACE - FRAME_BUDGET * 2);
    assert!(
        handler.keepalive_due(window.now()),
        "a focused window keeps the GPU warm however long it has been still"
    );

    handler.pacer.focused = false;
    assert!(
        !handler.keepalive_due(window.now()),
        "a window nobody is looking at will not be typed into"
    );

    handler.pacer.focused = true;
    window.clock().advance(FRAME_BUDGET);
    assert!(
        !handler.keepalive_due(window.now()),
        "a window left focused and abandoned sleeps on the backstop"
    );
}

/// A software renderer has no GPU to hold awake, so re-rasterizing an unchanged frame buys nothing.
#[test]
fn the_rasterizer_never_asks_for_an_idle_frame() {
    let (mut handler, window) = resumed_and_settled();
    handler.pacer.renderer_keepalive = false;
    assert!(
        !handler.keepalive_due(window.now()),
        "a rasterizing run draws on demand, never on a timer"
    );
}

/// An app whose one rectangle takes its color from a signal: the smallest thing that can change without anything animating, which is the case the generation got wrong.
struct Tinted(reactive_core::RwSignal<f32>);

impl App for Tinted {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let tint = self.0;
        Box::new(
            ui_core::Rectangle::new(
                layout_core::LayoutStyle::new().width(10.0).height(10.0),
                move || {
                    renderer_core::RectStyle::filled(
                        renderer_core::Color::rgba(tint.get(), 0.0, 0.0, 1.0),
                        0.0,
                    )
                },
            )
            .expect("a rectangle builds"),
        )
    }
}

/// A tree that changed must not ship its new commands under the old number.
///
/// The renderer's whole contract is that equal generations mean identical commands, and it acts on it: the hardware backend skips its pipeline and re-presents the frame it retained. Reading the counter before composing broke it in the one case nothing else covers — a still screen, where no animation is moving the number anyway. On screen it looked like a menu answering a key press a second late, because the correct frame was discarded and the next keepalive blit was what finally drew it.
#[test]
fn new_commands_never_go_out_under_the_previous_generation() {
    let tint = reactive_core::signal(0.0f32);
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Tinted(tint))),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "generation-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.tree = Some(handler.app.mount());

    let first = next_generation(&mut handler);
    assert_eq!(
        next_generation(&mut handler),
        first,
        "a frame nothing changed for must keep the number, or the renderer redraws for nothing"
    );

    tint.set(0.5);
    assert_ne!(
        next_generation(&mut handler),
        first,
        "the changed frame reused the previous number, so the renderer re-presents the old one"
    );
}

/// A rebuilt tree must never hand the renderer a generation it has already drawn — see [`FrameGeneration`] for why one otherwise would.
///
/// What it looked like: a shell's config reload moved the space its bars reserved but left the frame ring and the wallpaper exactly as they were, until the process was restarted. The bars followed the edit, because a ticking clock had already carried their counter past the collision.
#[test]
fn a_remounted_tree_never_reuses_a_generation_the_renderer_has_drawn() {
    let mut handler = handler();
    let window = HeadlessWindow::new(120, 80);

    handler.tree = Some(handler.app.mount());
    let first = next_generation(&mut handler);

    handler.remount(&window);
    let composed = handler.tree.as_ref().map(|t| t.generation()).unwrap_or(0);
    let second = next_generation(&mut handler);

    assert!(
        second > first,
        "a rebuilt tree reported generation {second} after {first} was already drawn, so the renderer \
         would blit the frame from before the rebuild"
    );
    assert!(
        composed <= first,
        "this test proves nothing unless the new tree's own counter really is back in drawn territory: \
         it reported {composed} against {first}"
    );

    // A tree that is not rebuilt keeps its generation, which is what lets the renderer skip idle frames.
    assert_eq!(
        next_generation(&mut handler),
        second,
        "an unchanged tree must keep reporting the same generation, or every idle frame re-renders"
    );
}

/// A region filled from outside must not be caught by the idle-frame fast path.
///
/// The trap is that everything looks right: the application renders into its texture at its own pace and Telar schedules frames for it, but the draw commands pointing at that texture are identical every time — the id addresses the view, not its contents, deliberately. Equal generations then tell the renderer it may re-present what it retained, and the window shows one frozen frame while the application keeps repainting behind it at full speed.
#[test]
fn a_continuous_region_moves_the_generation_though_its_commands_never_change() {
    let mut handler = handler();
    let window = HeadlessWindow::new(120, 80);
    handler.tree = Some(handler.app.mount());

    let at_rest = next_generation(&mut handler);
    assert_eq!(
        next_generation(&mut handler),
        at_rest,
        "this app's commands are fixed, so without a region nothing should move"
    );

    let region = motion_core::Continuous::new();
    let first = next_generation(&mut handler);
    let second = next_generation(&mut handler);
    assert!(
        first > at_rest && second > first,
        "the generation stalled at {at_rest}/{first}/{second}, so the renderer would blit a stale frame"
    );

    drop(region);
    let after = next_generation(&mut handler);
    assert_eq!(
        next_generation(&mut handler),
        after,
        "with the region gone the surface must go back to skipping idle frames"
    );
    let _ = window;
}

/// A continuous region has to survive **three** gates, and the third is the one that bites hardest.
///
/// `about_to_wait` must keep scheduling frames, the generation must keep moving so the renderer cannot re-present what it retained — and this one: a frame whose tree is clean falls through to the keepalive branch, which runs at **1 fps**. A region that cleared the first two and not this one is composed once a second while the application refills it at sixty, which reads as a renderer that is merely slow.
#[test]
fn a_clean_tree_with_a_continuous_region_is_still_worth_a_frame() {
    let mut handler = handler();
    let window = HeadlessWindow::new(120, 80);
    assert!(handler.on_resume(&window), "a headless resume builds one");
    handler.new_events();

    // A frame's time passes before each pass: this is about what counts as content, not about the frame clock.
    window.clock().advance(FRAME_BUDGET);
    handler.on_redraw(&window);
    let first = handler.pacer.last_submit;

    window.clock().advance(FRAME_BUDGET);
    handler.on_redraw(&window);
    assert_eq!(
        handler.pacer.last_submit, first,
        "a clean tree with nothing else to say must not submit a frame"
    );

    let _awake = motion_core::Continuous::new();
    window.clock().advance(FRAME_BUDGET);
    handler.on_redraw(&window);
    assert!(
        handler.pacer.last_submit > first,
        "the region says the picture changed even though the tree cannot, so this frame had to go out"
    );
}

fn run_a_pass<D: DevOverlay>(handler: &mut AppHandler<HeadlessWindow, D>, window: &HeadlessWindow) {
    handler.new_events();
    window.clock().advance(FRAME_BUDGET);
    handler.on_redraw(window);
}

fn redraw_inside_the_budget(handler: &mut AppHandler<HeadlessWindow, ()>, window: &HeadlessWindow) {
    handler.new_events();
    let ticked = handler.pacer.last_tick;
    handler.on_redraw(window);
    assert_eq!(
        handler.pacer.last_tick, ticked,
        "precondition: the redraw landed inside the frame budget, so no pass ran"
    );
}

fn resumed_and_settled() -> (AppHandler<HeadlessWindow, ()>, HeadlessWindow) {
    let mut handler = handler();
    let window = HeadlessWindow::new(120, 80);
    handler.new_events();
    assert!(handler.on_resume(&window), "a headless resume builds one");
    handler.about_to_wait();
    run_a_pass(&mut handler, &window);
    assert_eq!(
        handler.about_to_wait(),
        None,
        "precondition: a settled tree with no renderer to keep warm has nothing to wake for"
    );
    (handler, window)
}

#[test]
fn a_redraw_declined_by_the_frame_budget_leaves_a_deadline_at_its_end() {
    let (mut handler, window) = resumed_and_settled();

    redraw_inside_the_budget(&mut handler, &window);
    let budget_ends = handler.pacer.last_tick.expect("a pass ran") + FRAME_BUDGET;

    assert_eq!(
        handler.about_to_wait(),
        Some(budget_ends),
        "a declined redraw is scheduled for the moment the budget allows it"
    );
}

#[test]
fn a_pass_that_runs_with_nothing_due_lets_the_loop_sleep_again() {
    let (mut handler, window) = resumed_and_settled();
    redraw_inside_the_budget(&mut handler, &window);
    assert!(
        handler.about_to_wait().is_some(),
        "precondition: a frame is owed"
    );

    run_a_pass(&mut handler, &window);

    assert_eq!(
        handler.about_to_wait(),
        None,
        "the pass paid off the owed frame, so reporting another deadline would spin the loop"
    );
}

/// The app's clock is the window's time: an event or a frame the runner hands on finds the clock where the platform's own time source reads, and nothing else moves it.
#[test]
fn the_window_s_time_is_the_app_s_clock() {
    let (mut handler, window) = resumed_and_settled();
    assert_eq!(reactive_core::clock_now(), window.now());

    window.clock().advance(std::time::Duration::from_secs(3));
    assert_ne!(
        reactive_core::clock_now(),
        window.now(),
        "the clock waits for the runner"
    );
    handler.new_events();
    handler.on_event(
        platform_core::Event::PointerMoved {
            x: 1.0,
            y: 1.0,
            source: platform_core::PointerSource::Mouse,
        },
        window.now(),
        &window,
    );
    assert_eq!(
        reactive_core::clock_now(),
        window.now(),
        "an event moves it"
    );

    window.clock().advance(FRAME_BUDGET);
    handler.on_redraw(&window);
    assert_eq!(
        reactive_core::clock_now(),
        window.now(),
        "and so does a frame"
    );
}

/// A timer is a deadline, not an animation: the loop sleeps until it comes due rather than drawing frames to find out, and the pass the window's time brings to the deadline runs it.
#[test]
fn a_pending_timer_sleeps_the_loop_until_it_comes_due() {
    let (mut handler, window) = resumed_and_settled();
    let delay = std::time::Duration::from_secs(5);
    let scheduled = window.now();
    let fired = Rc::new(Cell::new(false));
    let _timer = reactive_core::run_after(delay, {
        let fired = Rc::clone(&fired);
        move || fired.set(true)
    });

    run_a_pass(&mut handler, &window);
    assert!(!fired.get());
    assert_eq!(
        handler.about_to_wait(),
        Some(scheduled + delay),
        "the loop sleeps until the timer, no sooner and no later"
    );

    window.clock().advance(delay - FRAME_BUDGET * 3);
    run_a_pass(&mut handler, &window);
    assert!(!fired.get(), "a frame short of the deadline it waits");
    run_a_pass(&mut handler, &window);
    assert!(fired.get(), "the pass at the deadline runs it");
    assert_eq!(
        handler.about_to_wait(),
        None,
        "with the timer gone there is nothing to wake for"
    );
}

struct BackgroundHost {
    landed: Rc<Cell<bool>>,
    collected: Rc<Cell<bool>>,
}

impl RendererHost<HeadlessWindow> for BackgroundHost {
    fn start(&mut self, _window: &HeadlessWindow, _req: &RendererRequest<'_>) -> RendererStart {
        RendererStart::Building
    }

    fn poll(&mut self, _window: &HeadlessWindow) -> Option<RendererStart> {
        if !self.landed.get() || self.collected.get() {
            return None;
        }
        self.collected.set(true);
        Some(RendererStart::Started {
            keepalive: false,
            label: "landed",
        })
    }

    fn text_metrics(&self) -> Option<Arc<dyn renderer_core::TextMetrics>> {
        Some(Arc::new(renderer_text::ShaperMetrics))
    }

    fn render_thread(&self) -> Option<&RenderThread> {
        None
    }

    fn suspend(&mut self) {}

    fn retire(&mut self) {}
}

#[test]
fn a_pending_build_sleeps_until_its_wake_is_owed_and_the_next_pass_collects_it() {
    let landed = Rc::new(Cell::new(false));
    let collected = Rc::new(Cell::new(false));
    let mut handler = handler();
    handler.renderer_host = Box::new(BackgroundHost {
        landed: Rc::clone(&landed),
        collected: Rc::clone(&collected),
    });
    let window = HeadlessWindow::new(120, 80);
    handler.tree = Some(handler.app.mount());

    run_a_pass(&mut handler, &window);
    assert_eq!(
        handler.about_to_wait(),
        None,
        "a pending build with nothing owed must let the loop sleep; its own wake is what ends the wait"
    );

    landed.set(true);
    redraw_inside_the_budget(&mut handler, &window);
    assert!(
        handler.pacer.frame_owed,
        "the builder's wake landed inside the budget, so its frame is owed"
    );
    assert!(
        handler.about_to_wait().is_some(),
        "an owed frame must leave a deadline, or the renderer is never collected"
    );

    run_a_pass(&mut handler, &window);
    assert!(
        collected.get(),
        "the pass after the budget takes the renderer"
    );
    assert_eq!(
        handler.about_to_wait(),
        None,
        "installed, with nothing due, the loop sleeps"
    );
}

/// The keyboard registry is wired into the runner, not just into `ui-core`.
///
/// Its own unit tests drive `observe` directly, so they would pass just as well with the runner never calling it — and a modifier state nobody feeds is worse than none, because it answers confidently with whatever it last saw.
#[test]
fn the_runner_feeds_the_keyboard_registry() {
    ui_core::reset_keyboard();
    let mut handler = handler();
    let window = HeadlessWindow::new(120, 80);

    assert!(
        !ui_core::modifiers().is_shift,
        "shift is not down before the event"
    );
    handler.on_event(
        Event::ModifiersChanged {
            modifiers: platform_core::ModifiersState {
                is_shift: true,
                ..Default::default()
            },
        },
        window.now(),
        &window,
    );
    assert!(
        ui_core::modifiers().is_shift,
        "a bare Shift must reach the registry, since it maps to no Key at all"
    );

    handler.on_event(
        Event::KeyPressed(KeyPress::typed(platform_core::Key::Named(
            platform_core::NamedKey::ArrowUp,
        ))),
        window.now(),
        &window,
    );
    let up = platform_core::Key::Named(platform_core::NamedKey::ArrowUp);
    assert!(
        ui_core::key_held(&up),
        "the runner handed the press to the keyboard registry"
    );
    assert!(
        ui_core::key_pressed(&up),
        "and it reads as pressed this frame"
    );
}

/// The same for the pointer's buttons, and for the same reason: a drag handler asks which button is doing the dragging, and a registry nobody feeds answers confidently with nothing.
#[test]
fn the_runner_feeds_the_pointer_button_registry() {
    ui_core::reset_pointer();
    let mut handler = handler();
    let window = HeadlessWindow::new(120, 80);

    assert!(
        !ui_core::pointer_buttons().any(),
        "no button is down before the event"
    );
    handler.on_event(
        Event::PointerPressed {
            x: 10.0,
            y: 10.0,
            button: platform_core::PointerButton::Secondary,
            source: platform_core::PointerSource::Mouse,
            count: None,
        },
        window.now(),
        &window,
    );
    assert!(
        ui_core::pointer_buttons().secondary,
        "the runner recorded which button went down"
    );
    handler.on_event(
        Event::PointerReleased {
            x: 10.0,
            y: 10.0,
            button: platform_core::PointerButton::Secondary,
            source: platform_core::PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
        window.now(),
        &window,
    );
    assert!(
        !ui_core::pointer_buttons().any(),
        "and the release cleared it"
    );
}

/// An app whose tree owns state the app never sees — a tint created inside `root` and a text field — beside a tint the app holds. A rebuilt tree is told apart from a kept one by what it forgot.
struct Stateful {
    held: reactive_core::RwSignal<f32>,
    local_start: f32,
    roots: Rc<Cell<u32>>,
    local: Rc<Cell<Option<reactive_core::RwSignal<f32>>>>,
    field: Rc<Cell<Option<ui_core::focus::FocusId>>>,
}

impl Stateful {
    fn new(held: reactive_core::RwSignal<f32>, local_start: f32) -> Self {
        Self {
            held,
            local_start,
            roots: Rc::default(),
            local: Rc::default(),
            field: Rc::default(),
        }
    }
}

impl App for Stateful {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        self.roots.set(self.roots.get() + 1);
        let local = reactive_core::signal(self.local_start);
        self.local.set(Some(local));
        let held = self.held;
        let tint = ui_core::Rectangle::new(
            layout_core::LayoutStyle::new().width(40.0).height(40.0),
            move || {
                renderer_core::RectStyle::filled(
                    renderer_core::Color::rgba(local.get(), held.get(), 0.0, 1.0),
                    0.0,
                )
            },
        )
        .expect("a rectangle builds");
        // Drawn in a color that does not show, so a blinking caret cannot make two frames of the same state differ.
        let field = ui_core::Input::new(
            reactive_core::signal(String::new()),
            ui_core::Lines::One,
            layout_core::LayoutStyle::new().width(40.0).height(16.0),
            || renderer_core::TextStyle::new(12.0, renderer_core::Color::TRANSPARENT),
        )
        .expect("a field builds");
        self.field.set(Some(field.focus_id()));
        Box::new(
            ui_core::Container::new(
                layout_core::LayoutStyle::new(),
                vec![ui_core::box_item(tint), ui_core::box_item(field)],
            )
            .expect("a container builds"),
        )
    }
}

#[derive(Clone, Default)]
struct RendererLog {
    frames_per_renderer: Rc<std::cell::RefCell<Vec<u32>>>,
    alive: Rc<Cell<u32>>,
}

struct LoggedRenderer {
    inner: Box<dyn RenderBackend>,
    index: usize,
    log: RendererLog,
}

impl RenderBackend for LoggedRenderer {
    fn begin_frame(
        &mut self,
        width: u32,
        height: u32,
        scale_factor: f32,
        generation: u64,
    ) -> Result<(), renderer_core::RendererError> {
        self.inner
            .begin_frame(width, height, scale_factor, generation)
    }

    fn render_frame(
        &mut self,
        commands: &[renderer_core::DrawCommand],
        clear_color: Option<renderer_core::Color>,
    ) -> Result<(), renderer_core::RendererError> {
        self.log.frames_per_renderer.borrow_mut()[self.index] += 1;
        self.inner.render_frame(commands, clear_color)
    }

    fn read_rgba(&self) -> Option<Vec<u8>> {
        self.inner.read_rgba()
    }
}

impl Drop for LoggedRenderer {
    fn drop(&mut self) {
        self.log.alive.set(self.log.alive.get() - 1);
    }
}

thread_local! {
    static FREED_MEMORY_RETURNS: Cell<u32> = const { Cell::new(0) };
}

fn count_freed_memory_return() {
    FREED_MEMORY_RETURNS.with(|returns| returns.set(returns.get() + 1));
}

fn freed_memory_returns() -> u32 {
    FREED_MEMORY_RETURNS.with(Cell::get)
}

/// The built-in host, with its offscreen renderers logged and its release of freed memory counted rather than performed.
struct LoggedHost {
    inner: crate::runner::host::BuiltinHost<HeadlessWindow>,
    log: RendererLog,
}

impl LoggedHost {
    fn new(log: RendererLog) -> Self {
        Self {
            inner: crate::runner::host::BuiltinHost::new()
                .returning_freed_memory_with(count_freed_memory_return),
            log,
        }
    }
}

impl RendererHost<HeadlessWindow> for LoggedHost {
    fn start(&mut self, window: &HeadlessWindow, req: &RendererRequest<'_>) -> RendererStart {
        self.inner.start(window, req)
    }

    fn text_metrics(&self) -> Option<Arc<dyn renderer_core::TextMetrics>> {
        Some(Arc::new(renderer_text::ShaperMetrics))
    }

    fn render_thread(&self) -> Option<&RenderThread> {
        self.inner.render_thread()
    }

    fn suspend(&mut self) {
        self.inner.suspend();
    }

    fn retire(&mut self) {
        self.inner.retire();
    }

    fn build_offscreen(
        &mut self,
        window: &HeadlessWindow,
        req: &RendererRequest<'_>,
    ) -> Option<Box<dyn RenderBackend>> {
        let inner = self.inner.build_offscreen(window, req)?;
        let index = {
            let mut frames = self.log.frames_per_renderer.borrow_mut();
            frames.push(0);
            frames.len() - 1
        };
        self.log.alive.set(self.log.alive.get() + 1);
        Some(Box::new(LoggedRenderer {
            inner,
            index,
            log: self.log.clone(),
        }))
    }
}

fn stateful_handler(app: Stateful, log: RendererLog) -> AppHandler<HeadlessWindow, ()> {
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(app)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "presentation-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.renderer_host = Box::new(LoggedHost::new(log));
    handler
}

fn node_ids(handler: &AppHandler<HeadlessWindow, ()>) -> Vec<u64> {
    let mut nodes = Vec::new();
    if let Some(tree) = &handler.tree {
        tree.walk(&mut nodes);
    }
    nodes.into_iter().map(|node| node.id).collect()
}

fn resume(handler: &mut AppHandler<HeadlessWindow, ()>, window: &HeadlessWindow) {
    handler.new_events();
    assert!(handler.on_resume(window), "a headless resume builds one");
    handler.about_to_wait();
}

/// Hiding a window gives back what presents it and nothing else; showing it again draws the very same tree, whole.
#[test]
fn a_suspended_window_keeps_its_tree_and_presents_it_whole_on_resume() {
    let held = reactive_core::signal(0.25f32);
    let app = Stateful::new(held, 0.0);
    let (roots, local, field) = (
        Rc::clone(&app.roots),
        Rc::clone(&app.local),
        Rc::clone(&app.field),
    );
    let log = RendererLog::default();
    let mut handler = stateful_handler(app, log.clone());
    let window = HeadlessWindow::new(120, 80);

    resume(&mut handler, &window);
    let local = local.get().expect("the tree made its signal");
    let field = field.get().expect("the tree made its field");
    local.set(0.75);
    ui_core::focus::request(field);
    run_a_pass(&mut handler, &window);
    handler.about_to_wait();
    let ids = node_ids(&handler);
    assert_eq!(roots.get(), 1, "precondition: one tree built");

    let returned_before_suspend = freed_memory_returns();
    handler.on_suspend();
    assert!(
        handler.renderer.is_none() && log.alive.get() == 0,
        "a suspended window must hold no renderer, and with it no pixmap"
    );
    assert!(
        freed_memory_returns() > returned_before_suspend,
        "the rasterizer's pages go back to the system once nothing is kept warm"
    );

    held.set(0.5);
    resume(&mut handler, &window);
    assert_eq!(roots.get(), 1, "resume rebuilt the tree");
    assert_eq!(local.get(), 0.75, "the tree's own signal was reset");
    assert_eq!(node_ids(&handler), ids, "the tree's nodes changed identity");
    assert_eq!(
        ui_core::focus::current(),
        Some(field),
        "the field lost the keyboard"
    );

    run_a_pass(&mut handler, &window);
    handler.about_to_wait();
    assert_eq!(
        *log.frames_per_renderer.borrow(),
        vec![1, 1],
        "the first frame after resume is the new renderer's first, so nothing retained went into it"
    );
    let resumed = handler
        .last_frame_rgba()
        .expect("a headless frame reads back");
    handler.on_suspend();
    drop(handler);

    let mut fresh = stateful_handler(Stateful::new(held, 0.75), RendererLog::default());
    resume(&mut fresh, &window);
    run_a_pass(&mut fresh, &window);
    fresh.about_to_wait();
    let fresh_frame = fresh
        .last_frame_rgba()
        .expect("a headless frame reads back");
    assert!(
        resumed == fresh_frame,
        "the frame after resume differs from a fresh window showing the same state"
    );
}

/// A kept tree comes back clean — nothing changed while it was hidden — and still has to be drawn, because the renderer that drew it last is gone.
#[test]
fn a_resumed_window_with_nothing_changed_still_draws() {
    let log = RendererLog::default();
    let mut handler = stateful_handler(Stateful::new(reactive_core::signal(0.0), 0.0), log.clone());
    let window = HeadlessWindow::new(120, 80);
    resume(&mut handler, &window);
    run_a_pass(&mut handler, &window);
    handler.about_to_wait();

    handler.on_suspend();
    resume(&mut handler, &window);
    run_a_pass(&mut handler, &window);
    handler.about_to_wait();

    assert_eq!(
        *log.frames_per_renderer.borrow(),
        vec![1, 1],
        "the resumed window drew nothing, so it would stay blank until something in it changed"
    );
    run_a_pass(&mut handler, &window);
    assert_eq!(
        *log.frames_per_renderer.borrow(),
        vec![1, 1],
        "once drawn, a clean tree goes back to drawing on change only"
    );
}

/// A 120x80 card showing `Grab`, with a 40x40 grip at its top-left showing `EwResize` that drags.
struct Handles;

impl App for Handles {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let grip = ui_core::StyledContainer::new(
            layout_core::LayoutStyle::new().width(40.0).height(40.0),
            |_| renderer_core::RectStyle::default(),
            vec![],
        )
        .expect("a grip builds")
        .cursor(platform_core::Cursor::EwResize)
        .on_drag(|_, _| {});
        let card = ui_core::StyledContainer::new(
            layout_core::LayoutStyle::new()
                .flex_column()
                .width(120.0)
                .height(80.0),
            |_| renderer_core::RectStyle::default(),
            vec![ui_core::box_item(grip)],
        )
        .expect("a card builds")
        .cursor(platform_core::Cursor::Grab);
        ui_core::box_item(card)
    }
}

/// The runner forwards a box's cursor request to the window: the innermost hovered box decides, a drag keeps its shape wherever the pointer goes, and leaving hands the shape back.
#[test]
fn the_window_shows_the_cursor_the_box_under_the_pointer_asks_for() {
    use platform_core::{Cursor, PointerButton, PointerSource};

    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Handles)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "cursor-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    let window = HeadlessWindow::new(120, 80);
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);

    let moved = |x, y| Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    };
    handler.on_event(moved(20.0, 20.0), window.now(), &window);
    handler.on_event(moved(20.0, 20.0), window.now(), &window);
    assert_eq!(window.cursor(), Cursor::EwResize, "over the grip");
    handler.on_event(moved(100.0, 60.0), window.now(), &window);
    assert_eq!(window.cursor(), Cursor::Grab, "over the card only");

    handler.on_event(moved(20.0, 20.0), window.now(), &window);
    handler.on_event(
        Event::PointerPressed {
            x: 20.0,
            y: 20.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        window.now(),
        &window,
    );
    handler.on_event(moved(300.0, 300.0), window.now(), &window);
    assert_eq!(
        window.cursor(),
        Cursor::EwResize,
        "a drag keeps its shape outside"
    );
    handler.on_event(
        Event::PointerReleased {
            x: 300.0,
            y: 300.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
        window.now(),
        &window,
    );
    assert_eq!(
        window.cursor(),
        Cursor::Default,
        "and gives it back where it ended"
    );
}

/// A blocking overlay over the bottom half of a 120x80 window that takes every pointer event landing on it.
struct LowerBlanket;

impl ui_tree::OverlaySink for LowerBlanket {
    fn content_rect(&self) -> geometry_core::Rect {
        geometry_core::Rect::new(0.0, 40.0, 120.0, 40.0)
    }

    fn dispatch(&self, _event: &Event) -> EventResult {
        EventResult::Handled
    }

    fn drawn_boxes(&self) -> Vec<geometry_core::Rect> {
        vec![self.content_rect()]
    }
}

/// A move the overlay layer takes skips the tree's hit-testing, not the tree: the box the pointer slid off hears it leave, and a drag under way keeps going.
#[test]
fn a_box_hovered_under_an_overlay_hears_the_pointer_move_onto_it() {
    use platform_core::{Cursor, PointerButton, PointerSource};

    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Handles)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "covered-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    let window = HeadlessWindow::new(120, 80);
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    let blanket = ui_tree::register_overlay(Rc::new(LowerBlanket));

    let moved = |x, y| Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    };
    handler.on_event(moved(100.0, 20.0), window.now(), &window);
    assert_eq!(window.cursor(), Cursor::Grab, "over the card");
    handler.on_event(moved(100.0, 60.0), window.now(), &window);
    assert_eq!(
        window.cursor(),
        Cursor::Default,
        "the card under the overlay is no longer hovered"
    );

    handler.on_event(moved(20.0, 20.0), window.now(), &window);
    handler.on_event(
        Event::PointerPressed {
            x: 20.0,
            y: 20.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        window.now(),
        &window,
    );
    handler.on_event(moved(20.0, 60.0), window.now(), &window);
    assert_eq!(
        window.cursor(),
        Cursor::EwResize,
        "a drag carried under the overlay keeps its shape"
    );

    ui_tree::unregister_overlay(blanket);
}

thread_local! {
    static DROPPED_UNDER: Cell<Option<Option<reactive_core::SurfaceHandle>>> = const { Cell::new(None) };
}

/// Notes which surface is active when it is dropped.
struct SurfaceWitness(layout_core::NodeId);

impl ui_core::LayoutItem for SurfaceWitness {
    fn layout_node(&self) -> layout_core::NodeId {
        self.0
    }
}

impl ui_tree::Component for SurfaceWitness {
    fn view(&self) -> ui_tree::RenderNode {
        ui_tree::RenderNode::group([])
    }
}

impl Drop for SurfaceWitness {
    fn drop(&mut self) {
        DROPPED_UNDER.with(|at| at.set(Some(reactive_core::current_surface())));
    }
}

struct Witnessed;

impl App for Witnessed {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(SurfaceWitness(leaf()))
    }
}

/// A tree's widgets withdraw what they registered from their surface's worlds as they drop, so the tree has to go while that surface is still there and active.
#[test]
fn a_dropped_handler_drops_its_tree_inside_its_surface() {
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Witnessed)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "drop-order-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    let surface = ui_core::Surface::new();
    let handle = surface.handle();
    handler.surface = Some(surface);
    handler.entered(|handler| handler.tree = Some(handler.app.mount()));

    drop(handler);

    assert_eq!(DROPPED_UNDER.with(Cell::get), Some(Some(handle)));
}

#[test]
fn focus_the_surface_took_out_of_every_box_leaves_none_focused() {
    let mut handler = handler();
    let window = HeadlessWindow::new(120, 80);
    let id = ui_core::focus::next_id();
    ui_core::focus::register_as(id, ui_core::focus::FocusKind::Widget);
    ui_core::focus::request(id);

    handler.on_event(
        Event::FocusChanged { is_focused: false },
        window.now(),
        &window,
    );
    assert_eq!(
        ui_core::focus::current(),
        Some(id),
        "a window that only lost focus gets its box back on return"
    );
    handler.on_event(Event::FocusLeftBoxes, window.now(), &window);
    assert_eq!(ui_core::focus::current(), None);
}

/// Back is answered by the app's own history first, and handed back to the platform only when there is nothing left: at the first entry, Android sends the task away.
#[test]
fn back_steps_the_history_until_there_is_none_left_to_step() {
    let at = |path: &str| platform_core::LocationFormat::root().parse(path).unwrap();
    let sink = platform_core::HistorySink::default();
    let mut handler = handler();
    handler.location = Some(super::super::location::LocationBinding::new(Box::new(
        platform_core::FixedLocation::new([at("/"), at("/a")]).recording_into(sink.clone()),
    )));
    handler.hand_over_location();
    let window = HeadlessWindow::new(4, 4);
    handler.new_events();

    assert!(handler.on_back(&window));
    assert_eq!(*sink.lock().unwrap(), [at("/")]);
    assert!(!handler.on_back(&window));
    handler.about_to_wait();
    assert_eq!(*sink.lock().unwrap(), [at("/")]);
}

/// Counts the frames its platform is told of.
struct FrameCount(Rc<Cell<u32>>);

impl platform_core::LocationSource for FrameCount {
    fn initial(&mut self) -> Vec<platform_core::Location> {
        Vec::new()
    }

    fn push(&mut self, _history: &[platform_core::Location]) {}

    fn replace(&mut self, _history: &[platform_core::Location]) {}

    fn back(&mut self, _count: usize, _history: &[platform_core::Location]) {}

    fn frame_drawn(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn the_source_of_the_address_hears_of_each_frame_drawn_and_of_no_other() {
    let frames = Rc::new(Cell::new(0));
    let mut handler = handler();
    handler.location = Some(super::super::location::LocationBinding::new(Box::new(
        FrameCount(frames.clone()),
    )));
    let window = HeadlessWindow::new(120, 80);
    assert!(handler.on_resume(&window));
    assert_eq!(frames.get(), 0);

    run_a_pass(&mut handler, &window);
    assert_eq!(frames.get(), 1);
    run_a_pass(&mut handler, &window);
    assert_eq!(frames.get(), 1, "a pass with nothing new draws no frame");
}

/// The platform moving by itself is followed and never reported straight back to it.
#[test]
fn a_history_the_platform_reports_is_not_echoed_to_it() {
    let at = |path: &str| platform_core::LocationFormat::root().parse(path).unwrap();
    let sink = platform_core::HistorySink::default();
    let mut handler = handler();
    handler.location = Some(super::super::location::LocationBinding::new(Box::new(
        platform_core::FixedLocation::new([at("/")]).recording_into(sink.clone()),
    )));
    handler.hand_over_location();
    let window = HeadlessWindow::new(4, 4);

    handler.on_event(
        Event::LocationChanged {
            history: vec![at("/"), at("/b")],
        },
        window.now(),
        &window,
    );
    assert_eq!(platform_core::location_history(), [at("/"), at("/b")]);
    assert_eq!(
        *sink.lock().unwrap(),
        [at("/")],
        "the platform already stands there"
    );
}

/// A location the hot channel names opens as a link opened into the running app does: on top of where the app is.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_link_from_the_hot_channel_opens_on_top_of_where_the_app_is() {
    let at = |path: &str| platform_core::LocationFormat::root().parse(path).unwrap();
    let mut handler = handler();
    handler.location = Some(super::super::location::LocationBinding::new(Box::new(
        platform_core::FixedLocation::new([at("/preview/a")]),
    )));
    handler.hand_over_location();
    let window = HeadlessWindow::new(4, 4);

    handler.open_link("/preview/b?args=n:2", &window);
    assert_eq!(
        platform_core::location_history(),
        [at("/preview/a"), at("/preview/b?args=n:2")]
    );
}

/// Counts the loop wakes the runner hands the app's runtime.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
struct Woken {
    app: LocalApp<Unchanging>,
    wakers: Rc<Cell<u32>>,
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl AppRuntime for Woken {
    fn mount(&mut self) -> Box<dyn crate::tree::UiTree> {
        self.app.mount()
    }

    fn clear_color(&self) -> Option<renderer_core::Color> {
        self.app.clear_color()
    }

    fn window_config(&self) -> Option<platform_core::WindowConfig> {
        self.app.window_config()
    }

    fn on_frame(&mut self, ctx: &mut platform_core::AppContext) {
        self.app.on_frame(ctx)
    }

    fn install_task_waker(&self, _waker: platform_core::RedrawWaker) {
        self.wakers.set(self.wakers.get() + 1);
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
fn woken(wakers: &Rc<Cell<u32>>) -> Box<dyn AppRuntime> {
    Box::new(Woken {
        app: LocalApp(Unchanging),
        wakers: Rc::clone(wakers),
    })
}

/// A reloaded dylib links a reactive-core copy of its own, whose waker slot starts empty: without the wake handed over again, its tasks and timers sit until the next input event.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_runtime_swapped_in_by_a_reload_is_handed_the_loop_wake() {
    let first = Rc::new(Cell::new(0));
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        woken(&first),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "reload-waker-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    let window = HeadlessWindow::new(40, 40);
    handler.new_events();
    assert!(handler.on_resume(&window));
    assert_eq!(first.get(), 1, "precondition: the resume hands one over");

    let reloaded = Rc::new(Cell::new(0));
    handler.swap_app(woken(&reloaded), &window);
    assert_eq!(reloaded.get(), 1, "the incoming runtime is handed the wake");
    assert!(handler.tree.is_some(), "and its tree is mounted");
}

/// An app of one `text` naming no family, as `.rsx` writes one.
struct Labeled;

impl App for Labeled {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        Box::new(
            ui_core::Text::declaring(
                || "Configured".to_string(),
                layout_core::LayoutStyle::new(),
                |t| t,
            )
            .expect("a text builds"),
        )
    }
}

fn drawn_family(handler: &AppHandler<HeadlessWindow, ()>) -> renderer_core::FontFamily {
    ui_core::relayout_if_dirty();
    let tree = handler.tree.as_ref().expect("a tree is mounted");
    let frame = tree.frame();
    frame
        .iter()
        .find_map(|command| match command {
            renderer_core::DrawCommand::Text { style, .. } => Some(style.font_family.clone()),
            _ => None,
        })
        .expect("the tree drew its text")
}

/// The family a surface is configured with is where its text starts, and the app moves it while the surface runs without building anything again.
#[test]
fn a_surface_opens_in_its_configured_family_and_follows_a_new_one() {
    crate::backend::init_default_text_metrics();
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Labeled)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup {
            faces: Vec::new(),
            family: Some(renderer_core::FontFamily::named("Telar Configured Face")),
        },
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "font-family-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    let window = HeadlessWindow::new(200, 40);
    handler.remount(&window);
    let configured = renderer_core::FontFamily::named("Telar Configured Face");
    assert_eq!(
        drawn_family(&handler),
        renderer_core::FontFamily::stack([configured, renderer_core::FontFamily::SansSerif])
    );

    ui_core::set_font_family(Some(renderer_core::FontFamily::Monospace));
    assert_eq!(drawn_family(&handler), renderer_core::FontFamily::Monospace);

    handler.remount(&window);
    assert_eq!(
        drawn_family(&handler),
        renderer_core::FontFamily::Monospace,
        "a tree built again keeps what the app chose over what the surface was configured with"
    );
}

/// A tree that counts the pointer presses that reach it.
struct Heard(Rc<Cell<u32>>, layout_core::NodeId);

impl ui_core::LayoutItem for Heard {
    fn layout_node(&self) -> layout_core::NodeId {
        self.1
    }
}

impl ui_tree::Component for Heard {
    fn view(&self) -> ui_tree::RenderNode {
        ui_tree::RenderNode::group([])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        if matches!(event, Event::PointerPressed { .. }) {
            self.0.set(self.0.get() + 1);
        }
        EventResult::Ignored
    }
}

struct Listening(Rc<Cell<u32>>);

impl App for Listening {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(Heard(Rc::clone(&self.0), leaf()))
    }
}

/// An overlay that takes every press for itself and lets everything else through.
#[derive(Default)]
struct Shield {
    seen: u32,
}

impl DevOverlay for Shield {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn on_event(&mut self, event: &Event) -> ui_tree::OverlayResponse {
        self.seen += 1;
        ui_tree::OverlayResponse {
            consumed: matches!(event, Event::PointerPressed { .. }),
            action: None,
        }
    }
}

fn overlaid<D: DevOverlay>(app: Box<dyn AppRuntime>) -> AppHandler<HeadlessWindow, D> {
    build_app_handler::<HeadlessWindow, D>(
        app,
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "overlay-test".to_string(),
        SurfaceRenderer::builtin(),
    )
}

fn press_at(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: platform_core::PointerButton::Primary,
        source: platform_core::PointerSource::Mouse,
        count: None,
    }
}

/// The overlay sits over the app, so a press it claims is one the app must never also act on.
#[test]
fn a_press_the_overlay_consumes_never_reaches_the_tree() {
    let heard = Rc::new(Cell::new(0));
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<Shield>(Box::new(LocalApp(Listening(Rc::clone(&heard)))));
    handler.tree = Some(handler.app.mount());

    handler.on_event(press_at(10.0, 10.0), window.now(), &window);
    assert_eq!(heard.get(), 0, "the overlay took the press");
    handler.on_event(
        Event::PointerMoved {
            x: 10.0,
            y: 10.0,
            source: platform_core::PointerSource::Mouse,
        },
        window.now(),
        &window,
    );
    assert_eq!(handler.dev.seen, 2, "the overlay sees every event first");

    let mut bare = overlaid::<()>(Box::new(LocalApp(Listening(Rc::clone(&heard)))));
    bare.tree = Some(bare.app.mount());
    bare.on_event(press_at(10.0, 10.0), window.now(), &window);
    assert_eq!(heard.get(), 1, "with no overlay the press is the app's");
}

/// An overlay that has whatever hovers the window for itself.
#[derive(Default)]
struct Hovered;

impl DevOverlay for Hovered {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn on_event(&mut self, event: &Event) -> ui_tree::OverlayResponse {
        ui_tree::OverlayResponse {
            consumed: event.point().is_some(),
            action: None,
        }
    }
}

#[test]
fn what_the_dev_overlay_has_hovering_it_leaves_the_app() {
    struct Hears(Rc<RefCell<Vec<Event>>>, layout_core::NodeId);
    impl ui_core::LayoutItem for Hears {
        fn layout_node(&self) -> layout_core::NodeId {
            self.1
        }
    }
    impl ui_tree::Component for Hears {
        fn view(&self) -> ui_tree::RenderNode {
            ui_tree::RenderNode::group([])
        }
        fn on_event(&mut self, event: &Event) -> EventResult {
            self.0.borrow_mut().push(event.clone());
            EventResult::Ignored
        }
    }
    struct Hearing(Rc<RefCell<Vec<Event>>>);
    impl App for Hearing {
        fn root(&self) -> Box<dyn ui_core::LayoutItem> {
            Box::new(Hears(Rc::clone(&self.0), leaf()))
        }
    }

    let heard = Rc::new(RefCell::new(Vec::new()));
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<Hovered>(Box::new(LocalApp(Hearing(Rc::clone(&heard)))));
    handler.tree = Some(handler.app.mount());
    let hovers = [
        Event::PointerMoved {
            x: 10.0,
            y: 10.0,
            source: platform_core::PointerSource::Mouse,
        },
        Event::DragOver {
            x: 10.0,
            y: 10.0,
            offer: platform_core::DragOffer::of(
                &platform_core::DragData::new(),
                platform_core::DragActions::Copy,
            ),
        },
    ];
    for hover in hovers {
        handler.on_event(hover, window.now(), &window);
    }
    assert_eq!(*heard.borrow(), [Event::CursorLeft, Event::DragLeft]);
}

/// A tree that keeps the count each press reached it with.
struct PressCounts(
    Rc<RefCell<Vec<Option<platform_core::PressCount>>>>,
    layout_core::NodeId,
);

impl ui_core::LayoutItem for PressCounts {
    fn layout_node(&self) -> layout_core::NodeId {
        self.1
    }
}

impl ui_tree::Component for PressCounts {
    fn view(&self) -> ui_tree::RenderNode {
        ui_tree::RenderNode::group([])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        if let Event::PointerPressed { count, .. } = event {
            self.0.borrow_mut().push(*count);
        }
        EventResult::Ignored
    }
}

struct PressCounting(Rc<RefCell<Vec<Option<platform_core::PressCount>>>>);

impl App for PressCounting {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(PressCounts(Rc::clone(&self.0), leaf()))
    }
}

/// A stalled loop hands on at once what the hand did a while apart: two presses half a second apart are two single presses, however late they arrive, and their stamps leave the clock where the platform's time put it.
#[test]
fn presses_delivered_together_are_timed_as_they_happened() {
    let counts = Rc::new(RefCell::new(Vec::new()));
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<()>(Box::new(LocalApp(PressCounting(Rc::clone(&counts)))));
    handler.tree = Some(handler.app.mount());
    let first = window.now();
    let gap = std::time::Duration::from_millis(500);
    window.clock().advance(gap * 3);

    handler.on_event(press_at(10.0, 10.0), first, &window);
    handler.on_event(press_at(10.0, 10.0), first + gap, &window);

    let single = platform_core::PressCount::new(1);
    assert_eq!(*counts.borrow(), [single, single]);
    assert_eq!(reactive_core::clock_now(), window.now());
}

/// An overlay that wants idle frames, and optionally the accessibility tree.
#[derive(Default)]
struct Watching {
    frames: u32,
    reading: bool,
    heard: Vec<String>,
}

impl DevOverlay for Watching {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        self.frames += 1;
        std::borrow::Cow::Borrowed(base)
    }

    fn needs_frame(&self) -> bool {
        true
    }

    fn wants_access(&self) -> bool {
        self.reading
    }

    fn on_access(&mut self, nodes: &[platform_core::AccessNode]) {
        self.heard = nodes.iter().map(|n| n.name.clone()).collect();
    }
}

/// An FPS readout has to fall to zero once the app stops drawing, which it can only do if the overlay is still handed frames.
#[test]
fn an_overlay_that_needs_frames_keeps_them_coming_while_the_app_is_idle() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<Watching>(Box::new(LocalApp(Unchanging)));
    handler.new_events();
    assert!(handler.on_resume(&window));
    handler.about_to_wait();
    run_a_pass(&mut handler, &window);
    let settled = handler.dev.frames;

    assert_eq!(
        handler.about_to_wait(),
        Some(window.now() + HW_KEEPALIVE_INTERVAL),
        "a clean tree still wakes the loop for the overlay"
    );
    window.clock().advance(HW_KEEPALIVE_INTERVAL);
    run_a_pass(&mut handler, &window);
    assert_eq!(
        handler.dev.frames,
        settled + 1,
        "and the wake composes a frame"
    );
}

/// An overlay whose picture changes while the app beneath it stays still.
#[derive(Default)]
struct Repainting {
    dirty: bool,
    frames: u32,
}

impl DevOverlay for Repainting {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        self.frames += 1;
        self.dirty = false;
        std::borrow::Cow::Borrowed(base)
    }

    fn is_dirty(&self) -> bool {
        self.dirty
    }
}

/// A renderer re-presents a frame whose generation it already drew, so an overlay that changed over a still app has to move the number, and its change must not wait for a keepalive that a rasterizing run never takes.
#[test]
fn an_overlay_that_changed_is_drawn_at_once_under_a_new_generation() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<Repainting>(Box::new(LocalApp(Unchanging)));
    handler.new_events();
    assert!(handler.on_resume(&window));
    handler.about_to_wait();
    run_a_pass(&mut handler, &window);
    let settled = handler.dev.frames;
    let drawn = handler.generation.last;

    run_a_pass(&mut handler, &window);
    assert_eq!(
        handler.dev.frames, settled,
        "precondition: a clean overlay over a clean tree is handed no frame"
    );

    handler.dev.dirty = true;
    run_a_pass(&mut handler, &window);
    assert_eq!(
        handler.dev.frames,
        settled + 1,
        "the changed overlay is composed in the next pass"
    );
    assert!(
        handler.generation.last > drawn,
        "under a generation the renderer has not drawn"
    );
}

/// An overlay that shows one panel, and runs the control of the number pressed.
#[derive(Default)]
struct Showing {
    ask: Option<ui_tree::PanelAsk>,
    press: Option<u32>,
    answer: Option<ui_tree::PanelAnswer>,
    /// The answer each frame was drawn with.
    drawn: Vec<Option<ui_tree::PanelAnswer>>,
    dirty: bool,
    /// Whether it asks for the first panel listed as soon as it hears of one.
    takes_the_first: bool,
}

impl DevOverlay for Showing {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        self.drawn.push(self.answer.clone());
        self.dirty = false;
        std::borrow::Cow::Borrowed(base)
    }

    fn on_event(&mut self, event: &Event) -> ui_tree::OverlayResponse {
        ui_tree::OverlayResponse {
            consumed: true,
            action: self
                .press
                .filter(|_| matches!(event, Event::PointerPressed { .. }))
                .map(DevAction::RunPanelControl),
        }
    }

    fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn panel_ask(&self) -> Option<ui_tree::PanelAsk> {
        self.ask.clone()
    }

    fn on_panels(&mut self, answer: ui_tree::PanelAnswer) {
        self.dirty |= self.answer.as_ref() != Some(&answer);
        if let Some(ask) = self.ask.as_mut().filter(|_| self.takes_the_first) {
            ask.shown = answer.panels.first().map(|panel| panel.key);
        }
        self.answer = Some(answer);
    }

    fn forget_frames(&mut self) {
        self.answer = None;
    }
}

/// An app whose runtime answers how many times its panels have been read, as how long it has kept them.
struct Read {
    app: LocalApp<Unchanging>,
    reads: Rc<Cell<u32>>,
}

impl AppRuntime for Read {
    fn mount(&mut self) -> Box<dyn crate::tree::UiTree> {
        self.app.mount()
    }

    fn clear_color(&self) -> Option<renderer_core::Color> {
        self.app.clear_color()
    }

    fn window_config(&self) -> Option<platform_core::WindowConfig> {
        self.app.window_config()
    }

    fn on_frame(&mut self, ctx: &mut platform_core::AppContext) {
        self.app.on_frame(ctx)
    }

    fn read_panels(
        &self,
        _ask: &ui_tree::PanelAsk,
        _read_here: &mut dyn FnMut(&ui_tree::PanelAsk) -> ui_tree::PanelAnswer,
    ) -> Option<ui_tree::PanelAnswer> {
        self.reads.set(self.reads.get() + 1);
        Some(read_as(self.reads.get()))
    }
}

fn read_as(reads: u32) -> ui_tree::PanelAnswer {
    ui_tree::PanelAnswer {
        elapsed: std::time::Duration::from_secs(reads.into()),
        ..Default::default()
    }
}

/// A handler whose first frame is drawn, showing `app`'s panels as `ask` says.
fn showing(
    app: Box<dyn AppRuntime>,
    ask: Option<ui_tree::PanelAsk>,
    window: &HeadlessWindow,
) -> AppHandler<HeadlessWindow, Showing> {
    let mut handler = overlaid::<Showing>(app);
    handler.dev.ask = ask;
    handler.new_events();
    assert!(handler.on_resume(window));
    run_a_pass(&mut handler, window);
    handler
}

#[test]
fn no_panel_is_read_unless_the_overlay_asks() {
    let window = HeadlessWindow::new(120, 80);
    let reads = Rc::new(Cell::new(0));
    let app = || {
        Box::new(Read {
            app: LocalApp(Unchanging),
            reads: Rc::clone(&reads),
        })
    };
    let handler = showing(app(), None, &window);
    assert_eq!(handler.dev.drawn, [None], "a frame was composed");
    assert_eq!(reads.get(), 0);
    drop(handler);

    let handler = showing(app(), Some(ui_tree::PanelAsk::default()), &window);
    assert_eq!(
        handler.dev.drawn,
        [Some(read_as(1))],
        "in the frame it asked in"
    );
}

/// A renderer re-presents a frame whose generation it already drew, and an overlay changes with what it is handed for the very frame it draws.
#[test]
fn an_overlay_changed_by_what_it_is_handed_is_drawn_under_a_new_generation() {
    let window = HeadlessWindow::new(120, 80);
    let app = Box::new(Read {
        app: LocalApp(Unchanging),
        reads: Rc::default(),
    });
    let mut handler = showing(app, Some(ui_tree::PanelAsk::default()), &window);
    let drawn = handler.generation.last;

    handler.pacer.presentation_owed = true;
    run_a_pass(&mut handler, &window);
    assert_eq!(handler.dev.drawn.last(), Some(&Some(read_as(2))));
    assert!(handler.generation.last > drawn);
}

/// An app with a panel that says how often its button was pressed, which nothing on its screen does.
#[cfg(feature = "panels")]
struct Pressed;

#[cfg(feature = "panels")]
struct PressedPanel(reactive_core::RwSignal<u32>);

#[cfg(feature = "panels")]
impl crate::panels::Panel for PressedPanel {
    fn title(&self) -> String {
        "Pressed".into()
    }

    fn describe(&self, view: &mut crate::panels::View) {
        let pressed = self.0;
        view.fact("Pressed", pressed.get());
        view.button("Press", move || pressed.set(pressed.get() + 1));
    }
}

#[cfg(feature = "panels")]
impl App for Pressed {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        let root = Unchanging.root();
        let pressed = reactive_core::signal(0);
        crate::panels::register(|| PressedPanel(pressed));
        root
    }
}

/// A handler showing the panel of [`Pressed`], and the number of its button.
#[cfg(feature = "panels")]
fn showing_pressed(window: &HeadlessWindow) -> AppHandler<HeadlessWindow, Showing> {
    let ask = Some(ui_tree::PanelAsk::default());
    let mut handler = showing(Box::new(LocalApp(Pressed)), ask, window);
    let listed = handler.dev.answer.take().expect("the panels").panels;
    handler.dev.ask = Some(ui_tree::PanelAsk {
        shown: Some(listed[0].key),
        open_row: None,
    });
    handler.pacer.presentation_owed = true;
    run_a_pass(&mut handler, window);
    handler.dev.press = Some(button_of(&handler));
    handler
}

#[cfg(feature = "panels")]
fn button_of(handler: &AppHandler<HeadlessWindow, Showing>) -> u32 {
    let shown = handler.dev.answer.as_ref().and_then(|a| a.shown.as_ref());
    let controls = shown.expect("the panel").blocks.iter().find_map(|block| {
        let ui_tree::PanelBlock::Controls(controls) = block else {
            return None;
        };
        Some(controls)
    });
    match controls.expect("its controls").as_slice() {
        [ui_tree::PanelControl::Button { action, .. }] => *action,
        controls => panic!("not one button: {controls:?}"),
    }
}

/// How often the button was pressed, as the last frame shows it.
#[cfg(feature = "panels")]
fn pressed_in(handler: &AppHandler<HeadlessWindow, Showing>) -> f64 {
    let drawn = handler.dev.drawn.last().and_then(Option::as_ref);
    let shown = drawn.and_then(|answer| answer.shown.as_ref());
    match shown.map(|report| report.blocks.as_slice()) {
        Some([ui_tree::PanelBlock::Facts(facts), ..]) => match facts[0].value {
            ui_tree::PanelCell::Number(pressed) => pressed,
            ref value => panic!("not a number: {value:?}"),
        },
        blocks => panic!("no panel is drawn: {blocks:?}"),
    }
}

#[cfg(feature = "panels")]
#[test]
fn a_panel_asked_for_as_soon_as_it_is_listed_is_shown_in_that_frame() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<Showing>(Box::new(LocalApp(Pressed)));
    handler.dev.ask = Some(ui_tree::PanelAsk::default());
    handler.dev.takes_the_first = true;
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    assert_eq!(handler.dev.drawn.len(), 1);
    assert_eq!(pressed_in(&handler), 0.0);
}

/// What a control changes may be nowhere on the app's own screen, which is why there is a panel of it.
#[cfg(feature = "panels")]
#[test]
fn a_control_of_a_panel_runs_once_and_the_next_frame_shows_it() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = showing_pressed(&window);
    run_a_pass(&mut handler, &window);
    let settled = handler.dev.drawn.len();
    assert_eq!(pressed_in(&handler), 0.0);

    handler.on_event(press_at(10.0, 10.0), window.now(), &window);
    run_a_pass(&mut handler, &window);
    assert_eq!(handler.dev.drawn.len(), settled + 1);
    assert_eq!(pressed_in(&handler), 1.0);

    run_a_pass(&mut handler, &window);
    assert_eq!(handler.dev.drawn.len(), settled + 1, "and no other is due");
}

/// The number names another control in the build swapped in, or none.
#[cfg(all(feature = "dev", feature = "panels", not(target_arch = "wasm32")))]
#[test]
fn a_control_read_before_a_reload_does_nothing_until_the_panel_is_read_again() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = showing_pressed(&window);
    handler.swap_app(Box::new(LocalApp(Pressed)), &window);
    handler.on_event(press_at(10.0, 10.0), window.now(), &window);
    run_a_pass(&mut handler, &window);
    assert_eq!(pressed_in(&handler), 0.0);

    handler.on_event(press_at(10.0, 10.0), window.now(), &window);
    run_a_pass(&mut handler, &window);
    assert_eq!(pressed_in(&handler), 1.0);
}

/// Counts the accessibility snapshots the runner asks the app's runtime for.
struct Counted<A: App> {
    app: LocalApp<A>,
    snapshots: Rc<Cell<u32>>,
}

impl<A: App> AppRuntime for Counted<A> {
    fn mount(&mut self) -> Box<dyn crate::tree::UiTree> {
        self.app.mount()
    }

    fn clear_color(&self) -> Option<renderer_core::Color> {
        self.app.clear_color()
    }

    fn window_config(&self) -> Option<platform_core::WindowConfig> {
        self.app.window_config()
    }

    fn on_frame(&mut self, ctx: &mut platform_core::AppContext) {
        self.app.on_frame(ctx)
    }

    fn access_audit(
        &self,
        frame: &[renderer_core::DrawCommand],
        audit_here: crate::app_runtime::AuditFn,
    ) -> Option<platform_core::AccessAudit> {
        self.snapshots.set(self.snapshots.get() + 1);
        self.app.access_audit(frame, audit_here)
    }
}

fn counted(snapshots: &Rc<Cell<u32>>) -> Box<dyn AppRuntime> {
    Box::new(Counted {
        app: LocalApp(Labeled),
        snapshots: Rc::clone(snapshots),
    })
}

#[test]
fn an_overlay_that_asks_reads_the_window_as_a_screen_reader_would() {
    crate::backend::init_default_text_metrics();
    let snapshots = Rc::new(Cell::new(0));
    let window = HeadlessWindow::new(200, 40);
    let mut handler = overlaid::<Watching>(counted(&snapshots));
    handler.dev.reading = true;
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);

    assert_eq!(snapshots.get(), 1);
    assert!(
        handler.dev.heard.iter().any(|name| name == "Configured"),
        "the overlay hears the text the app drew: {:?}",
        handler.dev.heard
    );
}

/// Building the snapshot walks the focus registry and every drawn text, which a frame with no reader for it must not pay for.
#[test]
fn no_snapshot_is_built_unless_the_overlay_asks() {
    crate::backend::init_default_text_metrics();
    let window = HeadlessWindow::new(200, 40);

    let snapshots = Rc::new(Cell::new(0));
    let mut bare = overlaid::<()>(counted(&snapshots));
    bare.new_events();
    assert!(bare.on_resume(&window));
    run_a_pass(&mut bare, &window);
    assert_eq!(snapshots.get(), 0, "`()` costs nothing");
    drop(bare);

    let mut quiet = overlaid::<Watching>(counted(&snapshots));
    quiet.new_events();
    assert!(quiet.on_resume(&window));
    run_a_pass(&mut quiet, &window);
    assert!(quiet.dev.frames > 0, "precondition: a frame was composed");
    assert_eq!(
        snapshots.get(),
        0,
        "an overlay that does not ask is not handed one"
    );
}

/// An overlay that counts the component trees it is handed, asking for them only while `WANTS`.
#[derive(Default)]
struct Rooted<const WANTS: bool> {
    trees: usize,
}

impl<const WANTS: bool> DevOverlay for Rooted<WANTS> {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn wants_tree(&self) -> bool {
        WANTS
    }

    fn on_tree(&mut self, _nodes: &[crate::backend::SegmentNodeInfo]) {
        self.trees += 1;
    }
}

/// Walking the component tree visits every component, which a frame with no inspector for it must not pay for.
#[test]
fn the_component_tree_is_walked_only_for_an_overlay_that_asks() {
    crate::backend::init_default_text_metrics();
    let window = HeadlessWindow::new(200, 40);
    let mut quiet = overlaid::<Rooted<false>>(Box::new(LocalApp(Labeled)));
    quiet.new_events();
    assert!(quiet.on_resume(&window));
    run_a_pass(&mut quiet, &window);
    assert_eq!(quiet.dev.trees, 0);
    drop(quiet);

    let mut asking = overlaid::<Rooted<true>>(Box::new(LocalApp(Labeled)));
    asking.new_events();
    assert!(asking.on_resume(&window));
    run_a_pass(&mut asking, &window);
    assert!(asking.dev.trees > 0);
}

/// An overlay that reads the window and draws a word of its own over it.
#[derive(Default)]
struct Inspecting {
    heard: Vec<String>,
    findings: Option<usize>,
}

impl DevOverlay for Inspecting {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        let mut drawn = base.to_vec();
        drawn.push(renderer_core::DrawCommand::Text {
            text: "Overlay".into(),
            spans: None,
            rect: geometry_core::Rect::new(0.0, 20.0, 60.0, 16.0),
            style: Arc::new(renderer_core::TextStyle::new(
                12.0,
                renderer_core::Color::BLACK,
            )),
        });
        std::borrow::Cow::Owned(drawn)
    }

    fn wants_access(&self) -> bool {
        true
    }

    fn on_access(&mut self, nodes: &[platform_core::AccessNode]) {
        self.heard = nodes.iter().map(|n| n.name.clone()).collect();
    }

    fn on_violations(&mut self, violations: &[platform_core::AccessViolation]) {
        self.findings = Some(violations.len());
    }
}

#[test]
fn an_overlay_reads_the_apps_frame_with_what_the_checks_found_and_not_its_own() {
    crate::backend::init_default_text_metrics();
    let window = HeadlessWindow::new(200, 40);
    let mut handler = overlaid::<Inspecting>(Box::new(LocalApp(Labeled)));
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    run_a_pass(&mut handler, &window);

    assert!(
        handler.dev.heard.iter().any(|name| name == "Configured"),
        "{:?}",
        handler.dev.heard
    );
    assert!(
        !handler.dev.heard.iter().any(|name| name == "Overlay"),
        "the overlay inspects the app, not itself: {:?}",
        handler.dev.heard
    );
    assert!(
        handler.dev.findings.is_some(),
        "and is told what the checks found in the same frame"
    );
}

/// A 200x40 window whose app pins a bar 12 tall across the bottom of it, in a layer over its page.
struct BottomBar;

impl App for BottomBar {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let layer = ui_core::FixedLayer::new(
            layout_core::LayoutStyle::column().justify(layout_core::JustifyContent::END),
            || {
                let bar = ui_core::StyledContainer::new(
                    layout_core::LayoutStyle::new()
                        .width(layout_core::SizeDimension::Percent(1.0))
                        .height(12.0),
                    |_| renderer_core::RectStyle::default(),
                    vec![],
                )?;
                Ok(vec![ui_core::box_item(bar)])
            },
        )
        .expect("a layer builds");
        Box::new(
            ui_core::Container::new(
                layout_core::LayoutStyle::column(),
                vec![ui_core::box_item(layer)],
            )
            .expect("a page builds"),
        )
    }
}

/// An overlay that keeps what the app draws over its page.
#[derive(Default)]
struct Clearing {
    covered: Vec<geometry_core::Rect>,
}

impl DevOverlay for Clearing {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn wants_overlaid_boxes(&self) -> bool {
        true
    }

    fn on_overlaid_boxes(&mut self, boxes: &[geometry_core::Rect]) {
        self.covered = boxes.to_vec();
    }
}

#[test]
fn an_overlay_is_told_what_the_app_draws_over_its_page() {
    crate::backend::init_default_text_metrics();
    let window = HeadlessWindow::new(200, 40);
    let mut handler = overlaid::<Clearing>(Box::new(LocalApp(BottomBar)));
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    run_a_pass(&mut handler, &window);

    assert_eq!(
        handler.dev.covered,
        vec![geometry_core::Rect::new(0.0, 28.0, 200.0, 12.0)]
    );
}

thread_local! {
    static MOVES_ASKED: Cell<u32> = const { Cell::new(0) };
    static MOVES_ENDED: Cell<u32> = const { Cell::new(0) };
    static SHOWN_MAXIMIZED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// A 120x80 window drawing its own title bar: no decorations from the window system, and a 120x20 band along the top that moves the window, counting each move it asks for and each stroke that ends.
struct TitleBar;

impl App for TitleBar {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        crate::window::set_decorations(false);
        reactive_core::effect(|| {
            SHOWN_MAXIMIZED.with(|shown| shown.set(Some(crate::window::use_maximized())))
        });
        let band = ui_core::StyledContainer::new(
            layout_core::LayoutStyle::new().width(120.0).height(20.0),
            |_| renderer_core::RectStyle::default(),
            vec![],
        )
        .expect("a band builds")
        .on_drag(|_, _| {
            MOVES_ASKED.with(|asked| asked.set(asked.get() + 1));
            crate::window::drag();
        })
        .on_drag_end(|_, _| MOVES_ENDED.with(|ended| ended.set(ended.get() + 1)));
        let card = ui_core::StyledContainer::new(
            layout_core::LayoutStyle::new()
                .flex_column()
                .width(120.0)
                .height(80.0),
            |_| renderer_core::RectStyle::default(),
            vec![ui_core::box_item(band)],
        )
        .expect("a card builds");
        ui_core::box_item(card)
    }
}

fn title_bar_handler() -> AppHandler<HeadlessWindow, ()> {
    build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(TitleBar)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "title-bar-test".to_string(),
        SurfaceRenderer::builtin(),
    )
}

#[test]
fn a_tree_that_draws_its_own_title_bar_is_never_shown_with_the_systems() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = title_bar_handler();
    handler.new_events();
    assert!(handler.on_resume(&window));
    assert!(
        !window.is_decorated(),
        "the decorations are gone when the resume hands the window back to be shown"
    );
}

/// The window system keeps the release of a stroke it took over to move the window, so the runner ends the stroke itself: left running, the next move over the window would ask for another move with no button held.
#[test]
fn a_stroke_the_window_system_takes_over_ends_where_it_was_handed_over() {
    use platform_core::{PointerButton, PointerSource};

    MOVES_ASKED.with(|asked| asked.set(0));
    MOVES_ENDED.with(|ended| ended.set(0));
    let window = HeadlessWindow::new(120, 80);
    let mut handler = title_bar_handler();
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);

    handler.on_event(
        Event::PointerPressed {
            x: 60.0,
            y: 10.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        window.now(),
        &window,
    );
    assert_eq!(MOVES_ASKED.with(Cell::get), 1);
    assert_eq!(
        MOVES_ENDED.with(Cell::get),
        1,
        "the stroke ended with the handover"
    );
    assert!(
        !ui_core::pointer_buttons().any(),
        "and nothing is held any more"
    );

    handler.on_event(
        Event::PointerMoved {
            x: 70.0,
            y: 10.0,
            source: PointerSource::Mouse,
        },
        window.now(),
        &window,
    );
    assert_eq!(
        MOVES_ASKED.with(Cell::get),
        1,
        "a later move asks for nothing"
    );
}

#[test]
fn the_app_hears_whether_its_window_is_maximized_as_the_window_resizes() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = title_bar_handler();
    handler.new_events();
    assert!(handler.on_resume(&window));
    handler.about_to_wait();
    assert_eq!(SHOWN_MAXIMIZED.with(Cell::get), Some(false));

    window.set_maximized(true);
    window.resize(400, 300);
    handler.new_events();
    handler.on_event(
        Event::WindowResized {
            width: 400,
            height: 300,
        },
        window.now(),
        &window,
    );
    handler.about_to_wait();
    assert_eq!(SHOWN_MAXIMIZED.with(Cell::get), Some(true));
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
thread_local! {
    static PRESSES_HEARD: Cell<u32> = const { Cell::new(0) };
}

/// A tree whose press handler panics, as one that writes a signal its own effect still borrows does.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
struct BorrowsTwice(layout_core::NodeId);

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl ui_core::LayoutItem for BorrowsTwice {
    fn layout_node(&self) -> layout_core::NodeId {
        self.0
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl ui_tree::Component for BorrowsTwice {
    fn view(&self) -> ui_tree::RenderNode {
        ui_tree::RenderNode::group([])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        if matches!(event, Event::PointerPressed { .. }) {
            PRESSES_HEARD.with(|heard| heard.set(heard.get() + 1));
            panic!("RUNTIME is already borrowed");
        }
        EventResult::Ignored
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
struct Panicking;

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl App for Panicking {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(BorrowsTwice(leaf()))
    }
}

/// A tree that hears presses and does nothing else with them.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
struct Counting(layout_core::NodeId);

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl ui_core::LayoutItem for Counting {
    fn layout_node(&self) -> layout_core::NodeId {
        self.0
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl ui_tree::Component for Counting {
    fn view(&self) -> ui_tree::RenderNode {
        ui_tree::RenderNode::group([])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        if matches!(event, Event::PointerPressed { .. }) {
            PRESSES_HEARD.with(|heard| heard.set(heard.get() + 1));
        }
        EventResult::Ignored
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
struct Fixed;

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl App for Fixed {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(Counting(leaf()))
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
type AppHandle = crate::hot::Handle<crate::hot::guest::GuestApp>;

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_panicking(app: *mut AppHandle) -> crate::hot::CallOutcome {
    unsafe { crate::hot::guest::create(app, || Box::new(Panicking)) }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_fixed(app: *mut AppHandle) -> crate::hot::CallOutcome {
    unsafe { crate::hot::guest::create(app, || Box::new(Fixed)) }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_nothing(app: *mut AppHandle) -> crate::hot::CallOutcome {
    unsafe {
        crate::hot::guest::create(app, || panic!("the app's setup could not find its assets"))
    }
}

/// A build served by this process's own entries, through the same table, the same catch and the same bookkeeping a dylib's go through. What stays untested here is the second copy of std a real dylib carries.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
fn hot_build(create: crate::hot::CreateApp) -> Box<dyn AppRuntime> {
    extern "C" fn keep_services(
        _: crate::hot::HostServices<services_core::guest::UpperTable>,
    ) -> crate::hot::CallOutcome {
        crate::hot::CallOutcome::OK
    }
    let entries = crate::hot::HotEntries {
        lifecycle: platform_core::guest::Lifecycle::serving(keep_services),
        ..crate::hot::HotEntries::serving(create)
    };
    Box::new(crate::hot::HotApp::start(entries, None))
}

/// What the overlay was told about builds and panics.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[derive(Default)]
struct Reporting {
    build: ui_tree::BuildOutcome,
    app_stop: Option<platform_core::guest::GuestStop>,
    building: bool,
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl DevOverlay for Reporting {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn set_build_outcome(&mut self, outcome: ui_tree::BuildOutcome) {
        self.build = outcome;
        self.building = false;
    }

    fn set_building(&mut self) {
        self.building = true;
    }

    fn set_app_stop(&mut self, stop: Option<platform_core::guest::GuestStop>) {
        self.app_stop = stop;
    }
}

/// A handler running a build, wired to a `cargo telar dev` that is this test: what it sends the app, and what the app answers.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
fn hot_session(
    window: &HeadlessWindow,
) -> (
    AppHandler<HeadlessWindow, Reporting>,
    std::sync::mpsc::Sender<crate::hot::HotEvent>,
    std::sync::mpsc::Receiver<crate::hot::HotReply>,
) {
    let mut handler = overlaid::<Reporting>(hot_build(create_fixed));
    handler.new_events();
    assert!(handler.on_resume(window));
    handler.about_to_wait();
    let (events_tx, events) = std::sync::mpsc::channel();
    let (replies_tx, replies) = std::sync::mpsc::channel();
    handler.hot = Some(crate::hot::HotLink {
        events,
        replies: crate::hot::HotReplies::new(replies_tx),
    });
    (handler, events_tx, replies)
}

/// The window would otherwise keep showing the last build as if the edit had landed, and `cargo telar dev` would say it had.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_refused_reload_is_shown_and_answered_and_the_running_build_kept() {
    use crate::hot::{HotEvent, HotOutcome, HotReply};
    use ui_tree::BuildOutcome;
    let window = HeadlessWindow::new(120, 80);
    let (mut handler, events, replies) = hot_session(&window);
    handler.dev.build = BuildOutcome::Failed(crate::backend::BuildReport::from_text(
        "error: expected `;`",
    ));

    let library = "/nonexistent/libapp.so";
    events.send(HotEvent::Reload(library.into())).unwrap();
    assert!(!handler.poll_hot_reload(&window), "no new build to draw");
    let BuildOutcome::Refused(refusal) = handler.dev.build.clone() else {
        panic!(
            "the refusal replaces the failed build before it: {:?}",
            handler.dev.build
        );
    };
    assert!(
        refusal.starts_with("/nonexistent/libapp.so: "),
        "it names the library: {refusal}"
    );
    assert_eq!(
        replies.try_recv(),
        Ok(HotReply {
            library: library.to_owned(),
            outcome: HotOutcome::Refused(refusal),
        })
    );
    assert!(handler.tree.is_some(), "the running build keeps going");

    handler.take_build(hot_build(create_fixed), &window);
    assert_eq!(
        handler.dev.build,
        BuildOutcome::Loaded,
        "a build that loads clears it"
    );
}

/// A rebuild starting reaches the overlay before what it comes to does.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn the_overlay_hears_a_rebuild_start_and_then_what_it_came_to() {
    use crate::hot::HotEvent;
    let window = HeadlessWindow::new(120, 80);
    let (mut handler, events, _replies) = hot_session(&window);
    events.send(HotEvent::Building).unwrap();
    handler.poll_hot_reload(&window);
    assert!(handler.dev.building);

    events
        .send(HotEvent::BuildFailed(
            crate::backend::BuildReport::from_text("error"),
        ))
        .unwrap();
    handler.poll_hot_reload(&window);
    assert!(!handler.dev.building);
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_build_that_fails_after_a_refused_reload_is_the_only_outcome_shown() {
    use crate::hot::HotEvent;
    use ui_tree::BuildOutcome;
    let window = HeadlessWindow::new(120, 80);
    let (mut handler, events, _replies) = hot_session(&window);
    events
        .send(HotEvent::Reload("/nonexistent/libapp.so".into()))
        .unwrap();
    handler.poll_hot_reload(&window);
    assert!(matches!(handler.dev.build, BuildOutcome::Refused(_)));

    events
        .send(HotEvent::BuildFailed(
            crate::backend::BuildReport::from_text("error: expected `;`"),
        ))
        .unwrap();
    handler.poll_hot_reload(&window);
    assert_eq!(
        handler.dev.build,
        BuildOutcome::Failed(crate::backend::BuildReport::from_text(
            "error: expected `;`"
        ))
    );
}

/// The library loaded, so it is not refused, but nothing of it runs, so it is not loaded either.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_reload_whose_app_panics_as_it_starts_is_answered_as_panicked_and_shown() {
    use crate::hot::{HotOutcome, HotReply};
    let window = HeadlessWindow::new(120, 80);
    let (mut handler, _events, replies) = hot_session(&window);
    let library = std::path::Path::new("/t/libapp.so");

    assert!(
        handler.reload(library, Ok(hot_build(create_nothing)), &window),
        "the frame showing the panic is the reload's own"
    );
    let report = handler
        .dev
        .app_stop
        .clone()
        .expect("the overlay is told the app panicked")
        .to_string();
    assert!(
        report.contains("the app's setup could not find its assets"),
        "{report}"
    );
    assert_eq!(
        replies.try_recv(),
        Ok(HotReply {
            library: "/t/libapp.so".to_owned(),
            outcome: HotOutcome::Panicked(report),
        })
    );

    assert!(handler.reload(library, Ok(hot_build(create_fixed)), &window));
    assert_eq!(
        replies.try_recv().map(|reply| reply.outcome),
        Ok(HotOutcome::Loaded)
    );
    assert_eq!(handler.dev.app_stop, None, "the next build clears it");
}

/// A panic in the app's event handler used to unwind out of the dylib into the host, whose copy of std can only abort on it: the window closed and the session with it. Now the window stays, says what panicked and where, runs nothing more of that build, and the next build takes over.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_panic_in_the_app_is_shown_and_the_next_build_takes_over() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<Reporting>(hot_build(create_panicking));
    handler.new_events();
    assert!(handler.on_resume(&window));
    handler.about_to_wait();
    assert_eq!(
        handler.dev.app_stop, None,
        "precondition: a build that runs"
    );

    handler.new_events();
    handler.on_event(press_at(10.0, 10.0), window.now(), &window);
    assert_eq!(PRESSES_HEARD.with(Cell::get), 1);
    handler.about_to_wait();
    let report = handler
        .dev
        .app_stop
        .clone()
        .expect("the overlay is told the app panicked")
        .to_string();
    assert!(report.contains("RUNTIME is already borrowed"), "{report}");
    assert!(
        report.contains(&format!("panicked at {}:", file!())),
        "the report says where: {report}"
    );
    assert!(handler.tree.is_none(), "the tree that panicked is let go");

    handler.new_events();
    handler.on_event(press_at(10.0, 10.0), window.now(), &window);
    handler.on_redraw(&window);
    handler.about_to_wait();
    assert_eq!(
        PRESSES_HEARD.with(Cell::get),
        1,
        "nothing more of the build that panicked runs"
    );

    handler.dev.build = ui_tree::BuildOutcome::Failed(crate::backend::BuildReport::from_text(
        "error: expected `;`",
    ));
    handler.new_events();
    handler.take_build(hot_build(create_fixed), &window);
    handler.about_to_wait();
    assert_eq!(handler.dev.app_stop, None, "a build that loads clears it");
    assert_eq!(handler.dev.build, ui_tree::BuildOutcome::Loaded);
    handler.new_events();
    handler.on_event(press_at(10.0, 10.0), window.now(), &window);
    assert_eq!(
        PRESSES_HEARD.with(Cell::get),
        2,
        "the new build hears the press"
    );
}

/// A build whose setup panics leaves no app to run, but the window it would have drawn in is the one the next build draws in.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_build_that_panics_as_it_starts_keeps_the_window_for_the_next() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = overlaid::<Reporting>(hot_build(create_nothing));
    assert!(handler.app.window_config().is_none());
    handler.new_events();
    assert!(handler.on_resume(&window));
    handler.on_redraw(&window);
    handler.about_to_wait();
    let report = handler
        .dev
        .app_stop
        .clone()
        .expect("the overlay is told the app panicked")
        .to_string();
    assert!(
        report.contains("the app's setup could not find its assets"),
        "{report}"
    );

    handler.new_events();
    handler.take_build(hot_build(create_fixed), &window);
    handler.about_to_wait();
    assert_eq!(handler.dev.app_stop, None);
    assert!(handler.tree.is_some(), "the next build mounts its tree");
}

/// A window with one field, focused as it is built.
struct OneField;

impl App for OneField {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let field = ui_core::Input::new(
            reactive_core::signal(String::from("ab")),
            ui_core::Lines::One,
            layout_core::LayoutStyle::new().width(100.0).height(20.0),
            || renderer_core::TextStyle::new(14.0, renderer_core::Color::BLACK),
        )
        .expect("a field builds")
        .focus_when_built();
        ui_core::box_item(field)
    }
}

/// **The window hears about the field once a frame has drawn it.** An input method composes into a window only while the window has been told a field takes text, and its candidates open where that field's caret was drawn; a field letting the keyboard go takes the input method away with it.
#[test]
fn the_window_is_told_where_the_focused_field_has_its_caret() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(OneField)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "text-input-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    let input = window.ime_target().expect("the focused field was reported");
    assert!(input.caret.x > 0.0 && input.caret.height > 0.0, "{input:?}");
    assert!(!input.secret);

    ui_core::focus::clear();
    run_a_pass(&mut handler, &window);
    assert_eq!(window.ime_target(), None, "no field takes text any more");
}

fn a_tap(x: f64, y: f64) -> [Event; 2] {
    let button = platform_core::PointerButton::Primary;
    let source = platform_core::PointerSource::Touch { id: 1 };
    [
        Event::PointerPressed {
            x,
            y,
            button,
            source: source.clone(),
            count: None,
        },
        Event::PointerReleased {
            x,
            y,
            button,
            source,
            delivery: platform_core::Delivery::Direct,
        },
    ]
}

/// **A keyboard the person put away stays away until they tap the field again.** The caret moves and frames go on being drawn while the field still takes text, and neither is the person asking for the keyboard back.
#[test]
fn a_keyboard_put_away_comes_back_only_as_the_field_is_tapped() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(OneField)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "text-input-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    assert!(
        window.is_keyboard_raised(),
        "a field that takes the keyboard raises it"
    );

    window.put_keyboard_away();
    let caret = window.ime_target().expect("a field takes text").caret;
    handler.on_event(
        Event::KeyPressed(KeyPress::typed(platform_core::Key::Named(
            platform_core::NamedKey::ArrowLeft,
        ))),
        window.now(),
        &window,
    );
    run_a_pass(&mut handler, &window);
    assert_ne!(
        window.ime_target().expect("it still takes text").caret,
        caret,
        "precondition: the caret moved"
    );
    assert!(
        !window.is_keyboard_raised(),
        "a caret that moved asks for nothing"
    );

    for event in a_tap(10.0, 10.0) {
        handler.on_event(event, window.now(), &window);
    }
    run_a_pass(&mut handler, &window);
    assert!(
        window.is_keyboard_raised(),
        "a tap on the field asks for it"
    );
}

/// A field in the middle of a box that frames it, over the caption that names it, both handing their taps to the field.
struct FramedField;

impl App for FramedField {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let field = ui_core::Input::new(
            reactive_core::signal(String::from("ab")),
            ui_core::Lines::One,
            layout_core::LayoutStyle::new().width(40.0).height(20.0),
            || renderer_core::TextStyle::new(14.0, renderer_core::Color::BLACK),
        )
        .expect("a field builds")
        .focus_when_built();
        let id = field.focus_id();
        let boxed = |style, held| {
            ui_core::StyledContainer::new(style, |_| renderer_core::RectStyle::default(), held)
                .expect("a box builds")
        };
        let frame = boxed(
            layout_core::LayoutStyle::new().width(100.0).pad_left(30.0),
            vec![ui_core::box_item(field)],
        )
        .presses(move || Some(id));
        let caption = boxed(
            layout_core::LayoutStyle::new().width(100.0).height(20.0),
            Vec::new(),
        )
        .focuses(move || Some(id));
        ui_core::box_item(boxed(
            layout_core::LayoutStyle::new().flex_column(),
            vec![ui_core::box_item(frame), ui_core::box_item(caption)],
        ))
    }
}

/// What surrounds a field answers a tap as the field does: its frame, where an icon stands beside the text, and the caption that names it.
#[test]
fn a_keyboard_put_away_comes_back_as_the_frame_or_the_caption_of_the_field_is_tapped() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(FramedField)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "text-input-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);

    for (place, x, y) in [
        ("before the text", 10.0, 10.0),
        ("past the text", 90.0, 10.0),
        ("the caption", 10.0, 30.0),
    ] {
        window.put_keyboard_away();
        for event in a_tap(x, y) {
            handler.on_event(event, window.now(), &window);
        }
        run_a_pass(&mut handler, &window);
        assert!(window.ime_target().is_some(), "{place}: the field keeps it");
        assert!(window.is_keyboard_raised(), "{place}: a tap asks for it");
    }
}

/// A field that goes with its tree takes the input method with it, even when the next tree focuses one the window would hear about in the same words: a composition never carries from one tree into the next, as across a hot reload.
#[test]
fn a_tree_that_goes_takes_the_input_method_from_its_field() {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(OneField)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "text-input-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    assert!(
        window.ime_target().is_some(),
        "precondition: a field takes text"
    );

    handler.remount(&window);
    assert_eq!(window.ime_target(), None, "told as the tree goes");
    run_a_pass(&mut handler, &window);
    assert!(
        window.ime_target().is_some(),
        "and told of the next tree's field once a frame draws it"
    );
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
thread_local! {
    static UNLOAD_JOURNAL: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
fn note(event: &'static str) {
    UNLOAD_JOURNAL.with(|journal| journal.borrow_mut().push(event));
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
fn unload_journal() -> Vec<&'static str> {
    UNLOAD_JOURNAL.with(|journal| journal.borrow().clone())
}

/// An app that notes when it is dropped: for a hot-reloaded one, the moment its library is unmapped.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
struct Unloading(LocalApp<Unchanging>);

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl AppRuntime for Unloading {
    fn mount(&mut self) -> Box<dyn crate::tree::UiTree> {
        self.0.mount()
    }

    fn clear_color(&self) -> Option<renderer_core::Color> {
        self.0.clear_color()
    }

    fn window_config(&self) -> Option<platform_core::WindowConfig> {
        self.0.window_config()
    }

    fn on_frame(&mut self, ctx: &mut platform_core::AppContext) {
        self.0.on_frame(ctx)
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl Drop for Unloading {
    fn drop(&mut self) {
        note("app unloaded");
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[derive(Default)]
struct Forgetting;

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl DevOverlay for Forgetting {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn forget_frames(&mut self) {
        note("overlay forgot");
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
struct ForgettingHost(crate::runner::host::BuiltinHost<HeadlessWindow>);

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
impl RendererHost<HeadlessWindow> for ForgettingHost {
    fn start(&mut self, window: &HeadlessWindow, req: &RendererRequest<'_>) -> RendererStart {
        self.0.start(window, req)
    }

    fn text_metrics(&self) -> Option<Arc<dyn renderer_core::TextMetrics>> {
        Some(Arc::new(renderer_text::ShaperMetrics))
    }

    fn render_thread(&self) -> Option<&RenderThread> {
        self.0.render_thread()
    }

    fn forget_frames(&mut self) {
        self.0.forget_frames();
        note("renderer forgot");
    }

    fn suspend(&mut self) {
        self.0.suspend();
    }

    fn retire(&mut self) {
        self.0.retire();
    }

    fn build_offscreen(
        &mut self,
        window: &HeadlessWindow,
        req: &RendererRequest<'_>,
    ) -> Option<Box<dyn RenderBackend>> {
        self.0.build_offscreen(window, req)
    }
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
fn unloading_handler(window: &HeadlessWindow) -> AppHandler<HeadlessWindow, Forgetting> {
    let mut handler = build_app_handler::<HeadlessWindow, Forgetting>(
        Box::new(Unloading(LocalApp(Unchanging))),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "unload-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.renderer_host = Box::new(ForgettingHost(crate::runner::host::BuiltinHost::new()));
    handler.new_events();
    assert!(handler.on_resume(window));
    handler.on_redraw(window);
    handler
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
fn forgot_before_unloading(journal: &[&str]) -> bool {
    let at = |event: &str| journal.iter().position(|noted| *noted == event);
    let unloaded = at("app unloaded").expect("the app is unloaded");
    at("renderer forgot").is_some_and(|forgot| forgot < unloaded)
        && at("overlay forgot").is_some_and(|forgot| forgot < unloaded)
}

/// A command can point into the image of the library that built it, so a renderer still holding a frame when that library is unmapped crashes the process as it lets go.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_reload_forgets_every_frame_before_the_outgoing_app_is_unloaded() {
    let window = HeadlessWindow::new(40, 40);
    let mut handler = unloading_handler(&window);
    handler.swap_app(Box::new(LocalApp(Unchanging)), &window);
    assert!(
        forgot_before_unloading(&unload_journal()),
        "{:?}",
        unload_journal()
    );
}

#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn closing_forgets_every_frame_before_the_app_is_unloaded() {
    let window = HeadlessWindow::new(40, 40);
    drop(unloading_handler(&window));
    assert!(
        forgot_before_unloading(&unload_journal()),
        "{:?}",
        unload_journal()
    );
}

struct DeadThreadHost {
    thread: Option<RenderThread>,
    started: Rc<Cell<u32>>,
    retired: Rc<Cell<u32>>,
}

impl RendererHost<HeadlessWindow> for DeadThreadHost {
    fn start(&mut self, _window: &HeadlessWindow, _req: &RendererRequest<'_>) -> RendererStart {
        self.started.set(self.started.get() + 1);
        RendererStart::Started {
            keepalive: false,
            label: "test",
        }
    }

    fn text_metrics(&self) -> Option<Arc<dyn renderer_core::TextMetrics>> {
        Some(Arc::new(renderer_text::ShaperMetrics))
    }

    fn render_thread(&self) -> Option<&RenderThread> {
        self.thread.as_ref()
    }

    fn suspend(&mut self) {}

    fn retire(&mut self) {
        self.retired.set(self.retired.get() + 1);
        self.thread = None;
    }
}

#[test]
fn a_render_thread_that_died_is_rebuilt_instead_of_leaving_the_window_frozen() {
    let started = Rc::new(Cell::new(0));
    let retired = Rc::new(Cell::new(0));
    let mut handler = handler();
    handler.renderer_host = dead_host(&started, &retired);
    let window = HeadlessWindow::new(120, 80);
    handler.tree = Some(handler.app.mount());

    run_a_pass(&mut handler, &window);

    assert_eq!(retired.get(), 1, "the dead thread is retired");
    assert_eq!(started.get(), 1, "a fresh renderer is started");
    assert!(
        handler.pacer.presentation_owed,
        "the frame it never drew is owed to the new renderer"
    );
}

fn dead_host(started: &Rc<Cell<u32>>, retired: &Rc<Cell<u32>>) -> Box<DeadThreadHost> {
    let (thread, end) = frame_queue(None);
    drop(end);
    Box::new(DeadThreadHost {
        thread: Some(thread),
        started: Rc::clone(started),
        retired: Rc::clone(retired),
    })
}

fn lose_the_thread(
    handler: &mut AppHandler<HeadlessWindow, ()>,
    window: &HeadlessWindow,
    started: &Rc<Cell<u32>>,
    retired: &Rc<Cell<u32>>,
) {
    handler.renderer_host = dead_host(started, retired);
    run_a_pass(handler, window);
}

fn handler_on(backend: RendererChoice) -> AppHandler<HeadlessWindow, ()> {
    let mut handler = handler();
    handler.backend = backend;
    crate::user_preferences::store_backend(backend);
    handler.tree = Some(handler.app.mount());
    handler
}

#[test]
fn a_thread_that_keeps_dying_is_replaced_by_software_and_then_given_up_on() {
    OwnProcess::new(
        module_path!(),
        "a_thread_that_keeps_dying_is_replaced_by_software_and_then_given_up_on",
    )
    .run(|| {
        let window = HeadlessWindow::new(120, 80);
        let started = Rc::new(Cell::new(0));
        let retired = Rc::new(Cell::new(0));
        let mut handler = handler_on(RendererChoice::Hardware);

        for _ in 0..3 {
            lose_the_thread(&mut handler, &window, &started, &retired);
        }
        assert_eq!(
            started.get(),
            3,
            "the first three losses restart as configured"
        );
        assert!(matches!(handler.backend, RendererChoice::Hardware));

        lose_the_thread(&mut handler, &window, &started, &retired);
        assert_eq!(started.get(), 4);
        assert!(
            matches!(handler.backend, RendererChoice::Software),
            "the fourth loss in a row restarts on software"
        );

        for _ in 0..3 {
            lose_the_thread(&mut handler, &window, &started, &retired);
        }
        assert_eq!(started.get(), 7, "software gets its own three restarts");

        lose_the_thread(&mut handler, &window, &started, &retired);
        assert_eq!(
            started.get(),
            7,
            "software failing again stops the restarts"
        );
        assert!(handler.recovery.abandoned());
        assert_eq!(
            handler.frame_is_due(web_time::Instant::now()),
            None,
            "an abandoned window stops submitting frames"
        );
    });
}

#[test]
fn software_that_dies_from_the_start_is_given_up_on_without_a_switch() {
    OwnProcess::new(
        module_path!(),
        "software_that_dies_from_the_start_is_given_up_on_without_a_switch",
    )
    .run(|| {
        let window = HeadlessWindow::new(120, 80);
        let started = Rc::new(Cell::new(0));
        let retired = Rc::new(Cell::new(0));
        let mut handler = handler_on(RendererChoice::Software);

        for _ in 0..4 {
            lose_the_thread(&mut handler, &window, &started, &retired);
        }
        assert_eq!(started.get(), 3);
        assert!(handler.recovery.abandoned());
    });
}

#[test]
fn a_thread_that_survives_two_frames_resets_the_count() {
    OwnProcess::new(
        module_path!(),
        "a_thread_that_survives_two_frames_resets_the_count",
    )
    .run(|| {
        let window = HeadlessWindow::new(120, 80);
        let started = Rc::new(Cell::new(0));
        let retired = Rc::new(Cell::new(0));
        let mut handler = handler_on(RendererChoice::Hardware);

        for _ in 0..3 {
            lose_the_thread(&mut handler, &window, &started, &retired);
        }
        handler.recovery.frame_accepted();
        handler.recovery.frame_accepted();

        for _ in 0..3 {
            lose_the_thread(&mut handler, &window, &started, &retired);
        }
        assert!(
            matches!(handler.backend, RendererChoice::Hardware),
            "a healthy stretch in between keeps the configured backend"
        );
        assert!(!handler.recovery.software_forced());
    });
}

#[test]
fn one_accepted_frame_before_the_thread_dies_again_does_not_reset_the_count() {
    OwnProcess::new(
        module_path!(),
        "one_accepted_frame_before_the_thread_dies_again_does_not_reset_the_count",
    )
    .run(|| {
        let window = HeadlessWindow::new(120, 80);
        let started = Rc::new(Cell::new(0));
        let retired = Rc::new(Cell::new(0));
        let mut handler = handler_on(RendererChoice::Hardware);

        for _ in 0..3 {
            lose_the_thread(&mut handler, &window, &started, &retired);
            handler.recovery.frame_accepted();
        }
        lose_the_thread(&mut handler, &window, &started, &retired);
        assert!(handler.recovery.software_forced());
    });
}

#[test]
fn choosing_a_backend_by_hand_gives_it_a_fresh_set_of_restarts() {
    OwnProcess::new(
        module_path!(),
        "choosing_a_backend_by_hand_gives_it_a_fresh_set_of_restarts",
    )
    .run(|| {
        let window = HeadlessWindow::new(120, 80);
        let started = Rc::new(Cell::new(0));
        let retired = Rc::new(Cell::new(0));
        let mut handler = handler_on(RendererChoice::Hardware);

        for _ in 0..4 {
            lose_the_thread(&mut handler, &window, &started, &retired);
        }
        assert!(handler.recovery.software_forced());
        for _ in 0..4 {
            lose_the_thread(&mut handler, &window, &started, &retired);
        }
        assert!(handler.recovery.abandoned());

        handler.renderer_host = dead_host(&started, &retired);
        crate::user_preferences::store_backend(RendererChoice::Software);
        handler.apply_dev_action(DevAction::ToggleBackend, &window);

        assert!(!handler.recovery.abandoned());
        assert!(!handler.recovery.software_forced());
        assert!(
            matches!(handler.backend, RendererChoice::Hardware),
            "the choice is honored rather than kept on the forced software"
        );
        assert!(handler.frame_is_due(web_time::Instant::now()).is_some());
    });
}

/// Notes the settings an installed renderer is built with, and builds one that records its frames.
struct SettingsSeen {
    seen: Rc<Cell<Option<renderer_core::DebugSettings>>>,
    renderer: renderer_record::RecordingFactory,
}

impl renderer_core::RendererFactory<HeadlessWindow> for SettingsSeen {
    fn build(
        &self,
        window: &HeadlessWindow,
        build: renderer_core::RendererBuild<'_>,
    ) -> Result<renderer_core::BuiltRenderer, renderer_core::RendererError> {
        self.seen.set(Some(build.debug));
        self.renderer.build(window, build)
    }

    fn text_metrics(&self) -> Arc<dyn renderer_core::TextMetrics> {
        renderer_core::RendererFactory::<HeadlessWindow>::text_metrics(&self.renderer)
    }
}

#[test]
fn a_renderer_is_built_with_the_debug_settings_its_surface_was_started_with() {
    let settings = renderer_core::DebugSettings {
        perf: false,
        damage_tracking: false,
        scroll_blit: false,
    };
    let seen = Rc::new(Cell::new(None));
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Unchanging)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        settings,
        "debug-settings-test".to_string(),
        SurfaceRenderer::installed(SettingsSeen {
            seen: Rc::clone(&seen),
            renderer: renderer_record::RecordingFactory::new(
                renderer_record::Recording::new(),
                Arc::new(renderer_text::ShaperMetrics),
            ),
        }),
    );
    resume(&mut handler, &HeadlessWindow::new(120, 80));
    assert_eq!(seen.get(), Some(settings));
}

/// A window on screen, which the runner starts a renderer for rather than rasterizing offscreen.
#[derive(Clone, Default)]
struct OnScreen {
    redraws: Rc<Cell<u32>>,
}

impl platform_core::Window for OnScreen {
    fn width(&self) -> u32 {
        120
    }

    fn height(&self) -> u32 {
        80
    }

    fn request_redraw(&self) {
        self.redraws.set(self.redraws.get() + 1);
    }

    fn now(&self) -> web_time::Instant {
        web_time::Instant::now()
    }

    fn wall_now(&self) -> web_time::SystemTime {
        web_time::SystemTime::now()
    }
}

/// An application drawing on a window on screen, with a renderer that records its frames.
fn on_screen(app: impl App) -> AppHandler<OnScreen, ()> {
    build_app_handler::<OnScreen, ()>(
        Box::new(LocalApp(app)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "on-screen-test".to_string(),
        SurfaceRenderer::installed(renderer_record::RecordingFactory::new(
            renderer_record::Recording::new(),
            Arc::new(renderer_text::ShaperMetrics),
        )),
    )
}

/// An app that writes what its tree reads as the tree goes away.
struct WritesAsItGoes;

impl App for WritesAsItGoes {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        let gone = reactive_core::signal(false);
        reactive_core::effect(move || {
            gone.get();
        });
        reactive_core::on_cleanup(move || gone.set(true));
        Box::new(SurfaceWitness(leaf()))
    }
}

/// A window system answers no request for a window that has closed, and one of them ends the process over it.
#[test]
fn a_tree_that_writes_as_it_goes_asks_its_closed_window_for_no_frame() {
    let mut handler = on_screen(WritesAsItGoes);
    let window = OnScreen::default();
    assert!(handler.on_resume(&window));
    let asked = window.redraws.get();

    drop(handler);

    assert_eq!(window.redraws.get(), asked);
}

/// The switch is made by the next frame, which an idle app would not draw until its keepalive.
#[test]
fn switching_the_renderer_asks_for_the_frame_that_switches_it() {
    OwnProcess::new(
        module_path!(),
        "switching_the_renderer_asks_for_the_frame_that_switches_it",
    )
    .run(|| {
        let mut handler = on_screen(WritesAsItGoes);
        let window = OnScreen::default();
        assert!(handler.on_resume(&window));
        for stored in [RendererChoice::Hardware, RendererChoice::Software] {
            crate::user_preferences::store_backend(stored);
            let asked = window.redraws.get();
            handler.apply_dev_action(DevAction::ToggleBackend, &window);
            assert!(window.redraws.get() > asked, "away from {stored:?}");
        }
    });
}

/// An overlay that builds a surface of its own with a label on it as soon as it hears which renderer is up, as the dev overlay builds its stats corner.
#[derive(Default)]
struct Labeling {
    canvas: Option<ui_core::SurfaceCanvas>,
}

impl DevOverlay for Labeling {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn set_renderer_info(&mut self, info: &str, _can_switch: bool) {
        let info = info.to_owned();
        let canvas =
            ui_core::SurfaceCanvas::new(geometry_core::Size::new(120.0, 80.0), move || {
                let label = ui_core::Text::new(
                    move || info.clone(),
                    layout_core::LayoutStyle::new(),
                    || renderer_core::TextStyle::new(12.0, renderer_core::Color::BLACK),
                )?;
                Ok(ui_core::box_item(label))
            })
            .expect("the overlay's surface builds");
        self.canvas = Some(canvas);
    }
}

/// A renderer started in place, as the software one is, tells the dev overlay it is up before the app's tree is built, and the overlay builds its own surface right then. That surface measures its text with the measurer of the surface it is built in, so the window's has to be open by then: the software backend panicked at startup where the hardware one, built in the background, did not.
#[test]
fn an_overlay_built_as_the_renderer_starts_measures_its_text() {
    let mut handler = build_app_handler::<OnScreen, Labeling>(
        Box::new(LocalApp(Unchanging)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "overlay-metrics-test".to_string(),
        SurfaceRenderer::installed(renderer_record::RecordingFactory::new(
            renderer_record::Recording::new(),
            Arc::new(renderer_text::ShaperMetrics),
        )),
    );
    handler.new_events();
    assert!(handler.on_resume(&OnScreen::default()));

    let canvas = handler
        .dev
        .canvas
        .as_ref()
        .expect("the overlay heard the renderer start");
    assert!(
        canvas
            .frame_commands()
            .iter()
            .any(|command| matches!(command, renderer_core::DrawCommand::Text { text, .. } if &**text == "installed renderer")),
        "the overlay's surface draws its label"
    );
    handler.on_suspend();
}

/// An overlay that notes what it is told of the surface it would build its own on.
#[derive(Default)]
struct Standing(Option<platform_core::SurfaceConventions>);

impl DevOverlay for Standing {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn set_renderer_info(&mut self, _info: &str, _can_switch: bool) {
        self.0 = Some(ui_core::surface_conventions());
    }
}

/// On a page its boxes are elements the browser lays out, and in a terminal they take whole cells, only where its surface knows it stands there.
#[test]
fn an_overlay_built_as_the_renderer_starts_knows_what_its_surface_is() {
    let mut handler = build_app_handler::<OnScreen, Standing>(
        Box::new(LocalApp(Unchanging)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "overlay-conventions-test".to_string(),
        SurfaceRenderer::installed(renderer_record::RecordingFactory::new(
            renderer_record::Recording::new(),
            Arc::new(renderer_text::ShaperMetrics),
        )),
    );
    handler.conventions = platform_core::SurfaceConventions::default().as_document();
    handler.new_events();
    assert!(handler.on_resume(&OnScreen::default()));
    assert_eq!(handler.dev.0, Some(handler.conventions));
    handler.on_suspend();
}

/// An overlay that notes the boxes it hears focus move to.
#[derive(Default)]
struct Hearing(Vec<platform_core::ElementId>);

impl DevOverlay for Hearing {
    fn on_frame<'a>(
        &mut self,
        base: &'a [renderer_core::DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> std::borrow::Cow<'a, [renderer_core::DrawCommand]> {
        std::borrow::Cow::Borrowed(base)
    }

    fn on_event(&mut self, event: &Event) -> ui_tree::OverlayResponse {
        if let Event::BoxFocused { box_id } = event {
            self.0.push(*box_id);
        }
        ui_tree::OverlayResponse::IGNORED
    }
}

/// A document has one focus for the app and what is drawn over it, so an overlay that held the keyboard has to hear the app has it back.
#[test]
fn an_overlay_hears_a_document_move_focus_to_the_app_s_own_boxes() {
    let mut handler = build_app_handler::<OnScreen, Hearing>(
        Box::new(LocalApp(Unchanging)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "overlay-focus-test".to_string(),
        SurfaceRenderer::installed(renderer_record::RecordingFactory::new(
            renderer_record::Recording::new(),
            Arc::new(renderer_text::ShaperMetrics),
        )),
    );
    handler.new_events();
    let window = OnScreen::default();
    assert!(handler.on_resume(&window));
    let box_id = platform_core::ElementId(1);
    handler.on_event(
        Event::BoxFocused { box_id },
        web_time::Instant::now(),
        &window,
    );
    assert_eq!(handler.dev.0, [box_id]);
    handler.on_suspend();
}

/// A run in a headless window shows the dates one with no window does.
#[test]
fn a_headless_run_starts_at_the_date_an_undriven_clock_stands_at() {
    let clock = platform_headless::HeadlessClock::new();
    assert_eq!(clock.wall_now(), reactive_core::scripted_date());
    clock.advance(std::time::Duration::from_secs(1));
    assert_eq!(
        clock.wall_now(),
        reactive_core::scripted_date() + std::time::Duration::from_secs(1)
    );
}

#[derive(Clone, PartialEq)]
struct SaveAll;

impl ui_core::DeclaredCommand for SaveAll {
    fn name(&self) -> std::borrow::Cow<'static, str> {
        "test.save_all".into()
    }

    fn label(&self) -> String {
        "Save all".to_string()
    }

    fn keys(&self) -> Vec<platform_core::KeySequence> {
        vec!["Ctrl+K S".parse().expect("a sequence")]
    }
}

/// A window whose one command runs on `Ctrl+K S`.
struct Sequenced;

impl App for Sequenced {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let saves = ui_core::commands_from(
            ui_core::CommandScope::Surface,
            || vec![SaveAll],
            |_: SaveAll| {},
        );
        let page = ui_core::StyledContainer::new(
            layout_core::LayoutStyle::new().width(120.0).height(80.0),
            |_| renderer_core::RectStyle::default(),
            vec![],
        )
        .expect("a page builds")
        .commands(saves);
        Box::new(page)
    }
}

#[test]
fn a_host_keeps_no_key_of_a_sequence_a_press_of_the_pointer_ended() {
    use platform_core::{
        ChordModifiers, ConsumedKeys, KeyPress, ModifiersState, PointerButton, PointerSource,
    };

    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Sequenced)),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "sequence-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    let window = HeadlessWindow::new(120, 80);
    handler.new_events();
    assert!(handler.on_resume(&window));
    run_a_pass(&mut handler, &window);
    let first = ConsumedKeys::character('k').chord(ChordModifiers::CTRL);
    assert_eq!(handler.consumed_keys.commands, first);

    let ctrl = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    let start = KeyPress::typed(platform_core::Key::Char('k')).with_modifiers(ctrl);
    handler.on_event(Event::KeyPressed(start), window.now(), &window);
    run_a_pass(&mut handler, &window);
    let next = ConsumedKeys::character('s') | ConsumedKeys::SPACE;
    assert!(handler.consumed_keys.commands.contains(next));

    let press = Event::PointerPressed {
        x: 100.0,
        y: 60.0,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    };
    handler.on_event(press, window.now(), &window);
    assert_eq!(handler.consumed_keys.commands, first);
}
