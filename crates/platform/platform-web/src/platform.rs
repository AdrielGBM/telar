//! The animation-frame loop, and the listeners that feed it.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::time::Duration;

use platform_core::{
    Connection, Delivery, DocumentKey, Event, EventHandler, Key, KeyPairing, KeyPress,
    KeyboardConvention, ModifiersState, NamedKey, PairedPress, Platform, PlatformError,
    PointerSource, PressCount, Window, WindowConfig,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::dom;
use crate::map;
use crate::window::WebWindow;

/// The longest wait the next animation frame serves. A longer one waits on a timeout instead, which costs no frames.
const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);

// Separate from the running app on purpose: a listener must be able to record an event while a frame is running, and the browser can dispatch one synchronously from inside our own code. Sharing a cell with the running handler would make that a panic.
reactive_local::dropless_thread_local! {
    static QUEUE: ManuallyDrop<RefCell<Vec<(Event, web_time::Instant)>>> = const { ManuallyDrop::new(RefCell::new(Vec::new())) };
    static APP: ManuallyDrop<RefCell<Option<App>>> = const { ManuallyDrop::new(RefCell::new(None)) };
    static FRAME: ManuallyDrop<RefCell<Frame>> = const { ManuallyDrop::new(RefCell::new(Frame { scheduled: false, callback: None, timeout: None, wake: None, host: None, idle: false })) };
    // The pointer that went down, until it comes back up.
    static PRESSED: std::cell::Cell<Option<HeldPointer>> = const { std::cell::Cell::new(None) };
    // Whether the page went while a turn was running, whose end the app is told of it at.
    static LEAVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    // The safe area last reported, so a resize that leaves it where it was reports nothing.
    static SAFE_AREA: std::cell::Cell<Option<geometry_core::Insets>> = const { std::cell::Cell::new(None) };
    // The key each physical key (its DOM `code`) went down as, so its `keyup` names that key whatever the layout reads it as by then.
    static KEYS: ManuallyDrop<RefCell<KeyPairing<String>>> = ManuallyDrop::new(RefCell::new(KeyPairing::default()));
    // Which Tab the app said would leave it, so a keydown can be decided before the app has heard it.
    static TAB_LEAVES: std::cell::Cell<platform_core::TabLeaves> = const { std::cell::Cell::new(platform_core::TabLeaves { forward: false, backward: false }) };
    // What the app keeps from the page, as it last said, so a keydown can be decided before the app has heard it.
    static CONSUMED_KEYS: std::cell::Cell<platform_core::SurfaceConsumedKeys> = const { std::cell::Cell::new(platform_core::SurfaceConsumedKeys { focused: platform_core::ConsumedKeys::EMPTY, commands: platform_core::ConsumedKeys::EMPTY }) };
}

/// A pointer held down.
#[derive(Clone, Copy)]
struct HeldPointer {
    id: i32,
    /// Where it went down, in the page's viewport.
    from: (f32, f32),
    stroke: Stroke,
}

/// Whose the stroke of a pointer held down is.
#[derive(Clone, Copy, PartialEq)]
enum Stroke {
    /// Still short enough to be a tap.
    Tap,
    /// The app's: a drag, the host having captured the pointer.
    Captured,
    /// The browser's, which selects text by it.
    SelectsText,
}

struct Frame {
    scheduled: bool,
    callback: Option<Closure<dyn FnMut()>>,
    /// The browser timeout standing in for a wait longer than a frame, until it fires or a turn supersedes it.
    timeout: Option<i32>,
    wake: Option<Closure<dyn FnMut()>>,
    /// The element [`IDLE_ATTRIBUTE`] is written on.
    host: Option<web_sys::HtmlElement>,
    /// Whether the host carries [`IDLE_ATTRIBUTE`] now, so a turn that leaves it as it was writes nothing.
    idle: bool,
}

impl Frame {
    fn show_idle(&mut self, idle: bool) {
        if self.idle == idle {
            return;
        }
        self.idle = idle;
        if let Some(host) = &self.host {
            let _ = match idle {
                true => host.set_attribute(IDLE_ATTRIBUTE, ""),
                false => host.remove_attribute(IDLE_ATTRIBUTE),
            };
        }
    }
}

/// On the host while the loop has no frame coming: nothing queued, nothing animating, nothing due sooner than a frame from now. Absent until the app's first frame is drawn, so a page reads it as "the app has drawn what it has to draw", which is what a harness waits for before it inspects the document.
pub const IDLE_ATTRIBUTE: &str = "data-telar-idle";

struct App {
    handler: Box<dyn PageHandler>,
    window: WebWindow,
    /// The day the date last reported was read on, so a turn reads the date again once it ends.
    day: Option<crate::preferences::Day>,
    /// Kept alive for the life of the app: dropping a `Closure` unregisters the listener behind it.
    _listeners: Vec<Listener>,
}

