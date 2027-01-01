//! The Android event loop: choreographer-paced frames, and the surface lifecycle an activity puts them through.

use android_activity::AndroidApp;
use platform_core::{
    AppAttention, Connection, Event, EventHandler, LocalDay, Location, Platform, PlatformError,
    PointerHover, SystemPreferences, Window, WindowConfig,
};

// `ANativeWindow_setFrameRate` is API 30+ and may live in libnativewindow.so on some OEM devices, so it is resolved at runtime to avoid a hard dlopen failure where the NDK stub does not match the runtime library.
#[cfg(target_os = "android")]
unsafe fn try_set_frame_rate(window: *mut std::ffi::c_void, fps: f32) {
    unsafe extern "C" {
        fn dlsym(
            handle: *mut core::ffi::c_void,
            symbol: *const core::ffi::c_char,
        ) -> *mut core::ffi::c_void;
    }
    let sym = unsafe {
        dlsym(
            core::ptr::null_mut(),
            c"ANativeWindow_setFrameRate".as_ptr(),
        )
    };
    if sym.is_null() {
        return;
    }
    let f: unsafe extern "C" fn(*mut core::ffi::c_void, f32, i8) -> i32 =
        unsafe { core::mem::transmute(sym) };
    unsafe { f(window, fps, 0) };
}

#[cfg(target_os = "android")]
mod choreographer {
    use std::ffi::c_long;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    // Opaque handle — AChoreographer is not meant to be constructed, only passed through.
    #[repr(C)]
    struct AChoreographer {
        _opaque: [u8; 0],
    }

    type FrameCallbackFn =
        unsafe extern "C" fn(frame_time_ns: c_long, data: *mut core::ffi::c_void);

    #[link(name = "android")]
    unsafe extern "C" {
        fn AChoreographer_getInstance() -> *mut AChoreographer;
        fn AChoreographer_postFrameCallback(
            choreographer: *mut AChoreographer,
            callback: FrameCallbackFn,
            data: *mut core::ffi::c_void,
        );
    }

    // The frame callback: wakes the event loop via the proxy pointer stored in `data`, then clears the pending flag so about_to_wait can re-register on the next animation request.
    unsafe extern "C" fn frame_callback(_frame_time_ns: c_long, data: *mut core::ffi::c_void) {
        let cb_data = unsafe { &*(data as *const VsyncCallbackData) };
        // Clear pending first so about_to_wait sees the frame was delivered.
        cb_data.is_pending.store(false, Ordering::Release);
        // Wake the winit event loop. Ignore errors — the loop may have already exited.
        let _ = cb_data.proxy.send_event(super::UserEvent::Frame);
    }

    /// Heap-allocated state shared between the runner and the vsync callback. The pointer lives for the full duration of the AndroidRunner.
    struct VsyncCallbackData {
        is_pending: Arc<AtomicBool>,
        proxy: winit::event_loop::EventLoopProxy<super::UserEvent>,
    }

    pub(super) struct Choreographer {
        // Cached instance pointer; valid for the lifetime of the Looper thread (i.e. the main thread).
        instance: *mut AChoreographer,
        // Stable heap allocation passed as `data` to every postFrameCallback call.
        callback_data: Box<VsyncCallbackData>,
    }

    // The instance pointer is obtained on the main thread and only used there, so Send is safe here.
    unsafe impl Send for Choreographer {}

    impl Choreographer {
        /// The choreographer of the calling thread, or `None` where it has no looper.
        pub(super) fn new(
            proxy: winit::event_loop::EventLoopProxy<super::UserEvent>,
            pending: Arc<AtomicBool>,
        ) -> Option<Self> {
            let instance = unsafe { AChoreographer_getInstance() };
            if instance.is_null() {
                return None;
            }
            Some(Self {
                instance,
                callback_data: Box::new(VsyncCallbackData {
                    is_pending: pending,
                    proxy,
                }),
            })
        }

