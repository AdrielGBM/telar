//! The winit runners: one window, and the multi-surface one that shares a UI thread between several.

use std::collections::HashMap;
use std::sync::Arc;

use platform_core::{
    AppAttention, AppId, Connection, Event, EventHandler, FullscreenMode, KeyPairing,
    MultiSurfacePlatform, Platform, PlatformError, PointerHover, SurfaceId, SystemPreferences,
    Termination, Window, WindowConfig, WindowPosition,
};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Fullscreen, WindowAttributes, WindowId, WindowLevel};

use platform_winit::{DragSeat, SurfaceIntent, TouchDrag, WinitWindow, map_window_event};

use crate::attention::AttentionTracker;
use crate::system_preferences::PreferencesTracker;

/// What a desktop window is told about its pointer before it first resumes: winit names no device behind the pointer, and a desktop is pointed at with a mouse or a trackpad.
const DESKTOP_POINTER_HOVER: Event = Event::PointerHoverChanged {
    hover: PointerHover::Available,
};

/// What a desktop window is told before it first resumes, once it was told the preferences.
fn first_reports(attention: AppAttention, connection: Connection) -> [Event; 3] {
    [
        DESKTOP_POINTER_HOVER,
        Event::AppAttentionChanged { attention },
        Event::ConnectionChanged { connection },
    ]
}

// Winit user-event payloads injected from background threads (via EventLoopProxy) to wake the loop.
enum UserEvent {
    // Routed through the loop rather than answered where it arrives: AccessKit calls its handlers on a platform thread, and the UI that has to answer is `!Send`.
    #[cfg(feature = "a11y")]
    Accessibility(accesskit_winit::Event),
    #[cfg(all(target_os = "linux", feature = "system-theme"))]
    Appearance(crate::system_preferences::appearance::AppearanceSetting),
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    RereadPreferences,
    Connection(Connection),
    // The system asked the process to end.
    End,
    // Redraw every live surface so each one's `on_frame` runs and drains its channels, wherever the waking app's content currently lives.
    Wake,
}

#[cfg(feature = "a11y")]
impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        UserEvent::Accessibility(event)
    }
}

/// The single-window desktop backend.
pub struct WinitPlatform {
    event_loop: EventLoop<UserEvent>,
    termination: Termination,
}

impl WinitPlatform {
    /// Builds the event loop and installs the waker that lets other threads wake it; fails when the OS offers no event loop, such as with no display server.
    pub fn try_new() -> Result<Self, PlatformError> {
        let event_loop = EventLoop::<UserEvent>::with_user_event()
            .build()
            .map_err(|e| PlatformError(e.to_string()))?;
        // Installed with the loop, not when it runs, because a hot host hands the waker to the app it loads before the loop starts; it goes through a proxy rather than a window, so caching it cannot pin a window open, and wakeups reach every surface wherever the app's content now lives.
        let wake_proxy = event_loop.create_proxy();
        platform_core::set_loop_waker(std::sync::Arc::new(move || {
            let _ = wake_proxy.send_event(UserEvent::Wake);
        }));
        Ok(Self {
            event_loop,
            termination: Termination::default(),
        })
    }

    /// The platform with `termination` answering when the process is asked to end from outside.
    pub fn with_termination(self, termination: Termination) -> Self {
        Self {
            termination,
            ..self
        }
    }
}

struct WinitRunner<H: EventHandler<WinitWindow>> {
    handler: H,
    window: Option<WinitWindow>,
    // Connected at the first resume, the earliest the loop can be asked for its display.
    seat: Option<DragSeat>,
    wake: Arc<dyn Fn() + Send + Sync>,
    config: WindowConfig,
    cursor_position: (f64, f64),
    scale_factor: f64,
    modifiers: platform_core::ModifiersState,
    touch: TouchDrag,
    keys: KeyPairing<PhysicalKey>,
    // True only on `WaitUntil` timer expiry, so keepalive redraws do not fire on every event-queue drain.
    timer_has_fired: bool,
    preferences: PreferencesTracker,
    attention: AttentionTracker<WindowId>,
    connection: Connection,
    // Built at resume, before the window is shown, which the adapter requires. The tree behind it is assembled only while an assistive technology is attached.
    #[cfg(feature = "a11y")]
    a11y: Option<accesskit_winit::Adapter>,
    #[cfg(feature = "a11y")]
    a11y_proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    // The nodes last published, so a request naming one can be mapped back to the control it means.
    #[cfg(feature = "a11y")]
    a11y_tree: platform_accesskit::PublishedTree,
}