/// The part of an [`EventHandler`] the browser's loop drives, boxed in its place because a trait object links every method it has: a page would otherwise carry the native accessibility tree and the rest of what only a desktop asks a handler for, though the document is already what a screen reader reads.
trait PageHandler {
    fn new_events(&mut self);
    fn on_event(&mut self, event: Event, at: web_time::Instant, window: &WebWindow);
    fn on_redraw(&mut self, window: &WebWindow);
    fn about_to_wait(&mut self) -> Option<web_time::Instant>;
    fn take_exit_request(&mut self) -> bool;
    fn on_suspend(&mut self);
    fn on_leaving(&mut self);
}

impl<H: EventHandler<WebWindow>> PageHandler for H {
    fn new_events(&mut self) {
        EventHandler::new_events(self);
    }

    fn on_event(&mut self, event: Event, at: web_time::Instant, window: &WebWindow) {
        EventHandler::on_event(self, event, at, window);
    }

    fn on_redraw(&mut self, window: &WebWindow) {
        EventHandler::on_redraw(self, window);
    }

    fn about_to_wait(&mut self) -> Option<web_time::Instant> {
        EventHandler::about_to_wait(self)
    }

    fn take_exit_request(&mut self) -> bool {
        EventHandler::take_exit_request(self)
    }

    fn on_suspend(&mut self) {
        EventHandler::on_suspend(self);
    }

    fn on_leaving(&mut self) {
        EventHandler::on_leaving(self);
    }
}

/// One registered DOM listener, removed when dropped.
pub(crate) struct Listener {
    target: web_sys::EventTarget,
    event: &'static str,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(self.event, self.closure.as_ref().unchecked_ref());
    }
}

/// Asks for a frame. Idempotent within one turn of the browser's loop, so a burst of events costs one frame.
///
/// This is what [`WebWindow::request_redraw`] and the process-global loop waker both reach, and the reason neither needs to hold anything: the scheduler is thread-local, and on this target there is one thread.
pub fn request_frame() {
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        if frame.scheduled {
            return;
        }
        let Some(callback) = frame.callback.as_ref() else {
            return;
        };
        if dom::window()
            .request_animation_frame(callback.as_ref().unchecked_ref())
            .is_ok()
        {
            frame.scheduled = true;
            frame.show_idle(false);
        }
    });
}

/// Queues `events`, which all happened `at`, for the next turn.
pub(crate) fn push(events: impl IntoIterator<Item = Event>, at: web_time::Instant) {
    QUEUE.with(|queue| {
        queue
            .borrow_mut()
            .extend(events.into_iter().map(|event| (event, at)))
    });
    request_frame();
}

#[derive(Clone, Debug)]
/// Which element the surface is hosted in, and how it is sized.
pub struct WebPlatformConfig {
    /// A CSS selector for the element the app fills. `None` mounts on `<body>`.
    pub host: Option<String>,
    /// Whether to give the host element keyboard focus once it is mounted. On by default: an app that occupies the page expects to be typed into without being clicked first.
    pub autofocus: bool,
    /// Whether to set the host's `touch-action` and `overscroll-behavior` so a drag inside the app does not scroll or bounce the page. On by default; an app embedded in a scrolling document turns it off.
    pub owns_gestures: bool,
    /// Whether the app holds the finger on the screen for a stroke of its own, such as one that chooses what it passes over, asked each time the finger moves: while it does the browser pans nothing under it, which would take the finger from the app.
    pub holds_finger: fn() -> bool,
    /// Whether the *surface* scrolls its own regions, rather than the app scrolling them by redrawing.
    ///
    /// Set where the app is drawn as a document: the boxes that scroll are real scroll containers, and a wheel the platform claimed for the app would be a wheel the compositor never sees.
    pub owns_scroll: bool,
    /// Whether a right-click, and a finger held still, belong to the app rather than to the browser: neither its context menu nor its long-press callout shows anywhere on the host.
    ///
    /// Set where the app draws pixels: there is nothing on a canvas the browser's own menu could act on — no text to copy, no link to open, no image to save — so the only menu worth showing is the app's. A document is the other case entirely, and taking that menu away there takes away the page: there the renderer keeps it off only the boxes that answer a long press or a context menu request themselves.
    pub owns_context_menu: bool,
    /// Whether every key the app might use is the app's, whatever holds focus.
    ///
    /// Set where the app draws pixels: nothing on a canvas is a native control, so Tab and the arrows are never the page's, but for a Tab the app says would leave it (see [`Window::set_tab_leaves`](platform_core::Window::set_tab_leaves)). A document is the other case: the browser walks its own Tab order through the boxes and scrolls with the arrows, and the focused box's declared [`ConsumedKeys`](platform_core::ConsumedKeys) decide which keys it keeps. Either way the keys the app's shortcuts answer are kept too, and on a canvas those the focused control keeps, as the app last reported them (see [`Window::set_consumed_keys`](platform_core::Window::set_consumed_keys)), on top of the ones a canvas always keeps.
    pub owns_keyboard: bool,
    /// How the pointer, wheel and key input this reports reaches the app: [`Delivery::Document`] where the app is drawn as a document, whose elements answer some of it by themselves, and [`Delivery::Direct`] where it draws pixels, which answer nothing.
    pub delivery: Delivery,
    /// How the app's locations are written as addresses on this page. `None` takes the base path from the page's `<base href>`, and `/` where it has none.
    pub location: Option<platform_core::LocationFormat>,
    /// The names the packaged page gives what the app looks up in it.
    pub page: PageNames,
}