        /// Posts a single vsync callback.
        pub(super) fn request_vsync(&self) {
            // Pass a raw pointer into the stable Box allocation; the Box outlives all callbacks.
            let data_ptr =
                self.callback_data.as_ref() as *const VsyncCallbackData as *mut core::ffi::c_void;
            unsafe { AChoreographer_postFrameCallback(self.instance, frame_callback, data_ptr) };
        }
    }
}

use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::window::{WindowAttributes, WindowId};

use platform_winit::{KeysDown, SurfaceIntent, TouchDrag, map_window_event};

#[cfg(feature = "a11y")]
use crate::accessibility::{AccessRequest, Accessibility};
use crate::navigation::Asked;
use crate::window::AndroidWindow;
#[cfg(feature = "a11y")]
use platform_accesskit::WindowFrame;

/// What wakes the loop from another thread.
pub(crate) enum UserEvent {
    /// The choreographer's vsync: time to draw the next frame.
    Frame,
    /// The device gained a network or lost the one it had, told on a thread of the system's.
    Connection(Connection),
    /// The system keeps another part of the window for itself, told on the activity's own thread.
    Insets,
    /// The system asked for back or for a link's address, on the activity's own thread.
    Asked(Asked),
    /// A screen reader asked for something, on Android's UI thread; the UI that answers is not `Send`.
    #[cfg(feature = "a11y")]
    Accessibility(AccessRequest),
}

/// The Android event loop, driven by `android-activity` and paced by the choreographer.
pub struct AndroidPlatform {
    event_loop: EventLoop<UserEvent>,
    // winit's `theme()` is always `None` on Android and the `Window` never sees the activity's configuration, so the system preferences have to be read from here.
    app: AndroidApp,
}

/// How often the system preferences are re-read. Changing one is a human action, so half a second reads as instant, and it keeps the reads out of every frame.
const PREFERENCES_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// The longest wait the next vsync serves. A longer one — a timer counting down, a keepalive — sleeps on the event loop instead, which costs no frames, and comes back through here once it is down to a frame.
#[cfg(target_os = "android")]
const VSYNC_WAIT: std::time::Duration = std::time::Duration::from_nanos(1_000_000_000 / 60);

fn earliest(
    deadline: std::time::Instant,
    next_day: Option<std::time::Instant>,
) -> std::time::Instant {
    next_day.map_or(deadline, |at| at.min(deadline))
}

impl AndroidPlatform {
    /// Builds the event loop on `app`, routes tracing to logcat and installs the URI opener and, when the activity can answer them, the file dialogs; fails when the event loop cannot be built.
    pub fn try_new(app: AndroidApp) -> Result<Self, PlatformError> {
        use tracing_subscriber::filter::LevelFilter;
        use tracing_subscriber::prelude::*;

        // Route tracing events (and `log` records bridged from winit/wgpu) to Android logcat under the `telar` tag. `try_init` is a no-op if a subscriber is already installed.
        let logcat = paranoid_android::layer("telar").with_filter(LevelFilter::DEBUG);
        tracing_subscriber::registry().with(logcat).try_init().ok();

        let event_loop = EventLoop::<UserEvent>::with_user_event()
            .with_android_app(app.clone())
            .build()
            .map_err(|e| PlatformError(e.to_string()))?;
        services_core::set_uri_opener(std::sync::Arc::new(crate::intent::AndroidUriOpener::new(
            app.clone(),
        )));
        crate::dialogs::AndroidFileDialogs::install(&app);
        Ok(Self { event_loop, app })
    }
}