#[cfg(feature = "a11y")]
impl<H: EventHandler<WinitWindow>> WinitRunner<H> {
    /// Answers a screen reader, on the thread the UI actually lives on.
    fn on_accessibility(&mut self, event: accesskit_winit::WindowEvent) {
        use accesskit_winit::WindowEvent as AkEvent;
        match event {
            AkEvent::InitialTreeRequested => self.publish_accessibility(),
            AkEvent::ActionRequested(request) => {
                let Some((id, action)) = self.a11y_tree.requested_action(&request) else {
                    return;
                };
                // Through the same door the keyboard uses: a reader activating a button takes the path a press takes, or the two grow apart and it is always the untested one that rots.
                self.handler.on_accessibility_action(id, action);
                self.publish_accessibility();
            }
            // The tree is only ever built on demand, so ceasing to be asked is the whole of stopping.
            AkEvent::AccessibilityDeactivated => self.a11y_tree.clear(),
        }
    }

    /// Hands the current tree over, and only if something is listening — which is what keeps the cost of all this at nothing for the overwhelmingly common case of nobody being.
    fn publish_accessibility(&mut self) {
        let (Some(adapter), Some(window)) = (&mut self.a11y, &self.window) else {
            return;
        };
        let handler = &self.handler;
        self.a11y_tree.publish(
            || (handler.accessibility(), handler.root_language()),
            platform_accesskit::WindowFrame::of(window, self.config.shown_title()),
            |build| adapter.update_if_active(build),
        );
    }
}