/// The names a packaged page gives what the app looks up in it. Unset, the app mounts on `<body>` and finds its files beside the page.
#[derive(Clone, Debug, Default)]
pub struct PageNames {
    /// The id of the element the page sets aside for the app, filled when no selector names another.
    pub host_id: Option<&'static str>,
    /// The `name` of the meta tag saying where the build's files live, relative to the page.
    pub assets_meta: Option<&'static str>,
}

impl Default for WebPlatformConfig {
    fn default() -> Self {
        Self {
            host: None,
            autofocus: true,
            owns_gestures: true,
            holds_finger: || false,
            owns_scroll: false,
            owns_context_menu: true,
            owns_keyboard: true,
            delivery: Delivery::Direct,
            location: None,
            page: PageNames::default(),
        }
    }
}

/// The browser backend: a canvas, DOM listeners, and frames driven by `requestAnimationFrame`.
pub struct WebPlatform {
    config: WebPlatformConfig,
    /// The element to mount on, when the caller already resolved it. Whoever builds the renderer has to put its canvas somewhere, so it resolves the host first and hands the same one over rather than letting the two look it up independently and disagree.
    host: Option<web_sys::HtmlElement>,
}

impl WebPlatform {
    /// A platform that mounts on the host `config` names, resolved when the app runs.
    pub fn new(config: WebPlatformConfig) -> Self {
        Self { config, host: None }
    }

    /// A platform that mounts on `host`, already resolved by the caller, instead of looking one up from `config`.
    pub fn with_host(host: web_sys::HtmlElement, config: WebPlatformConfig) -> Self {
        Self {
            config,
            host: Some(host),
        }
    }
}

impl Default for WebPlatform {
    fn default() -> Self {
        Self::new(WebPlatformConfig::default())
    }
}

impl Platform for WebPlatform {
    type Window = WebWindow;

    fn surface_conventions(&self) -> platform_core::SurfaceConventions {
        let keyboard = crate::keyboard::keyboard_convention();
        let conventions = platform_core::SurfaceConventions {
            keyboard,
            reserved_keys: crate::reserved_keys::read(keyboard),
            focus_boundary: platform_core::FocusBoundary::Release,
            ..platform_core::SurfaceConventions::default()
        };
        match self.config.delivery {
            Delivery::Document => conventions.as_document(),
            Delivery::Direct => conventions,
        }
    }

    fn location_source(&mut self) -> Option<Box<dyn platform_core::LocationSource>> {
        Some(Box::new(crate::location::WebLocation::new(
            self.config.location.clone(),
        )))
    }

    /// Mounts the app and returns, leaving it running on the browser's loop.
    ///
    /// Every other platform blocks here until the app closes. A browser has one thread and owns the loop, so blocking would freeze the page: the app is handed to `requestAnimationFrame` and the listeners, and this returns to whatever called `main`.
    fn run<H: EventHandler<WebWindow> + 'static>(
        self,
        config: WindowConfig,
        mut handler: H,
    ) -> Result<(), PlatformError> {
        let host = match self.host.clone() {
            Some(host) => host,
            None => dom::host(self.config.host.as_deref(), self.config.page.host_id)
                .map_err(PlatformError)?,
        };
        prepare_host(&host, &self.config);
        dom::document().set_title(config.shown_title());

        if let Some(base) = dom::asset_base(self.config.page.assets_meta) {
            platform_core::set_asset_base(&base);
        }
        let window = WebWindow::new(host.clone());
        let listeners = install_listeners(&host, &window, &self.config);

        // A capture-free closure, so it satisfies the `Send + Sync` the waker is declared with. It reaches a thread-local, which on a target with one thread is the same thing as reaching the loop.
        platform_core::set_loop_waker(std::sync::Arc::new(request_frame));
        // The other half: a document backend creates elements that notice things the platform cannot, and this is the way in for what they notice.
        platform_core::set_event_sink(std::sync::Arc::new(|event| {
            push([event], web_time::Instant::now())
        }));

        install_frame_callback(&host);

        // Read before the snapshot, so a snapshot read just past midnight finds this day already ended and is read again on the first turn.
        let day = crate::preferences::Day::now();
        handler.new_events();
        // The listeners report only changes, and a page opened by someone already in dark mode has no change to report.
        handler.on_event(
            Event::SystemPreferencesChanged {
                preferences: crate::preferences::read(),
            },
            window.now(),
            &window,
        );
        for reported in [
            Event::PointerHoverChanged {
                hover: crate::hover::read(),
            },
            Event::AppAttentionChanged {
                attention: crate::lifecycle::read_attention(),
            },
            Event::ConnectionChanged {
                connection: crate::lifecycle::read_connection(),
            },
        ] {
            handler.on_event(reported, window.now(), &window);
        }
        let resumed = handler.on_resume(&window);
        handler.about_to_wait();
        if !resumed {
            return Err(PlatformError(
                "the browser handler refused to resume (the renderer could not be built)".into(),
            ));
        }

        LEAVING.set(false);
        APP.with(|app| {
            *app.borrow_mut() = Some(App {
                handler: Box::new(handler),
                window,
                day,
                _listeners: listeners,
            })
        });
        request_frame();
        Ok(())
    }
}