struct AndroidRunner<H: EventHandler<AndroidWindow>> {
    handler: H,
    window: Option<AndroidWindow>,
    config: WindowConfig,
    scale_factor: f64,
    modifiers: platform_core::ModifiersState,
    cursor_position: (f64, f64),
    touch: TouchDrag,
    keys: KeysDown,
    app: AndroidApp,
    // The snapshot last reported to the app, so a poll only produces an event when something actually changed.
    preferences: Option<SystemPreferences>,
    // The safe area last reported, for the same reason.
    safe_area: Option<geometry_core::Insets>,
    // Whether the pointer could hover when last reported, for the same reason.
    pointer_hover: Option<PointerHover>,
    last_preferences_poll: Option<std::time::Instant>,
    // The link last opened into the app, until there is a window to show it in: the system hands it over before it brings the app back to the front.
    link: Option<Location>,
    // What the system last said of the network, which every resume tells the app again.
    connection: Connection,
    // The day the reported date was read on, so the loop wakes as it ends even with nothing else to do.
    day: Option<LocalDay>,
    #[cfg(target_os = "android")]
    choreographer: Option<choreographer::Choreographer>,
    #[cfg(target_os = "android")]
    is_animation_pending: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(feature = "a11y")]
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    // Attached at every resume and dropped at every suspend, so it always hangs on the view of the activity that is showing, which may be a new one.
    #[cfg(feature = "a11y")]
    a11y: Option<Accessibility>,
}

impl<H: EventHandler<AndroidWindow>> AndroidRunner<H> {
    #[cfg(feature = "a11y")]
    fn publish_accessibility(&mut self) {
        if let (Some(a11y), Some(window)) = (&mut self.a11y, &self.window) {
            a11y.publish(
                &self.handler,
                WindowFrame::of(window, self.config.shown_title()),
            );
        }
    }

    /// Reports the window's safe area when it moved: the bars show and hide, the soft keyboard comes and goes, the device turns, a cutout comes round to another edge.
    fn reread_safe_area(&mut self, window: &AndroidWindow) {
        let Some(insets) = crate::insets::read(&self.app, self.scale_factor) else {
            return;
        };
        if self.safe_area.replace(insets) != Some(insets) {
            self.handler
                .on_event(Event::SafeAreaChanged { insets }, window.now(), window);
        }
    }

    /// Reports whether the pointer can hover when that changed: a mouse plugged in or unplugged.
    fn reread_pointer_hover(&mut self, window: &AndroidWindow) {
        let hover = crate::hover::read(&self.app);
        if self.pointer_hover.replace(hover) != Some(hover) {
            self.handler
                .on_event(Event::PointerHoverChanged { hover }, window.now(), window);
        }
    }

    fn answer(&mut self, asked: Asked) {
        match asked {
            Asked::Back => self.go_back(),
            Asked::Open(uri) => {
                self.link = platform_core::location_format().parse(&uri);
                if self.link.is_none() {
                    tracing::warn!("cannot open `{uri}`: not a location of this app");
                }
                self.open_link();
            }
        }
    }

    fn go_back(&mut self) {
        if let Some(window) = &self.window
            && !self.handler.on_back(window)
        {
            crate::intent::leave(&self.app);
        }
    }

    fn open_link(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        if let Some(link) = self.link.take() {
            let history = platform_core::history_with_link(platform_core::location_history(), link);
            self.handler
                .on_event(Event::LocationChanged { history }, window.now(), window);
        }
    }

    fn reread_preferences(&mut self) {
        self.last_preferences_poll = Some(std::time::Instant::now());
        // Suspended means nothing to tell, and `resumed` reads and reports afresh.
        let Some(window) = self.window.clone() else {
            return;
        };
        self.reread_pointer_hover(&window);
        self.day = LocalDay::now();
        let preferences = crate::preferences::read(&self.app, self.day.map(|day| day.date()));
        if self.preferences.as_ref() == Some(&preferences) {
            return;
        }
        self.preferences = Some(preferences.clone());
        self.handler.on_event(
            Event::SystemPreferencesChanged { preferences },
            window.now(),
            &window,
        );
    }
}