impl<H: EventHandler<WinitWindow>> ApplicationHandler<UserEvent> for WinitRunner<H> {
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            #[cfg(feature = "a11y")]
            UserEvent::Accessibility(event) => self.on_accessibility(event.window_event),
            #[cfg(all(target_os = "linux", feature = "system-theme"))]
            UserEvent::Appearance(setting) => {
                if let Some(window) = &self.window
                    && let Some(preferences) = self.preferences.modify(|preferences| {
                        crate::system_preferences::apply(setting, preferences)
                    })
                {
                    self.handler.on_event(
                        Event::SystemPreferencesChanged { preferences },
                        window.now(),
                        window,
                    );
                }
            }
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            UserEvent::RereadPreferences => {
                if let Some(window) = &self.window
                    && let Some(preferences) = self.preferences.reread(window)
                {
                    self.handler.on_event(
                        Event::SystemPreferencesChanged { preferences },
                        window.now(),
                        window,
                    );
                }
            }
            UserEvent::Connection(connection) => {
                self.connection = connection;
                if let Some(window) = &self.window {
                    self.handler.on_event(
                        Event::ConnectionChanged { connection },
                        window.now(),
                        window,
                    );
                }
            }
            UserEvent::End => event_loop.exit(),
            UserEvent::Wake => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        self.timer_has_fired = matches!(cause, StartCause::ResumeTimeReached { .. });
        self.handler.new_events();
        if let Some(window) = &self.window
            && let Some(preferences) = self.preferences.roll_day()
        {
            self.handler.on_event(
                Event::SystemPreferencesChanged { preferences },
                window.now(),
                window,
            );
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let (Some(seat), Some(window)) = (&self.seat, &self.window) {
            for (_, event) in seat.dispatch() {
                self.handler.on_event(event, window.now(), window);
            }
        }
        if let Some(window) = &self.window
            && let Some(attention) = self.attention.settle()
        {
            self.handler.on_event(
                Event::AppAttentionChanged { attention },
                window.now(),
                window,
            );
        }
        let paced = self.handler.about_to_wait();
        // Only on timer expiry, not every drain; reactive changes call it themselves via `flush_notify`.
        if paced.is_some()
            && self.timer_has_fired
            && let Some(window) = &self.window
        {
            window.request_redraw();
        }
        match paced
            .into_iter()
            .chain(self.preferences.next_day_at())
            .min()
        {
            Some(deadline) => event_loop.set_control_flow(ControlFlow::WaitUntil(deadline)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let wake = self.wake.clone();
        let seat = self
            .seat
            .get_or_insert_with(|| DragSeat::connect(event_loop, wake));
        let Some(window) = create_window_from_config(event_loop, &self.config, seat) else {
            return;
        };
        let preferences = self.preferences.refresh(&window);
        self.handler.on_event(
            Event::SystemPreferencesChanged { preferences },
            window.now(),
            &window,
        );
        for reported in first_reports(self.attention.settled(), self.connection) {
            self.handler.on_event(reported, window.now(), &window);
        }
        if !self.handler.on_resume(&window) {
            event_loop.exit();
            return;
        }
        // Attached before the window is ever visible, which the adapter requires — hence creating it hidden. The proxy is what routes a reader's requests back onto this thread.
        #[cfg(feature = "a11y")]
        {
            self.a11y = Some(accesskit_winit::Adapter::with_event_loop_proxy(
                event_loop,
                window.winit(),
                self.a11y_proxy.clone(),
            ));
        }
        window.winit().set_visible(true);
        window.request_redraw();
        self.window = Some(window);
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.handler.on_leaving();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.attention.hear(id, &event);
        // A cheap Arc bump, so the immutable window borrow does not conflict with the mutable borrows the shared dispatcher takes.
        let Some(window) = self.window.clone() else {
            return;
        };
        // The adapter tracks the window itself, so it sees the event before anything consumes it.
        #[cfg(feature = "a11y")]
        if let Some(adapter) = &mut self.a11y {
            adapter.process_event(window.winit(), &event);
        }
        #[cfg(feature = "a11y")]
        let redrawn = matches!(event, WindowEvent::RedrawRequested);
        let intent = map_window_event(
            event,
            &mut self.cursor_position,
            &mut self.scale_factor,
            &mut self.modifiers,
            &mut self.touch,
            &mut self.keys,
        );
        let outcome = dispatch_intent(&mut self.handler, &window, intent);
        // After the frame rather than before, so what is announced is the frame that was drawn.
        #[cfg(feature = "a11y")]
        if redrawn {
            self.publish_accessibility();
        }
        if matches!(outcome, WindowEventOutcome::PreferencesStale)
            && let Some(preferences) = self.preferences.reread(&window)
        {
            self.handler.on_event(
                Event::SystemPreferencesChanged { preferences },
                window.now(),
                &window,
            );
        }
        // A custom title-bar close button sets the handler's exit request during dispatch, so it is honored alongside the OS close.
        if matches!(outcome, WindowEventOutcome::CloseRequested) || self.handler.take_exit_request()
        {
            event_loop.exit();
        }
    }
}

enum WindowEventOutcome {
    Continue,
    CloseRequested,
    PreferencesStale,
}

/// What the system is asked for the window `config` describes.
fn window_attributes(config: &WindowConfig) -> WindowAttributes {
    let mut attributes = WindowAttributes::default()
        // Shown once the accessibility adapter is attached, which has to happen before the window is ever visible.
        .with_visible(false)
        .with_title(config.shown_title())
        .with_inner_size(winit::dpi::LogicalSize::new(config.width, config.height))
        .with_resizable(config.is_resizable)
        .with_decorations(config.has_decorations)
        .with_transparent(config.is_transparent);

    if let Some((w, h)) = config.min_size {
        attributes = attributes.with_min_inner_size(winit::dpi::LogicalSize::new(w, h));
    }
    if let Some((w, h)) = config.max_size {
        attributes = attributes.with_max_inner_size(winit::dpi::LogicalSize::new(w, h));
    }
    match config.fullscreen {
        FullscreenMode::Disabled => {}
        // Exclusive requires a concrete video mode.
        FullscreenMode::Borderless | FullscreenMode::Exclusive => {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }
    if let WindowPosition::At(x, y) = config.position {
        attributes = attributes.with_position(winit::dpi::PhysicalPosition::new(x, y));
    }
    if config.is_always_on_top {
        attributes = attributes.with_window_level(WindowLevel::AlwaysOnTop);
    }

    match &config.app_id {
        Some(app_id) => with_app_id(attributes, app_id),
        None => attributes,
    }
}

/// `attributes` for a window of the application `app_id`: the application id of a Wayland window, and both halves of an X11 window's class.
#[cfg(all(unix, not(target_os = "android"), not(target_vendor = "apple")))]
fn with_app_id(attributes: WindowAttributes, app_id: &AppId) -> WindowAttributes {
    use winit::platform::wayland::WindowAttributesExtWayland;
    attributes.with_name(app_id.as_str(), app_id.as_str())
}

/// `attributes` for a window of the application `app_id`: the class Windows registers it under.
#[cfg(windows)]
fn with_app_id(attributes: WindowAttributes, app_id: &AppId) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    attributes.with_class_name(app_id.as_str())
}

/// `attributes` unchanged: the system knows an application by the id it is installed under and not by its windows'.
#[cfg(any(target_os = "android", target_vendor = "apple"))]
fn with_app_id(attributes: WindowAttributes, _app_id: &AppId) -> WindowAttributes {
    attributes
}

// Shared by the single- and multi-surface runners.
fn create_window_from_config(
    event_loop: &ActiveEventLoop,
    config: &WindowConfig,
    seat: &DragSeat,
) -> Option<WinitWindow> {
    match event_loop.create_window(window_attributes(config)) {
        Ok(w) => Some(WinitWindow::new(Arc::new(w), seat.clone())),
        Err(e) => {
            tracing::error!(error = %e, "failed to create window");
            None
        }
    }
}

// Returns whether the surface requested close.
fn dispatch_intent<H: EventHandler<WinitWindow>>(
    handler: &mut H,
    window: &WinitWindow,
    intent: SurfaceIntent,
) -> WindowEventOutcome {
    // A window system event carries no time of its own here, so it happened when it was read.
    let at = window.now();
    match intent {
        SurfaceIntent::Event(e) => handler.on_event(e, at, window),
        SurfaceIntent::RereadPreferences => return WindowEventOutcome::PreferencesStale,
        SurfaceIntent::Dragged(scrolled, moved) => {
            handler.on_event(scrolled, at, window);
            handler.on_event(moved, at, window);
        }
        SurfaceIntent::Resized(e) => {
            handler.on_event(e, at, window);
            window.request_redraw();
        }
        SurfaceIntent::Redraw => handler.on_redraw(window),
        SurfaceIntent::Uncovered => {
            handler.owe_presentation();
            window.request_redraw();
        }
        SurfaceIntent::Close(e) => {
            handler.on_event(e, at, window);
            return WindowEventOutcome::CloseRequested;
        }
        // A desktop window has nothing of its own to do with a back nobody took.
        SurfaceIntent::Back => {
            handler.on_back(window);
        }
        SurfaceIntent::Ignore => {}
    }
    WindowEventOutcome::Continue
}

impl Platform for WinitPlatform {
    type Window = WinitWindow;

    fn run<H: EventHandler<Self::Window>>(
        self,
        config: WindowConfig,
        handler: H,
    ) -> Result<(), PlatformError> {
        let mut runner = WinitRunner {
            handler,
            window: None,
            seat: None,
            wake: wake_through(&self.event_loop),
            config,
            cursor_position: (0.0, 0.0),
            scale_factor: 1.0,
            modifiers: platform_core::ModifiersState::default(),
            touch: TouchDrag::default(),
            keys: KeyPairing::default(),
            timer_has_fired: false,
            preferences: PreferencesTracker::default(),
            attention: AttentionTracker::default(),
            connection: Connection::Unknown,
            #[cfg(feature = "a11y")]
            a11y: None,
            #[cfg(feature = "a11y")]
            a11y_proxy: self.event_loop.create_proxy(),
            #[cfg(feature = "a11y")]
            a11y_tree: Default::default(),
        };
        #[cfg(all(target_os = "linux", feature = "system-theme"))]
        watch_portal(&self.event_loop);
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        watch_os(&self.event_loop);
        watch_network(&self.event_loop);
        let watch = watch_termination(self.termination, &self.event_loop);
        let result = self
            .event_loop
            .run_app(&mut runner)
            .map_err(|e| PlatformError(e.to_string()));
        drop(runner);
        drop(watch);
        result
    }
}

// Hands the loop to whoever finished something on a thread of its own, so the next turn picks it up.
fn wake_through(event_loop: &EventLoop<UserEvent>) -> Arc<dyn Fn() + Send + Sync> {
    let proxy = event_loop.create_proxy();
    Arc::new(move || {
        let _ = proxy.send_event(UserEvent::Wake);
    })
}

// To be dropped once the application is gone, since the system may end the process right after.
fn watch_termination(
    termination: Termination,
    event_loop: &EventLoop<UserEvent>,
) -> Option<platform_termination::Watch> {
    let proxy = event_loop.create_proxy();
    (termination == Termination::EndsTheLoop).then(|| {
        platform_termination::watch(move || {
            let _ = proxy.send_event(UserEvent::End);
        })
    })
}

fn watch_network(event_loop: &EventLoop<UserEvent>) {
    let proxy = event_loop.create_proxy();
    platform_network::watch(move |connection| {
        let _ = proxy.send_event(UserEvent::Connection(connection));
    });
}

// winit has no Linux integration for any of these, so a portal watch thread pushes each changed key back through the loop.
#[cfg(all(target_os = "linux", feature = "system-theme"))]
fn watch_portal(event_loop: &EventLoop<UserEvent>) {
    let proxy = event_loop.create_proxy();
    crate::system_preferences::portal::spawn_watch(move |setting| {
        let _ = proxy.send_event(UserEvent::Appearance(setting));
    });
}

// Every change is only a reason to read again: the listener runs on whatever thread the OS announces on, and the reads belong to the loop.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn watch_os(event_loop: &EventLoop<UserEvent>) {
    let proxy = event_loop.create_proxy();
    crate::system_preferences::watch(move || {
        let _ = proxy.send_event(UserEvent::RereadPreferences);
    });
}

// Every surface shares one UI thread and one reactive runtime, kept apart by each `EventHandler` activating its own `Surface` world around every lifecycle call; each dispatch is bracketed by the handler's own `new_events`/`about_to_wait`, so the batch depth always returns to 0 within one callback.

// Enqueued from app code deep inside an event handler, where the `&ActiveEventLoop` needed to create a window is not available, and drained by the runner on its next `about_to_wait`.
struct DynamicRequest {
    config: WindowConfig,
    handler: Box<dyn EventHandler<WinitWindow>>,
    close: Arc<std::sync::atomic::AtomicBool>,
}

reactive_local::dropless_thread_local! {
    static DYNAMIC_QUEUE: std::mem::ManuallyDrop<std::cell::RefCell<Vec<DynamicRequest>>> =
        const { std::mem::ManuallyDrop::new(std::cell::RefCell::new(Vec::new())) };
}

/// Requests a new top-level window rendering `handler`, created on the next event-loop iteration by the running multi-surface runner (which shares this thread and the one reactive runtime). Returns a flag the caller flips to close the surface. telar's `open_window` uses this to open a window without a per-surface thread. A `config` that names no application's id opens a window of the application of the runner's first surface. If no multi-surface runner is running, the request simply sits undrained.
pub fn request_dynamic_surface(
    config: WindowConfig,
    handler: Box<dyn EventHandler<WinitWindow>>,
) -> Arc<std::sync::atomic::AtomicBool> {
    let close = Arc::new(std::sync::atomic::AtomicBool::new(false));
    DYNAMIC_QUEUE.with(|q| {
        q.borrow_mut().push(DynamicRequest {
            config,
            handler,
            close: Arc::clone(&close),
        })
    });
    close
}

fn drain_dynamic_requests() -> Vec<DynamicRequest> {
    DYNAMIC_QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

// The handler plus that surface's input state, its last frame-pacing deadline, and — for a dynamically opened surface — the flag its `SurfaceControl` flips to request close.
struct SurfaceRunner {
    handler: Box<dyn EventHandler<WinitWindow>>,
    window: WinitWindow,
    cursor_position: (f64, f64),
    scale_factor: f64,
    modifiers: platform_core::ModifiersState,
    touch: TouchDrag,
    keys: KeyPairing<PhysicalKey>,
    pace: Option<std::time::Instant>,
    // `None` for a statically declared surface; `Some` for one opened at runtime through `request_dynamic_surface`.
    close_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    // A dynamically opened window defers `on_resume` until its first event, when the compositor has given it its real size: rendering before that would size the surface and the layout differently.
    resumed: bool,
    // Built before the window is shown, with the tree behind it assembled only while something is listening.
    #[cfg(feature = "a11y")]
    a11y: Option<accesskit_winit::Adapter>,
    #[cfg(feature = "a11y")]
    a11y_tree: platform_accesskit::PublishedTree,
    #[cfg(feature = "a11y")]
    title: String,
}

#[cfg(feature = "a11y")]
impl SurfaceRunner {
    /// Hands this surface's tree over, if something is listening. The multi-surface counterpart of [`WinitRunner::publish_accessibility`] — a detached tab is a window like any other, and a reader that can see the first one and not the second is reporting the shell's plumbing rather than the app.
    fn publish_accessibility(&mut self) {
        let Some(adapter) = &mut self.a11y else {
            return;
        };
        let handler = &self.handler;
        self.a11y_tree.publish(
            || (handler.accessibility(), handler.root_language()),
            platform_accesskit::WindowFrame::of(&self.window, &self.title),
            |build| adapter.update_if_active(build),
        );
    }
}

// Built under a panic guard, so a build that fails returns `false` and the caller drops it without disturbing the others. Reads the window's current size, so calling it once the compositor has configured the window keeps the layout and the render surface the same size.
fn resume_surface(
    surface: &mut SurfaceRunner,
    preferences: SystemPreferences,
    first_reports: [Event; 3],
) -> bool {
    let window = surface.window.clone();
    surface.handler.new_events();
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        surface.handler.on_event(
            Event::SystemPreferencesChanged { preferences },
            window.now(),
            &window,
        );
        for reported in first_reports {
            surface.handler.on_event(reported, window.now(), &window);
        }
        surface.handler.on_resume(&window)
    }));
    surface.pace = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        surface.handler.about_to_wait()
    }))
    .unwrap_or(None);
    matches!(built, Ok(true))
}