fn prepare_host(host: &web_sys::HtmlElement, config: &WebPlatformConfig) {
    let style = host.style();
    if config.owns_gestures {
        // Without these a drag inside the app pans the page under it, and a fling at the edge triggers the browser's own overscroll — both of which read as the app losing the gesture.
        let _ = style.set_property("touch-action", "none");
        let _ = style.set_property("overscroll-behavior", "contain");
    }
    if config.owns_context_menu {
        // A finger held still brings up the browser's callout, its context menu in touch form, over the menu the app opens for the same long press.
        let _ = style.set_property("-webkit-touch-callout", "none");
    }
    // Focusable but not in the tab order: the app manages focus within itself, and a page that embeds it should not gain a stop that lands on an opaque box.
    if host.get_attribute("tabindex").is_none() {
        let _ = host.set_attribute("tabindex", "-1");
    }
    let _ = style.set_property("outline", "none");
    if config.autofocus && !focus_is_placed() {
        let _ = host.focus();
    }
}

/// Whether something on the page already holds focus, which the app must not take: on a prerendered page a reader can tab to a link before the app has loaded.
fn focus_is_placed() -> bool {
    let document = dom::document();
    let Some(active) = document.active_element() else {
        return false;
    };
    let is = |element: Option<web_sys::Element>| {
        element.is_some_and(|element| element.is_same_node(Some(active.as_ref())))
    };
    !is(document.body().map(Into::into)) && !is(document.document_element())
}

pub(crate) fn listen(
    target: &web_sys::EventTarget,
    event: &'static str,
    passive: bool,
    handler: impl FnMut(web_sys::Event) + 'static,
) -> Listener {
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(handler);
    let options = web_sys::AddEventListenerOptions::new();
    options.set_passive(passive);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
        event,
        closure.as_ref().unchecked_ref(),
        &options,
    );
    Listener {
        target: target.clone(),
        event,
        closure,
    }
}