impl<H: EventHandler<AndroidWindow>> ApplicationHandler<UserEvent> for AndroidRunner<H> {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, _cause: StartCause) {
        self.handler.new_events();
        // Polled rather than pushed: `onConfigurationChanged` is the very notification that does not always arrive, and the settings providers send none to native code. Done here so the event lands inside the batch `new_events` just opened, like a real input event.
        if self
            .last_preferences_poll
            .is_none_or(|at| at.elapsed() >= PREFERENCES_POLL_INTERVAL)
        {
            self.reread_preferences();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let next_day = self.day.map(|day| day.wake_at());
        if let Some(deadline) = self.handler.about_to_wait() {
            #[cfg(target_os = "android")]
            {
                if deadline.saturating_duration_since(std::time::Instant::now()) > VSYNC_WAIT {
                    event_loop
                        .set_control_flow(ControlFlow::WaitUntil(earliest(deadline, next_day)));
                    return;
                }
                // On Android, use Choreographer vsync callbacks instead of WaitUntil wall-clock timers. This aligns frame wakeups to vsync edges, eliminating jank at any refresh rate (60/90/120 Hz).
                let already_pending = self
                    .is_animation_pending
                    .swap(true, std::sync::atomic::Ordering::AcqRel);
                if !already_pending {
                    if let Some(chore) = &self.choreographer {
                        chore.request_vsync();
                    } else if let Some(window) = &self.window {
                        // Without a choreographer to pace the frames, request an immediate redraw and rely on WaitUntil.
                        window.request_redraw();
                        event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
                        return;
                    }
                }
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            #[cfg(not(target_os = "android"))]
            {
                event_loop.set_control_flow(ControlFlow::WaitUntil(earliest(deadline, next_day)));
            }
        } else {
            match next_day {
                Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
                None => event_loop.set_control_flow(ControlFlow::Wait),
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Frame => {
                if let Some(window) = &self.window {
                    window.request_redraw();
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
            UserEvent::Insets => {
                if let Some(window) = self.window.clone() {
                    self.reread_safe_area(&window);
                }
            }
            UserEvent::Asked(asked) => self.answer(asked),
            #[cfg(feature = "a11y")]
            UserEvent::Accessibility(request) => {
                if let (Some(a11y), Some(window)) = (&mut self.a11y, &self.window) {
                    a11y.answer(
                        request,
                        &mut self.handler,
                        WindowFrame::of(window, self.config.shown_title()),
                    );
                }
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = WindowAttributes::default()
            .with_title(self.config.shown_title())
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.config.width,
                self.config.height,
            ));
        use std::sync::Arc;
        match event_loop.create_window(attrs) {
            Ok(w) => {
                // ScaleFactorChanged may not fire on first resume, so seed scale_factor here.
                self.scale_factor = w.scale_factor();
                #[cfg(target_os = "android")]
                {
                    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                    if let Ok(handle) = w.window_handle()
                        && let RawWindowHandle::AndroidNdk(android_handle) = handle.as_raw()
                    {
                        unsafe {
                            try_set_frame_rate(android_handle.a_native_window.as_ptr(), 60.0);
                        }
                    }
                }
                let window = AndroidWindow::new(Arc::new(w), self.app.clone());
                self.day = LocalDay::now();
                let preferences =
                    crate::preferences::read(&self.app, self.day.map(|day| day.date()));
                self.preferences = Some(preferences.clone());
                self.last_preferences_poll = Some(std::time::Instant::now());
                self.handler.on_event(
                    Event::SystemPreferencesChanged { preferences },
                    window.now(),
                    &window,
                );
                self.safe_area = None;
                self.reread_safe_area(&window);
                self.pointer_hover = None;
                self.reread_pointer_hover(&window);
                for reported in [
                    Event::AppAttentionChanged {
                        attention: AppAttention::Focused,
                    },
                    Event::ConnectionChanged {
                        connection: self.connection,
                    },
                ] {
                    self.handler.on_event(reported, window.now(), &window);
                }
                if !self.handler.on_resume(&window) {
                    event_loop.exit();
                    return;
                }
                window.request_redraw();
                self.window = Some(window);
                self.open_link();
                #[cfg(feature = "a11y")]
                {
                    self.a11y = Accessibility::attach(&self.app, self.proxy.clone());
                }
            }
            Err(e) => tracing::error!(error = %e, "failed to create window"),
        }
    }

    /// The app is behind another, where the system may end it without another word.
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            self.handler.on_event(
                Event::AppAttentionChanged {
                    attention: AppAttention::Hidden,
                },
                window.now(),
                window,
            );
        }
        self.handler.on_leaving();
        self.handler.on_suspend();
        // On Android the native window is destroyed on suspend; drop our reference so it can be recreated on resume.
        self.window = None;
        #[cfg(feature = "a11y")]
        {
            self.a11y = None;
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.clone() else {
            return;
        };
        // A window system event carries no time of its own here, so it happened when it was read.
        let at = window.now();
        match map_window_event(
            event,
            &mut self.cursor_position,
            &mut self.scale_factor,
            &mut self.modifiers,
            &mut self.touch,
            &mut self.keys,
        ) {
            SurfaceIntent::Event(e) => self.handler.on_event(e, at, &window),
            SurfaceIntent::Both(first, second) => {
                self.handler.on_event(first, at, &window);
                self.handler.on_event(second, at, &window);
            }
            SurfaceIntent::Resized(e) => {
                self.handler.on_event(e, at, &window);
                self.reread_safe_area(&window);
                window.request_redraw();
            }
            SurfaceIntent::Redraw => {
                self.handler.on_redraw(&window);
                // After the frame rather than before, so what is announced is the frame that was drawn.
                #[cfg(feature = "a11y")]
                self.publish_accessibility();
            }
            SurfaceIntent::Uncovered => {
                self.handler.owe_presentation();
                window.request_redraw();
            }
            SurfaceIntent::Close => {
                if self.handler.on_close_requested(&window) {
                    event_loop.exit();
                }
            }
            SurfaceIntent::RereadPreferences => self.reread_preferences(),
            SurfaceIntent::Back => self.go_back(),
            SurfaceIntent::Ignore => {}
        }
    }
}

impl Platform for AndroidPlatform {
    type Window = AndroidWindow;

    fn location_source(&mut self) -> Option<Box<dyn platform_core::LocationSource>> {
        Some(Box::new(crate::intent::IntentLocation::new(
            self.app.clone(),
        )))
    }

    fn run<H: EventHandler<Self::Window>>(
        self,
        config: WindowConfig,
        handler: H,
    ) -> Result<(), PlatformError> {
        #[cfg(target_os = "android")]
        let animation_pending = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        #[cfg(target_os = "android")]
        let choreographer = choreographer::Choreographer::new(
            self.event_loop.create_proxy(),
            animation_pending.clone(),
        );

        let network = self.event_loop.create_proxy();
        crate::network::watch(&self.app, move |connection| {
            // Fails only once the loop has ended, when there is nobody left to tell.
            let _ = network.send_event(UserEvent::Connection(connection));
        });

        let insets = self.event_loop.create_proxy();
        crate::insets::watch(&self.app, move || {
            // As above.
            let _ = insets.send_event(UserEvent::Insets);
        });

        let asking = self.event_loop.create_proxy();
        crate::navigation::follow(&self.app, move |asked| {
            // As above.
            let _ = asking.send_event(UserEvent::Asked(asked));
        });

        let mut runner = AndroidRunner {
            handler,
            window: None,
            config,
            scale_factor: 1.0,
            modifiers: platform_core::ModifiersState::default(),
            cursor_position: (0.0, 0.0),
            touch: TouchDrag::default(),
            keys: KeysDown::default(),
            app: self.app,
            preferences: None,
            safe_area: None,
            pointer_hover: None,
            last_preferences_poll: None,
            link: None,
            connection: Connection::Unknown,
            day: None,
            #[cfg(target_os = "android")]
            choreographer,
            #[cfg(target_os = "android")]
            is_animation_pending: animation_pending,
            #[cfg(feature = "a11y")]
            proxy: self.event_loop.create_proxy(),
            #[cfg(feature = "a11y")]
            a11y: None,
        };
        self.event_loop
            .run_app(&mut runner)
            .map_err(|e| PlatformError(e.to_string()))
    }
}