// Non-generic over the handler type: statically declared and dynamically opened surfaces share one `Box<dyn EventHandler<WinitWindow>>` map.
type BoxedFactory = Box<dyn Fn(SurfaceId) -> Box<dyn EventHandler<WinitWindow>>>;

struct WinitMultiRunner {
    factory: BoxedFactory,
    pending: Vec<(SurfaceId, WindowConfig)>,
    surfaces: HashMap<WindowId, SurfaceRunner>,
    // Connected with the first surface, the earliest the loop can be asked for its display.
    seat: Option<DragSeat>,
    wake: Arc<dyn Fn() + Send + Sync>,
    created: bool,
    // The first surface's, which a surface opened at runtime belongs to unless it names its own.
    app_id: Option<AppId>,
    #[cfg(feature = "a11y")]
    a11y_proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    // True only on `WaitUntil` timer expiry, so keepalive redraws fire only on timer ticks.
    timer_has_fired: bool,
    // One snapshot for the process: preferences belong to the user, not to a window. What the system says of the application as a whole is likewise.
    preferences: PreferencesTracker,
    attention: AttentionTracker<WindowId>,
    connection: Connection,
}

impl WinitMultiRunner {
    // Each surface in its own batch bracket, since this is not inside a dispatch that already opened one.
    fn broadcast(&mut self, event: &Event) {
        for surface in self.surfaces.values_mut().filter(|surface| surface.resumed) {
            surface.handler.new_events();
            surface
                .handler
                .on_event(event.clone(), surface.window.now(), &surface.window);
            surface.pace = surface.handler.about_to_wait();
        }
    }