fn install_listeners(
    host: &web_sys::HtmlElement,
    window: &WebWindow,
    config: &WebPlatformConfig,
) -> Vec<Listener> {
    let target: &web_sys::EventTarget = host.as_ref();
    let mut listeners = Vec::new();

    for (name, kind) in [
        ("pointerdown", PointerKind::Down),
        ("pointermove", PointerKind::Move),
        ("pointerup", PointerKind::Up),
        ("pointercancel", PointerKind::Cancel),
    ] {
        let window = window.clone();
        let host = host.clone();
        let delivery = config.delivery;
        listeners.push(listen(target, name, false, move |event| {
            let Ok(event) = event.dyn_into::<web_sys::PointerEvent>() else {
                return;
            };
            if event.pointer_id() == NO_POINTER {
                return;
            }
            on_pointer(&window, &host, kind, delivery, &event);
        }));
    }

    {
        let host = host.clone();
        listeners.push(listen(target, "selectstart", true, move |event| {
            if !event.default_prevented() {
                leave_to_selection(&host);
            }
        }));
    }
    {
        let window = window.clone();
        let host = host.clone();
        let delivery = config.delivery;
        let document = dom::document();
        listeners.push(listen(document.as_ref(), "pointerup", true, move |event| {
            let Ok(event) = event.dyn_into::<web_sys::PointerEvent>() else {
                return;
            };
            let landed = event
                .target()
                .and_then(|at| at.dyn_into::<web_sys::Node>().ok());
            let is_held = PRESSED
                .with(|pressed| pressed.get())
                .is_some_and(|held| held.id == event.pointer_id());
            if is_held && !host.contains(landed.as_ref()) {
                on_pointer(&window, &host, PointerKind::Up, delivery, &event);
            }
        }));
    }

    // Only where the browser pans under a finger at all, since it waits on this to start.
    if config.owns_scroll || !config.owns_gestures {
        let holds_finger = config.holds_finger;
        listeners.push(listen(target, "touchmove", false, move |event| {
            if holds_finger() {
                event.prevent_default();
            }
        }));
    }

    listeners.push(listen(target, "mousedown", true, |event| {
        if let Some(event) = event.dyn_ref::<web_sys::MouseEvent>() {
            count_queued_press(event);
        }
    }));

    {
        let window = window.clone();
        let owns_scroll = config.owns_scroll;
        let delivery = config.delivery;
        // Passive where the surface scrolls: a listener that might prevent the default is a listener the compositor has to wait for, which is exactly what takes a scroll off the fast path.
        listeners.push(listen(target, "wheel", owns_scroll, move |event| {
            let Ok(event) = event.dyn_into::<web_sys::WheelEvent>() else {
                return;
            };
            // The app scrolls its own panes, so the page must not scroll underneath them — unless the boxes that scroll are the surface's own, in which case the wheel is the surface's and claiming it here would mean nothing scrolled at all.
            if !owns_scroll {
                event.prevent_default();
            }
            let (x, y) = window.to_local(event.client_x() as f64, event.client_y() as f64);
            push(
                [Event::Scrolled {
                    delta: map::scroll_delta(&event),
                    x,
                    y,
                    delivery,
                }],
                crate::time::event_instant(&event),
            );
        }));
    }

    for (name, pressed) in [("keydown", true), ("keyup", false)] {
        let owns_keyboard = config.owns_keyboard;
        let delivery = config.delivery;
        listeners.push(listen(target, name, false, move |event| {
            let Ok(event) = event.dyn_into::<web_sys::KeyboardEvent>() else {
                return;
            };
            on_key(pressed, owns_keyboard, delivery, &event);
        }));
    }

    for (name, focused) in [("focusin", true), ("focusout", false)] {
        let host = host.clone();
        listeners.push(listen(target, name, true, move |event| {
            // Both bubble, so the host is told about every focus move inside it. Only focus crossing the host's own border is the window gaining or losing it: reporting the rest told the app the window had gone away, and every widget ended the gesture the click that moved focus had just begun.
            if let Some(event) = event.dyn_ref::<web_sys::FocusEvent>()
                && let Some(other) = event.related_target()
                && let Some(node) = other.dyn_ref::<web_sys::Node>()
                && host.contains(Some(node))
            {
                return;
            }
            if !focused {
                KEYS.with(|keys| keys.borrow_mut().clear());
            }
            push(
                [Event::FocusChanged {
                    is_focused: focused,
                }],
                crate::time::event_instant(&event),
            );
        }));
    }

    listeners.push(listen(target, "pointerenter", true, move |event| {
        push([Event::CursorEntered], crate::time::event_instant(&event));
    }));
    listeners.push(listen(target, "pointerleave", true, move |event| {
        push([Event::CursorLeft], crate::time::event_instant(&event));
    }));

    // Only where the app has a menu of its own to show instead — see `owns_context_menu`. Swallowed everywhere, it left a page without the one thing every other page offers on a right-click.
    if config.owns_context_menu {
        listeners.push(listen(target, "contextmenu", false, move |event| {
            event.prevent_default();
        }));
    }

    let viewport: web_sys::EventTarget = dom::window().into();
    // On the window, so it is heard once the app has kept its own menu's from the browser. The browser's menu takes the keyboard while it is open, and with it the releases of the keys down.
    listeners.push(listen(&viewport, "contextmenu", true, |event| {
        let Some(asked) = event.dyn_ref::<web_sys::MouseEvent>() else {
            return;
        };
        if !event.default_prevented() {
            let_go(
                map::mouse_modifiers(asked),
                crate::time::event_instant(&event),
            );
        }
    }));
    // On the window, so it is heard once whatever draws the app has said the copy is the app's.
    listeners.push(listen(&viewport, "copy", false, |event| {
        if asks_to_copy() {
            crate::clipboard::copying(&event, turn);
        }
    }));
    listeners.push(listen(&viewport, "resize", true, move |_| {
        // The turn re-measures and synthesizes the events; this only has to wake it.
        request_frame();
    }));

    // Each change re-reads the whole snapshot: one event means one field moved, but the snapshot is what gets delivered.
    for query in crate::preferences::WATCHED_QUERIES {
        if let Some(list) = crate::preferences::media_query(query) {
            let target: web_sys::EventTarget = list.into();
            listeners.push(listen(&target, "change", true, |event| {
                push_preferences(&event)
            }));
        }
    }
    listeners.push(listen(&viewport, "languagechange", true, |event| {
        push_preferences(&event)
    }));
    if let Some(list) = crate::preferences::media_query(crate::hover::HOVER_QUERY) {
        let target: web_sys::EventTarget = list.into();
        listeners.push(listen(&target, "change", true, |event| {
            push(
                [Event::PointerHoverChanged {
                    hover: crate::hover::read(),
                }],
                crate::time::event_instant(&event),
            )
        }));
    }

    listeners.push(listen(
        &dom::document().into(),
        "visibilitychange",
        true,
        |event| {
            push_attention(&event);
            if dom::document().hidden() {
                let_go(
                    ModifiersState::default(),
                    crate::time::event_instant(&event),
                );
                leave();
            }
        },
    ));
    // A page the browser kept and shows again tells of it here, and in some browsers only here.
    listeners.push(listen(&viewport, "pageshow", true, |event| {
        push_attention(&event)
    }));
    listeners.push(listen(&viewport, "pagehide", true, |_| leave()));
    for (name, connection) in [
        ("online", Connection::Online),
        ("offline", Connection::Offline),
    ] {
        listeners.push(listen(&viewport, name, true, move |event| {
            push(
                [Event::ConnectionChanged { connection }],
                crate::time::event_instant(&event),
            )
        }));
    }

    listeners
}