    fn forget_window(&mut self, window: WindowId) {
        self.attention.forget(&window);
        if let Some(seat) = &self.seat {
            seat.detach(window);
        }
    }

    /// Lets go of a window that closed, the last of them ending the application. Never one that panicked: nothing says what state its handler is in.
    fn close(&mut self, id: WindowId) {
        let Some(mut removed) = self.surfaces.remove(&id) else {
            return;
        };
        self.forget_window(id);
        if self.surfaces.is_empty() {
            removed.handler.on_leaving();
        }
        // `on_suspend` joins this surface's render thread, which needs the render guard to finish its last frame, so it must run before the lifecycle lock is taken or the two deadlock.
        removed.handler.on_suspend();
        Self::tear_down(removed);
    }

    /// Destroying a window's swapchain and its `wl_surface` must not race a sibling's render thread; the lock waits for every in-flight frame and blocks new ones for the duration. The device is shared process-wide, so this drops only a swapchain.
    fn tear_down(surface: SurfaceRunner) {
        let _gpu = renderer_core::gpu_sync::lifecycle_guard();
        drop(surface);
    }

    // Each drag event in a bracket of its own, as a window event is, and a surface whose handler panics on one is unmounted the same way.
    fn deliver_drag_events(&mut self) {
        let Some(seat) = self.seat.clone() else {
            return;
        };
        for (id, event) in seat.dispatch() {
            let Some(surface) = self.surfaces.get_mut(&id).filter(|s| s.resumed) else {
                continue;
            };
            let window = surface.window.clone();
            surface.handler.new_events();
            let dispatched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                surface.handler.on_event(event, window.now(), &window)
            }));
            surface.pace = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                surface.handler.about_to_wait()
            }))
            .unwrap_or(None);
            if dispatched.is_err()
                && let Some(removed) = self.surfaces.remove(&id)
            {
                tracing::error!(?id, "surface panicked on a drag; unmounting it");
                self.forget_window(id);
                Self::tear_down(removed);
            }
        }
    }

    // `resume_now` brings it up immediately, for the initial surfaces whose window winit has already configured; a dynamically opened surface passes `false` and is resumed on its first event, once the compositor has given it its real size.
    fn spawn_surface(
        &mut self,
        event_loop: &ActiveEventLoop,
        config: WindowConfig,
        handler: Box<dyn EventHandler<WinitWindow>>,
        close_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
        resume_now: bool,
    ) {
        // Creating the window creates its `wl_surface`, so hold the GPU lifecycle lock against another window's render thread. Scoped tightly, so `resume_surface` below is not nested under it.
        let Some(window) = ({
            let _gpu = renderer_core::gpu_sync::lifecycle_guard();
            let wake = self.wake.clone();
            let seat = self
                .seat
                .get_or_insert_with(|| DragSeat::connect(event_loop, wake));
            create_window_from_config(event_loop, &config, seat)
        }) else {
            return;
        };
        let window_id = window.winit().id();
        // Attached while the window is still invisible, because that is what the adapter requires.
        #[cfg(feature = "a11y")]
        let a11y = accesskit_winit::Adapter::with_event_loop_proxy(
            event_loop,
            window.winit(),
            self.a11y_proxy.clone(),
        );
        let mut surface = SurfaceRunner {
            handler,
            window,
            cursor_position: (0.0, 0.0),
            scale_factor: 1.0,
            modifiers: platform_core::ModifiersState::default(),
            touch: TouchDrag::default(),
            keys: KeyPairing::default(),
            pace: None,
            close_flag,
            resumed: false,
            #[cfg(feature = "a11y")]
            a11y: Some(a11y),
            #[cfg(feature = "a11y")]
            a11y_tree: Default::default(),
            #[cfg(feature = "a11y")]
            title: config.shown_title().to_owned(),
        };
        if resume_now {
            let preferences = self.preferences.current(&surface.window);
            let reports = first_reports(self.attention.settled(), self.connection);
            if !resume_surface(&mut surface, preferences, reports) {
                tracing::error!("surface on_resume failed or panicked; skipping it");
                self.forget_window(window_id);
                return;
            }
            surface.window.request_redraw();
            surface.resumed = true;
        }
        self.surfaces.insert(window_id, surface);
    }
}

impl ApplicationHandler<UserEvent> for WinitMultiRunner {
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            // Every surface carries its own adapter, so a request names the one it came from.
            #[cfg(feature = "a11y")]
            UserEvent::Accessibility(event) => {
                use accesskit_winit::WindowEvent as AkEvent;
                let Some(surface) = self.surfaces.get_mut(&event.window_id) else {
                    return;
                };
                match event.window_event {
                    AkEvent::InitialTreeRequested => surface.publish_accessibility(),
                    AkEvent::ActionRequested(request) => {
                        let Some((id, action)) = surface.a11y_tree.requested_action(&request)
                        else {
                            return;
                        };
                        surface.handler.on_accessibility_action(id, action);
                        surface.publish_accessibility();
                    }
                    AkEvent::AccessibilityDeactivated => surface.a11y_tree.clear(),
                }
            }
            #[cfg(all(target_os = "linux", feature = "system-theme"))]
            UserEvent::Appearance(setting) => {
                if let Some(preferences) = self
                    .preferences
                    .modify(|preferences| crate::system_preferences::apply(setting, preferences))
                {
                    self.broadcast(&Event::SystemPreferencesChanged { preferences });
                }
            }
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            UserEvent::RereadPreferences => {
                let window = self
                    .surfaces
                    .values()
                    .next()
                    .map(|surface| surface.window.clone());
                if let Some(window) = window
                    && let Some(preferences) = self.preferences.reread(&window)
                {
                    self.broadcast(&Event::SystemPreferencesChanged { preferences });
                }
            }
            UserEvent::Connection(connection) => {
                self.connection = connection;
                self.broadcast(&Event::ConnectionChanged { connection });
            }
            UserEvent::End => event_loop.exit(),
            UserEvent::Wake => {
                // The waking app's content may now live in any surface, since a tabbed host can move it between windows.
                for surface in self.surfaces.values() {
                    surface.window.request_redraw();
                }
            }
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        // Only on a real timer expiry, not every event-queue drain.
        self.timer_has_fired = matches!(cause, StartCause::ResumeTimeReached { .. });
        if let Some(preferences) = self.preferences.roll_day() {
            self.broadcast(&Event::SystemPreferencesChanged { preferences });
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Both are cheap and immediate on this one thread, with no polling.
        self.deliver_drag_events();
        for req in drain_dynamic_requests() {
            let mut config = req.config;
            config.app_id = config.app_id.or_else(|| self.app_id.clone());
            self.spawn_surface(event_loop, config, req.handler, Some(req.close), false);
        }
        let to_close: Vec<WindowId> = self
            .surfaces
            .iter()
            .filter(|(_, s)| {
                s.close_flag
                    .as_ref()
                    .is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed))
            })
            .map(|(&id, _)| id)
            .collect();
        for id in to_close {
            self.close(id);
        }
        if self.created && self.surfaces.is_empty() {
            event_loop.exit();
            return;
        }

        if let Some(attention) = self.attention.settle() {
            self.broadcast(&Event::AppAttentionChanged { attention });
        }

        // Wake each animating surface for its own frame on a timer tick; reactive changes call `request_redraw` themselves via `flush_notify`.
        let mut next_wake: Option<std::time::Instant> = self.preferences.next_day_at();
        for surface in self.surfaces.values() {
            if let Some(deadline) = surface.pace {
                if self.timer_has_fired {
                    surface.window.request_redraw();
                }
                next_wake = Some(next_wake.map_or(deadline, |cur| cur.min(deadline)));
            }
        }
        match next_wake {
            Some(deadline) => event_loop.set_control_flow(ControlFlow::WaitUntil(deadline)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // winit can emit `resumed` more than once on some platforms, and the guard keeps that from spawning duplicate windows.
        if self.created {
            return;
        }
        self.created = true;
        for (id, config) in std::mem::take(&mut self.pending) {
            // The factory gives each handler its own `Surface` world, activated around each lifecycle call.
            let handler = (self.factory)(id);
            self.spawn_surface(event_loop, config, handler, None, true);
        }
        if self.surfaces.is_empty() {
            event_loop.exit();
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(surface) = self.surfaces.values_mut().next() {
            surface.handler.on_leaving();
        }
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(surface) = self.surfaces.get_mut(&id) else {
            return;
        };
        self.attention.hear(id, &event);
        if !surface.resumed {
            // Only on its first non-empty `Resized`, the compositor's configure, when the window has its real size — a tiling WM overrides the requested one. Earlier events would resume at the requested size and overflow the smaller surface.
            let configured =
                matches!(&event, WindowEvent::Resized(s) if s.width > 0 && s.height > 0);
            if !configured {
                return;
            }
            let preferences = self.preferences.current(&surface.window);
            let reports = first_reports(self.attention.settled(), self.connection);
            if resume_surface(surface, preferences, reports) {
                surface.resumed = true;
                // Fall through to dispatch this `Resized`: it carries the authoritative size, which relays the layout out even if `window.inner_size()` lagged it.
            } else {
                // Exiting the whole loop is `about_to_wait`'s job, which runs after pending `request_dynamic_surface` requests are spawned, so a just-removed last surface cannot kill a window being born.
                if let Some(removed) = self.surfaces.remove(&id) {
                    self.forget_window(id);
                    Self::tear_down(removed);
                }
                return;
            }
        }
        // A cheap Arc bump, so the window borrow does not conflict with the mutable handler borrows.
        let window = surface.window.clone();
        #[cfg(feature = "a11y")]
        let redrawn = matches!(event, WindowEvent::RedrawRequested);
        // The adapter tracks the window itself, so it sees the event first.
        #[cfg(feature = "a11y")]
        if let Some(adapter) = &mut surface.a11y {
            adapter.process_event(window.winit(), &event);
        }
        surface.handler.new_events();
        // A widget handler, render or effect panic unmounts just this surface. `about_to_wait` is guarded separately so it always runs and the reactive batch stays balanced. Under `panic=unwind` only.
        let dispatched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let intent = map_window_event(
                event,
                &mut surface.cursor_position,
                &mut surface.scale_factor,
                &mut surface.modifiers,
                &mut surface.touch,
                &mut surface.keys,
            );
            dispatch_intent(&mut surface.handler, &window, intent)
        }));
        let paced = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            surface.handler.about_to_wait()
        }));
        surface.pace = paced.as_ref().copied().unwrap_or(None);
        let panicked = dispatched.is_err() || paced.is_err();
        // After the frame rather than before, so what is announced is the frame that was drawn.
        #[cfg(feature = "a11y")]
        if redrawn && !panicked {
            surface.publish_accessibility();
        }
        let close = matches!(dispatched, Ok(WindowEventOutcome::CloseRequested));
        // A panicked handler is in an unknown state, so unmount rather than poll it.
        let exit_requested = !panicked && surface.handler.take_exit_request();
        if panicked {
            tracing::error!(?id, "surface panicked; unmounting it");
        }
        // OS close, a custom title-bar close button, or a panic: tear down just this surface.
        if panicked || close || exit_requested {
            if !panicked {
                self.close(id);
            } else if let Some(removed) = self.surfaces.remove(&id) {
                self.forget_window(id);
                Self::tear_down(removed);
            }
            tracing::debug!(
                ?id,
                close,
                exit_requested,
                panicked,
                remaining = self.surfaces.len(),
                "surface closed"
            );
            // Decided in `about_to_wait`, after the same iteration's queued requests are spawned, so detaching the last tab does not exit before the new window exists.
        }
        if matches!(dispatched, Ok(WindowEventOutcome::PreferencesStale))
            && let Some(preferences) = self.preferences.reread(&window)
        {
            self.broadcast(&Event::SystemPreferencesChanged { preferences });
        }
    }
}