fn push_attention(event: &web_sys::Event) {
    push(
        [Event::AppAttentionChanged {
            attention: crate::lifecycle::read_attention(),
        }],
        crate::time::event_instant(event),
    );
}

/// Tells the app the page may not run again, now rather than in the next turn, which a hidden page may never be given. What is queued is heard first, so what a person did last is in what the app writes.
fn leave() {
    if QUEUE.with(|queue| !queue.borrow().is_empty()) {
        turn();
    }
    let Some(mut app) = APP.with(|app| app.borrow_mut().take()) else {
        LEAVING.set(true);
        return;
    };
    app.handler.on_leaving();
    APP.with(|slot| *slot.borrow_mut() = Some(app));
}

fn push_preferences(event: &web_sys::Event) {
    push(
        [Event::SystemPreferencesChanged {
            preferences: crate::preferences::read(),
        }],
        crate::time::event_instant(event),
    );
}

/// The `pointerId` of an event no pointing device made, as one made up for an assistive technology's press carries: what presses then is told by the `click` that comes with it.
const NO_POINTER: i32 = -1;

#[derive(Clone, Copy)]
enum PointerKind {
    Down,
    Move,
    Up,
    Cancel,
}

/// Gives the mouse press its `pointerdown` queued the count the browser's `mousedown` for the same press reports, which follows the interval the person set for their system. A `pointerdown` carries no count of its own, and both are dispatched in one task, so the press is still queued when its `mousedown` arrives; a press no `mousedown` follows is left for the runner to count.
fn count_queued_press(event: &web_sys::MouseEvent) {
    let Some(reported) = PressCount::from_reported(event.detail()) else {
        return;
    };
    QUEUE.with(|queue| {
        let mut queue = queue.borrow_mut();
        let press = queue.iter_mut().rev().find_map(|(event, _)| match event {
            Event::PointerPressed {
                source: PointerSource::Mouse,
                count,
                ..
            } => Some(count),
            _ => None,
        });
        if let Some(count) = press
            && count.is_none()
        {
            *count = Some(reported);
        }
    });
}

fn on_pointer(
    window: &WebWindow,
    host: &web_sys::HtmlElement,
    kind: PointerKind,
    delivery: Delivery,
    event: &web_sys::PointerEvent,
) {
    let (x, y) = window.to_local(event.client_x() as f64, event.client_y() as f64);
    let source = map::source_of(event);
    let modifiers = map::mouse_modifiers(event);
    let mut events = vec![Event::ModifiersChanged { modifiers }];
    match kind {
        PointerKind::Move => {
            capture_once_dragging(host, event);
            events.push(Event::PointerMoved { x, y, source });
        }
        PointerKind::Down => {
            let Some(button) = map::button_of(event.button()) else {
                return;
            };
            PRESSED.with(|pressed| {
                pressed.set(Some(HeldPointer {
                    id: event.pointer_id(),
                    from: (event.client_x() as f32, event.client_y() as f32),
                    stroke: Stroke::Tap,
                }))
            });
            // Only where the keyboard is somewhere else entirely. A document backend gives focus to the element the press landed on, and taking it straight back would leave the app focused and the box it just focused not.
            if !focus_is_inside(host) {
                let _ = host.focus();
            }
            events.extend(map::pointer_pressed(x, y, button, source));
        }
        PointerKind::Up => {
            let Some(button) = map::button_of(event.button()) else {
                return;
            };
            PRESSED.with(|pressed| pressed.set(None));
            let _ = host.release_pointer_capture(event.pointer_id());
            events.push(Event::PointerReleased {
                x,
                y,
                button,
                source,
                delivery,
            });
        }
        // A canceled pointer never comes back up, so the press is released where it was last seen rather than left held — a finger the browser took for a system gesture must not stick a button down. The pointer leaves first, so the release completes no tap.
        PointerKind::Cancel => {
            PRESSED.with(|pressed| pressed.set(None));
            let _ = host.release_pointer_capture(event.pointer_id());
            events.push(Event::CursorLeft);
            events.push(Event::PointerReleased {
                x,
                y,
                button: platform_core::PointerButton::Primary,
                source,
                delivery,
            });
        }
    }
    push(events, crate::time::event_instant(event));
}

pub(crate) fn set_tab_leaves(leaves: platform_core::TabLeaves) {
    TAB_LEAVES.with(|current| current.set(leaves));
}

pub(crate) fn set_consumed_keys(kept: platform_core::SurfaceConsumedKeys) {
    CONSUMED_KEYS.with(|current| current.set(kept));
}

fn on_key(pressed: bool, owns_keyboard: bool, delivery: Delivery, event: &web_sys::KeyboardEvent) {
    let at = crate::time::event_instant(event);
    let (name, code) = (event.key(), event.code());
    let reported = DocumentKey {
        key: &name,
        code: &code,
        key_code: event.key_code(),
        modifiers: map::key_modifiers(event),
        is_alt_graph: event.get_modifier_state("AltGraph"),
        is_repeat: event.repeat(),
    };
    let convention = crate::keyboard::keyboard_convention();
    let modifiers = reported.modifiers(convention);
    if reported.is_modifier() {
        if !reported.is_repeat {
            push([Event::ModifiersChanged { modifiers }], at);
        }
        // A Mac never says that a key held under Command came up.
        let is_command_up = !pressed && name == "Meta" && !modifiers.is_meta;
        if is_command_up && convention == KeyboardConvention::Mac {
            let_go(modifiers, at);
        }
        return;
    }
    let read = reported.press(convention);
    // A key with no physical key behind it — an on-screen keyboard's, an input method's, one a script dispatched — has nothing to pair by, and pairing it by the empty `code` read every later one as the first.
    let has_code = !code.is_empty();
    let paired = match (read, pressed) {
        (Some(press), true) if has_code => KEYS.with(|keys| keys.borrow_mut().press(code, press)),
        (read, false) if has_code => {
            let typed = read.as_ref().map(|press| press.key.clone());
            let Some(key) = KEYS.with(|keys| keys.borrow_mut().release(&code, typed)) else {
                return;
            };
            let press =
                read.unwrap_or_else(|| KeyPress::typed(key.clone()).with_modifiers(modifiers));
            PairedPress {
                lost: None,
                press: KeyPress { key, ..press },
            }
        }
        (Some(press), _) => PairedPress { lost: None, press },
        (None, _) => return,
    };
    let PairedPress { lost, press } = paired;
    let press = press.with_delivery(delivery);
    let key = press.key.clone();
    let tab = key == Key::Named(NamedKey::Tab);
    let leaves = owns_keyboard && tab && {
        let leaves = TAB_LEAVES.with(std::cell::Cell::get);
        if modifiers.is_shift {
            leaves.backward
        } else {
            leaves.forward
        }
    };
    let kept = CONSUMED_KEYS.with(std::cell::Cell::get);
    let focused = match owns_keyboard {
        true => map::OWNED_KEYBOARD_KEEPS | kept.focused,
        false => kept_by_target(event),
    };
    let keys = focused | kept.commands;
    if !leaves && platform_core::consumes(keys, &press, convention) {
        event.prevent_default();
    }
    // The browser walks its own Tab order here, and reports where it landed as focus; delivered as a key too, the app would walk its own order a second step.
    if tab && (leaves || !keys.contains(platform_core::ConsumedKeys::TAB)) {
        return;
    }
    let event = if pressed {
        Event::KeyPressed(press)
    } else {
        Event::KeyReleased { key, modifiers }
    };
    let lost = lost.map(|key| Event::KeyReleased { key, modifiers });
    push(
        [Event::ModifiersChanged { modifiers }]
            .into_iter()
            .chain(lost)
            .chain([event]),
        at,
    );
}

/// Reports every key down as let go, where their releases will not come.
fn let_go(modifiers: ModifiersState, at: web_time::Instant) {
    let keys = KEYS.with(|keys| keys.borrow_mut().release_all());
    if keys.is_empty() {
        return;
    }
    push(
        keys.into_iter()
            .map(|key| Event::KeyReleased { key, modifiers }),
        at,
    );
}

/// The keys the element a key was sent to keeps, as the document backend wrote them on it. Nothing for an element that declared none: the host itself, or anything that is not a Telar box.
fn kept_by_target(event: &web_sys::KeyboardEvent) -> platform_core::ConsumedKeys {
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| {
            element.get_attribute(platform_core::consumed_keys::CONSUMED_KEYS_ATTRIBUTE)
        })
        .map(|names| platform_core::ConsumedKeys::from_names(&names))
        .unwrap_or_default()
}

fn install_frame_callback(host: &web_sys::HtmlElement) {
    let callback = Closure::<dyn FnMut()>::new(move || {
        FRAME.with(|frame| frame.borrow_mut().scheduled = false);
        turn();
    });
    let wake = Closure::<dyn FnMut()>::new(move || {
        FRAME.with(|frame| frame.borrow_mut().timeout = None);
        request_frame();
    });
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        frame.callback = Some(callback);
        frame.wake = Some(wake);
        frame.host = Some(host.clone());
    });
}

/// Asks for the turn `wait` from now: the next frame when that is no further off, otherwise a browser timeout that asks for one then, so a long wait (a notice counting down, a keepalive) costs no frames on the way.
fn request_turn_after(wait: Duration) {
    if wait <= FRAME_INTERVAL {
        request_frame();
        return;
    }
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        let Some(wake) = frame.wake.as_ref() else {
            return;
        };
        // Rounded up: a timeout firing a fraction early would find nothing due and only ask again.
        let millis = i32::try_from(wait.as_micros().div_ceil(1000)).unwrap_or(i32::MAX);
        if let Ok(handle) = dom::window().set_timeout_with_callback_and_timeout_and_arguments_0(
            wake.as_ref().unchecked_ref(),
            millis,
        ) {
            frame.timeout = Some(handle);
        }
    });
}