impl MultiSurfacePlatform for WinitPlatform {
    type Window = WinitWindow;

    fn run_surfaces<H, F>(
        self,
        surfaces: Vec<(SurfaceId, WindowConfig)>,
        factory: F,
    ) -> Result<(), PlatformError>
    where
        H: EventHandler<WinitWindow> + 'static,
        F: Fn(SurfaceId) -> H + 'static,
    {
        // Boxed so static and dynamic surfaces share one handler type in the runner's map.
        let factory: BoxedFactory =
            Box::new(move |id| Box::new(factory(id)) as Box<dyn EventHandler<WinitWindow>>);
        let mut runner = WinitMultiRunner {
            factory,
            app_id: surfaces
                .first()
                .and_then(|(_, config)| config.app_id.clone()),
            pending: surfaces,
            surfaces: HashMap::new(),
            seat: None,
            wake: wake_through(&self.event_loop),
            created: false,
            #[cfg(feature = "a11y")]
            a11y_proxy: self.event_loop.create_proxy(),
            timer_has_fired: false,
            preferences: PreferencesTracker::default(),
            attention: AttentionTracker::default(),
            connection: Connection::Unknown,
        };
        #[cfg(all(target_os = "linux", feature = "system-theme"))]
        watch_portal(&self.event_loop);
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        watch_os(&self.event_loop);
        watch_network(&self.event_loop);
        let watch = watch_termination(self.termination, &self.event_loop);
        let result = self
            .event_loop
            .run_app(&mut runner)
            .map_err(|e| PlatformError(e.to_string()));
        drop(runner);
        drop(watch);
        result
    }
}

#[cfg(test)]
#[path = "platform.test.rs"]
mod tests;