/// Drops the timeout an earlier turn left behind: every turn works out its own wait.
fn cancel_pending_timeout() {
    if let Some(handle) = FRAME.with(|frame| frame.borrow_mut().timeout.take()) {
        dom::window().clear_timeout_with_handle(handle);
    }
}

/// Whether what is queued asks the app to copy.
fn asks_to_copy() -> bool {
    fn is_copy(event: &Event) -> bool {
        match event {
            Event::Copy => true,
            Event::InSurface { event, .. } => is_copy(event),
            _ => false,
        }
    }
    QUEUE.with(|queue| queue.borrow().iter().any(|(event, _)| is_copy(event)))
}

/// One pass of the loop: drain what arrived, draw, and decide whether another is due.
///
/// The app is taken out of its cell for the duration, so a listener the browser dispatches synchronously from inside a frame finds nothing to re-enter and simply queues its event for the next one.
fn turn() {
    let Some(mut app) = APP.with(|app| app.borrow_mut().take()) else {
        return;
    };

    cancel_pending_timeout();
    app.handler.new_events();
    if app
        .day
        .as_ref()
        .is_some_and(crate::preferences::Day::has_ended)
    {
        app.day = crate::preferences::Day::now();
        app.handler.on_event(
            Event::SystemPreferencesChanged {
                preferences: crate::preferences::read(),
            },
            app.window.now(),
            &app.window,
        );
    }

    let measured = app.window.measure();
    if measured.scale {
        app.handler.on_event(
            Event::ScaleFactorChanged {
                scale_factor: app.window.scale_factor(),
            },
            app.window.now(),
            &app.window,
        );
    }
    if measured.size {
        // The logical size, not the device one: what this drives is layout, which works in CSS pixels.
        let (width, height) = app.window.logical_size();
        app.handler.on_event(
            Event::WindowResized { width, height },
            app.window.now(),
            &app.window,
        );
        // A rotation moves the notch and a resize is the only word of it the page gets.
        let insets = dom::safe_area_insets();
        if SAFE_AREA.replace(Some(insets)) != Some(insets) {
            app.handler.on_event(
                Event::SafeAreaChanged { insets },
                app.window.now(),
                &app.window,
            );
        }
    }

    let events = QUEUE.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
    for (event, at) in events {
        app.handler.on_event(event, at, &app.window);
    }

    app.handler.on_redraw(&app.window);
    let next_turn = app
        .handler
        .about_to_wait()
        .map(|deadline| deadline.saturating_duration_since(app.window.now()))
        .into_iter()
        .chain(app.day.as_ref().map(crate::preferences::Day::left))
        .min();

    if app.handler.take_exit_request() {
        app.handler.on_leaving();
        app.handler.on_suspend();
        return;
    }

    if LEAVING.take() {
        app.handler.on_leaving();
    }
    APP.with(|slot| *slot.borrow_mut() = Some(app));
    if let Some(wait) = next_turn {
        request_turn_after(wait);
    }
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        let idle = !frame.scheduled;
        frame.show_idle(idle);
    });
}

/// Whether the keyboard is already somewhere in the app.
fn focus_is_inside(host: &web_sys::HtmlElement) -> bool {
    dom::document()
        .active_element()
        .is_some_and(|active| host.contains(Some(active.as_ref())))
}

/// Captures the pointer once a press has traveled past the tap slop, so a drag that leaves the element keeps arriving — which is what a slider or a resize handle needs.
///
/// Never while the browser selects text by the stroke: it stops the selection where a capture finds it.
///
/// Not at the press itself: a captured pointer's `click` goes to the host rather than to what was pressed, so a document's `<a>` would never be activated by the browser, and neither would any other native control.
fn capture_once_dragging(host: &web_sys::HtmlElement, event: &web_sys::PointerEvent) {
    let Some(held) = PRESSED.with(|pressed| pressed.get()) else {
        return;
    };
    let (dx, dy) = (
        event.client_x() as f32 - held.from.0,
        event.client_y() as f32 - held.from.1,
    );
    if held.stroke == Stroke::Tap
        && held.id == event.pointer_id()
        && dx * dx + dy * dy > platform_core::TAP_SLOP * platform_core::TAP_SLOP
    {
        hold_as(held, Stroke::Captured);
        let _ = host.set_pointer_capture(held.id);
    }
}

/// Leaves the pointer held down to the browser, which begins to select text by its stroke.
fn leave_to_selection(host: &web_sys::HtmlElement) {
    let Some(held) = PRESSED.with(|pressed| pressed.get()) else {
        return;
    };
    if held.stroke == Stroke::Captured {
        let _ = host.release_pointer_capture(held.id);
    }
    hold_as(held, Stroke::SelectsText);
}

fn hold_as(held: HeldPointer, stroke: Stroke) {
    PRESSED.with(|pressed| pressed.set(Some(HeldPointer { stroke, ..held })));
}
