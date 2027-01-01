//! What a window is, what drives one, and the traits a backend implements to supply both.

use serde::Deserialize;

use crate::{AppId, Event, PlatformError};

/// A window option spelled in a way none of its values is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownWindowOption {
    /// The text that was given.
    pub value: String,
    /// The values that are accepted, as a sentence names them.
    pub expected: String,
}

impl std::fmt::Display for UnknownWindowOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "unknown value `{}`, expected {}",
            self.value, self.expected
        )
    }
}

impl std::error::Error for UnknownWindowOption {}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
/// How a window goes fullscreen, or that it does not.
pub enum FullscreenMode {
    /// Not fullscreen.
    #[default]
    Disabled,
    /// Fills the monitor without taking over its video mode.
    Borderless,
    /// Takes over the monitor's video mode; a backend that cannot switch modes shows it as [`Borderless`](Self::Borderless).
    Exclusive,
}

impl FullscreenMode {
    /// Every mode, in declaration order.
    pub const ALL: [Self; 3] = [Self::Disabled, Self::Borderless, Self::Exclusive];

    /// The word that spells this mode in text, the one [`parse`](Self::parse) accepts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Borderless => "borderless",
            Self::Exclusive => "exclusive",
        }
    }

    /// The mode spelled `word`, or an [`UnknownWindowOption`] when no mode is.
    pub fn parse(word: &str) -> Result<Self, UnknownWindowOption> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.as_str() == word)
            .ok_or_else(|| UnknownWindowOption {
                value: word.to_string(),
                expected: "`disabled`, `borderless` or `exclusive`".to_string(),
            })
    }
}

impl TryFrom<String> for FullscreenMode {
    type Error = UnknownWindowOption;

    fn try_from(word: String) -> Result<Self, Self::Error> {
        Self::parse(&word)
    }
}

/// The pointer shape over a window. In a modeler the cursor *is* the mode indicator — whether the next press orbits, resizes a panel or places a point — so the set covers the gestures a desktop app arms rather than the platform's full catalog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    /// The platform's ordinary arrow.
    #[default]
    Default,
    /// Over something clickable.
    Pointer,
    /// Over a target being aimed at — placing a point, picking an entity.
    Crosshair,
    /// Over a surface that can be dragged.
    Grab,
    /// While dragging it.
    Grabbing,
    /// Over a vertical splitter (drag left/right).
    ColResize,
    /// Over a horizontal splitter (drag up/down).
    RowResize,
    /// Over a handle that resizes or scrubs along the horizontal axis.
    EwResize,
    /// Over a handle that resizes along the vertical axis.
    NsResize,
    /// Over a handle that resizes along the top-left to bottom-right diagonal.
    NwseResize,
    /// Over a handle that resizes along the top-right to bottom-left diagonal.
    NeswResize,
    /// Over a handle that moves freely in both axes.
    Move,
    /// Over a text field.
    Text,
    /// Over a target that refuses the current gesture.
    NotAllowed,
    /// While something is in flight.
    Wait,
}

/// The edge or corner of a window an interactive resize pulls, for a window drawn without decorations to be resized by handles of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowEdge {
    /// The top edge.
    North,
    /// The bottom edge.
    South,
    /// The right edge.
    East,
    /// The left edge.
    West,
    /// The top-right corner.
    NorthEast,
    /// The top-left corner.
    NorthWest,
    /// The bottom-right corner.
    SouthEast,
    /// The bottom-left corner.
    SouthWest,
}

impl WindowEdge {
    /// Every edge and corner, in declaration order.
    pub const ALL: [Self; 8] = [
        Self::North,
        Self::South,
        Self::East,
        Self::West,
        Self::NorthEast,
        Self::NorthWest,
        Self::SouthEast,
        Self::SouthWest,
    ];

    /// The pointer shape over a handle that pulls this edge.
    pub fn cursor(self) -> Cursor {
        match self {
            Self::North | Self::South => Cursor::NsResize,
            Self::East | Self::West => Cursor::EwResize,
            Self::NorthWest | Self::SouthEast => Cursor::NwseResize,
            Self::NorthEast | Self::SouthWest => Cursor::NeswResize,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
/// Where a window opens: centered on its monitor, or at absolute coordinates. Spelled `"centered"` or `"<x>,<y>"` in text.
pub enum WindowPosition {
    /// On the monitor's center.
    #[default]
    Centered,
    /// With its top-left corner at `(x, y)` in physical pixels of the desktop.
    At(i32, i32),
}

impl WindowPosition {
    const CENTERED: &str = "centered";

    /// The text that spells this position, the one [`parse`](Self::parse) accepts.
    pub fn encode(self) -> String {
        match self {
            Self::Centered => Self::CENTERED.to_string(),
            Self::At(x, y) => format!("{x},{y}"),
        }
    }

    /// The position spelled `text`, or an [`UnknownWindowOption`] when none is.
    pub fn parse(text: &str) -> Result<Self, UnknownWindowOption> {
        if text == Self::CENTERED {
            return Ok(Self::Centered);
        }
        text.split_once(',')
            .and_then(|(x, y)| Some(Self::At(x.trim().parse().ok()?, y.trim().parse().ok()?)))
            .ok_or_else(|| UnknownWindowOption {
                value: text.to_string(),
                expected: format!("`{}` or `<x>,<y>`", Self::CENTERED),
            })
    }
}

impl TryFrom<String> for WindowPosition {
    type Error = UnknownWindowOption;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

#[derive(Debug, Clone)]
/// What a window is opened with: its title, size, decorations and transparency.
pub struct WindowConfig {
    /// The title it opens with, `None` when the configuration names none and the window is untitled.
    pub title: Option<String>,
    /// The id of the application it belongs to, which the system groups its windows, finds its icon and matches its rules by, or `None` when the configuration names none: the window's application id on Wayland, and its class on X11 and Windows.
    pub app_id: Option<AppId>,
    /// The width of the window's content area, in logical pixels.
    pub width: u32,
    /// The height of the window's content area, in logical pixels.
    pub height: u32,
    /// The smallest content size the user may resize to, in logical pixels, or `None` for no minimum.
    pub min_size: Option<(u32, u32)>,
    /// The largest content size the user may resize to, in logical pixels, or `None` for no maximum.
    pub max_size: Option<(u32, u32)>,
    /// Whether the user may resize the window.
    pub is_resizable: bool,
    /// Whether the window system draws a title bar and borders around it.
    pub has_decorations: bool,
    /// Whether the window is created with an alpha channel, so what it leaves undrawn shows what is behind it.
    pub is_transparent: bool,
    /// Whether and how the window opens fullscreen.
    pub fullscreen: FullscreenMode,
    /// Where the window opens.
    pub position: WindowPosition,
    /// Whether the window stays above others.
    pub is_always_on_top: bool,
}

impl WindowConfig {
    /// This configuration, titled `fallback` when it names no title of its own.
    pub fn titled_or(mut self, fallback: &str) -> Self {
        self.title.get_or_insert_with(|| fallback.to_owned());
        self
    }

    /// This configuration, belonging to the application `id` when it names none itself.
    pub fn belonging_to_or(mut self, id: AppId) -> Self {
        self.app_id.get_or_insert(id);
        self
    }

    /// The title the window shows: its own, or none.
    pub fn shown_title(&self) -> &str {
        self.title.as_deref().unwrap_or_default()
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: None,
            app_id: None,
            width: 800,
            height: 600,
            min_size: None,
            max_size: None,
            is_resizable: true,
            has_decorations: true,
            is_transparent: false,
            fullscreen: FullscreenMode::Disabled,
            position: WindowPosition::Centered,
            is_always_on_top: false,
        }
    }
}

/// A surface a Telar app runs on, from the loop's point of view: how big it is, how to ask it to redraw, and the window-management verbs a custom title bar needs.
///
/// Deliberately says nothing about how it is *drawn*. A GPU or CPU renderer needs `raw-window-handle` handles out of whatever is behind this, but that is a requirement of those renderers — stated where they are built (`telar::backend::SurfaceWindow`) — and not of every backend that can host an app. A terminal, or a canvas someone else owns, has no such handles and should not have to invent an error to return.
pub trait Window {
    /// The width of the surface in physical pixels; divide by [`scale_factor`](Self::scale_factor) for logical pixels.
    fn width(&self) -> u32;
    /// The height of the surface in physical pixels; divide by [`scale_factor`](Self::scale_factor) for logical pixels.
    fn height(&self) -> u32;
    /// Asks for a frame, which arrives as [`EventHandler::on_redraw`]; may be called repeatedly before it does.
    fn request_redraw(&self);
    /// The platform's time now, on the timeline its loop wakes by: what the runner moves the app's clock to before it hands the app an event or a frame. A window on a display reads the system's monotonic clock; a scripted one reads the time its script has let pass.
    fn now(&self) -> web_time::Instant;
    /// The time of day the platform reads now, which the runner moves the app's wall clock to beside [`now`](Self::now). A scripted window reads a fixed date plus the time its script has let pass.
    fn wall_now(&self) -> web_time::SystemTime;
    /// The number of physical pixels in one logical pixel; defaults to `1.0`.
    fn scale_factor(&self) -> f64 {
        1.0
    }
    /// Begins an OS-driven interactive move (drag the window by a custom title bar). Must be called while the pointer button that started the drag is still pressed. No-op on backends without a movable top-level window (layer-shell surfaces, headless).
    fn drag_window(&self) {}
    /// Begins an OS-driven interactive resize pulling `edge`, for a window drawn without decorations to be resized by handles of its own. Must be called while the pointer button that started the drag is still pressed. No-op where unsupported.
    fn drag_resize_window(&self, _edge: WindowEdge) {}
    /// Shows (`true`) or hides (`false`) the title bar and borders the window system draws around the window. No-op where unsupported.
    fn set_decorations(&self, _decorated: bool) {}
    /// Minimizes (`true`) or restores (`false`) the window. No-op where unsupported.
    fn set_minimized(&self, _minimized: bool) {}
    /// Maximizes (`true`) or restores (`false`) the window. No-op where unsupported.
    fn set_maximized(&self, _maximized: bool) {}
    /// Whether the window is currently maximized. Defaults to `false` where unsupported.
    fn is_maximized(&self) -> bool {
        false
    }
    /// Updates the OS window title. No-op where unsupported.
    fn set_title(&self, _title: &str) {}
    /// Brings the window to the front and requests input focus. No-op where unsupported or where the window manager forbids programmatic activation (e.g. some Wayland compositors).
    fn focus_window(&self) {}
    /// Sets the pointer shape over this window. No-op where unsupported (headless).
    fn set_cursor(&self, _cursor: Cursor) {}
    /// Tells the window that a field holds the keyboard and where its caret is, so an input method composes into it and opens its candidates beside the caret; `None` when no field does, which leaves every key a plain key. Called when the answer changes. No-op where the platform composes text itself (a terminal) or finds the caret elsewhere (a document, which reads it off the field's element).
    fn set_ime_target(&self, _input: Option<crate::ImeTarget>) {}
    /// Raises the on-screen keyboard for the field last given to [`set_ime_target`](Self::set_ime_target): called as a field takes the keyboard and each time the person taps the one that holds it, never for a caret that moved, so a keyboard the person put away stays away until they ask for it. No-op where there is no such keyboard, or where the platform raises it by itself.
    fn raise_keyboard(&self) {}
    /// Tells the window whether the ground the application draws on is light or dark, called when the answer changes: what the system draws over the edges of the application, such as a phone's clock and icons, is drawn in the other to be read. No-op where the system draws nothing over it.
    fn set_ground_scheme(&self, _scheme: crate::ColorScheme) {}
    /// Tells the window which of Tab and Shift+Tab would leave the application now, called when the answer changes. A window whose platform decides about a Tab before the application has seen it needs this to hand the key to whatever lies around; the default does nothing.
    fn set_tab_leaves(&self, _leaves: crate::TabLeaves) {}
    /// Tells the window which keys and chords the application keeps from its host now, called when the answer changes: what the focused control keeps and what its shortcut tables answer wherever focus is. A window whose platform decides whether to keep a key from its host before the application has seen it keeps the shortcuts' wherever focus is, and the focused control's where it cannot ask that control itself; the default does nothing.
    fn set_consumed_keys(&self, _kept: crate::SurfaceConsumedKeys) {}
    /// A handle that asks this window for a frame, usable from any thread.
    ///
    /// `None` where a window cannot hand one out: a browser surface redraws through a callback that never leaves the thread that registered it. Such a platform installs a process-global [`set_loop_waker`](crate::set_loop_waker) instead, which is what the runtime prefers anyway. A window that is `Clone + Send + Sync` answers this with [`window_waker`].
    fn redraw_waker(&self) -> Option<std::sync::Arc<dyn Fn() + Send + Sync>> {
        None
    }

    /// Starts an OS drag from the stroke under way; `false` where none began, which the runner reports as [`DragOutcome::NotStarted`](crate::DragOutcome::NotStarted).
    fn start_drag(&self, _drag: crate::OutgoingDrag) -> bool {
        false
    }

    /// What this window takes a drop under at the point the drag last hovered; `None` refuses.
    fn answer_drag(&self, _answer: Option<crate::DropAnswer>) {}

    /// Whether the app holds [unsaved work](crate::WindowCommand::HoldUnload), for a platform that ends the app without asking it: a browser then asks the person itself. No-op where the platform asks the app through [`on_close_requested`](EventHandler::on_close_requested).
    fn hold_unload(&self, _is_held: bool) {}

    /// Whether back has [something to answer in the app](crate::WindowCommand::SetBackHandled), for a platform that shows where back goes while the gesture is made. No-op where the platform hands the app every back, through [`on_back`](EventHandler::on_back).
    fn set_back_handled(&self, _is_handled: bool) {}

    /// Shows (`true`) or hides (`false`) the icon of the drag under way beside the pointer. No-op where the platform draws none.
    fn show_drag_icon(&self, _shown: bool) {}

    /// Whether this window renders to an offscreen target with no on-screen surface (its raw handles are unavailable). A handler must build a windowless renderer for it — a windowed renderer would fail to create a surface. Defaults to `false` (an on-screen window).
    fn is_offscreen(&self) -> bool {
        false
    }

    /// Defaults to `false` — the safe answer unless the window system guarantees retained contents; X11 without a compositor and Win32 without DWM leave a region another window uncovers for the app to repaint.
    fn retains_presented_contents(&self) -> bool {
        false
    }
}

/// The obvious [`Window::redraw_waker`] for a window that can be cloned and shared: one that keeps the window alive and asks it for a frame.
pub fn window_waker<W: Window + Clone + Send + Sync + 'static>(
    window: &W,
) -> std::sync::Arc<dyn Fn() + Send + Sync> {
    let window = window.clone();
    std::sync::Arc::new(move || window.request_redraw())
}

/// What drives one surface: presented on resume, fed events, asked for frames, released on suspend, and gone when dropped.
pub trait EventHandler<W: Window> {
    /// Starts presenting on `window`: the UI is built on the first resume and kept by every later one. `false` means nothing can present on it.
    fn on_resume(&mut self, window: &W) -> bool;
    /// Handles an event the surface reported, between [`new_events`](Self::new_events) and [`about_to_wait`](Self::about_to_wait). `at` is when it happened, on the timeline of [`Window::now`]: the platform's own stamp where its source carries one, and otherwise the moment the platform read it.
    fn on_event(&mut self, event: Event, at: web_time::Instant, window: &W);
    /// Draws a frame onto `window`, after [`Window::request_redraw`] or when the platform needs the surface repainted.
    fn on_redraw(&mut self, window: &W);
    /// Releases the renderer and window but keeps the UI and its state, so a later [`on_resume`](Self::on_resume) shows it again as it was.
    fn on_suspend(&mut self) {}
    /// The application may not run again, so what has to outlive it is written before this returns. Called by the platform as it learns of it, outside of any other call to a handler and never through the events: as a page is hidden, as a phone puts the application away, as the last window closes, as the process is asked to end from outside where [`Termination`](crate::Termination) has the loop answer. Once for the application, on any of its handlers, and as often as it may be the last time.
    fn on_leaving(&mut self) {}

    /// The window's accessibility tree as it stands, for the platform to hand to whatever is listening.
    ///
    /// Asked for on demand rather than pushed every frame, because on every desktop accessibility API the answer is only wanted while an assistive technology is attached — which is almost never. A handler with no tree to describe leaves it empty and the platform publishes nothing.
    fn accessibility(&self) -> Vec<crate::AccessNode> {
        Vec::new()
    }

    /// The surface's own language — what [`AccessNode::lang`](crate::AccessNode) means by "the surface's own" when a node carries none. `None` where nothing has said, which leaves the platform's accessibility root with no language claim at all rather than a wrong one.
    fn root_language(&self) -> Option<semantics_core::LocaleTag> {
        None
    }

    /// A screen reader asked a control to do something — `id` being the one the handler put in [`AccessNode::id`](crate::AccessNode::id).
    ///
    /// Routed to the same focus and press the keyboard reaches, deliberately: a second activation path is a second thing to keep correct, and it is always the one nobody is testing that rots.
    fn on_accessibility_action(&mut self, _id: crate::AccessId, _action: crate::AccessAction) {}
    /// The user asked to go back — Android's back button or gesture, a mouse's back button — and whether anything went back.
    ///
    /// `false` hands the gesture back to the platform, to do what back means there for an app with nowhere left to go: Android sends the task to the background. Defaults to `false`.
    fn on_back(&mut self, _window: &W) -> bool {
        false
    }
    /// Someone asked for the window to close from outside the app, by the button the window system draws, a shortcut of the system's or Ctrl+C in a terminal, and whether it closes now.
    ///
    /// `false` where the app keeps it open while it asks a person about work they would lose; once they choose to go, [`take_exit_request`](Self::take_exit_request) says so. Defaults to `true`, there being nobody to ask.
    fn on_close_requested(&mut self, _window: &W) -> bool {
        true
    }
    /// Rebuilds this handler's UI from its app, on the surface it is already running on.
    ///
    /// For a backend whose surfaces outlive the state they were built from — a shell whose bars are described by a config file the user edits — this is the difference between a reload and a restart: the window, its renderer and its place on screen are kept, and only the tree is built again. A handler with no tree to rebuild leaves it a no-op.
    fn remount(&mut self, _window: &W) {}
    /// Makes the next [`on_redraw`](Self::on_redraw) reach the compositor even though nothing in the UI changed, for a backend holding surface state that only the commit of a presented frame applies.
    fn owe_presentation(&mut self) {}
    /// Lets the next [`on_redraw`](Self::on_redraw) draw however soon it comes after the last one, for a run whose time stands still between frames and so never leaves the budget a handler paces them by.
    fn allow_frame(&mut self) {}
    /// Called by the platform at the start of each event-loop iteration, before dispatching any events. Pairs with [`about_to_wait`](Self::about_to_wait) to bracket all event processing within a reactive batch.
    fn new_events(&mut self) {}
    /// Called by the platform after all events in the iteration have been dispatched, before idling. Must close the reactive batch opened by [`new_events`](Self::new_events); returning `Some(deadline)`, on the timeline of [`Window::now`], wakes the loop then, and `None` sleeps until something else wakes it. Pairs with [`new_events`](Self::new_events) — the platform guarantees these are called in matching pairs for each iteration.
    fn about_to_wait(&mut self) -> Option<web_time::Instant> {
        None
    }
    /// Whether the handler asked to close this window (e.g. a custom title-bar close button pushed [`crate::WindowCommand::Close`]). The platform polls this after each dispatch; `true` exits the window's run loop. Implementations clear the request when returning `true`. Defaults to `false`.
    fn take_exit_request(&mut self) -> bool {
        false
    }
    /// The most recently rendered frame as premultiplied RGBA8888, if this handler renders to an offscreen target. Windowed handlers present to the screen and return `None`; an offscreen backend (e.g. [`Platform`] running headless) uses this to capture pixels after driving frames. Defaults to `None`.
    fn last_frame_rgba(&self) -> Option<Vec<u8>> {
        None
    }
    /// The laid-out rects of this handler's pointer targets, in logical surface coordinates.
    ///
    /// A backend that carves a surface's input region from its content — a click-through overlay that must still take input over its own cards — needs these, and **cannot read them itself**: they live in the handler's per-surface world, which is only active inside the handler's own calls. Read from outside, the ambient world answers instead, and it is always empty — which a backend then applies as "this surface takes no input anywhere".
    ///
    /// Defaults to empty, which is the honest answer for a handler that owns no surface world.
    fn interactive_rects(&self) -> Vec<geometry_core::Rect> {
        Vec::new()
    }
}

// Lets a multi-surface runner hold heterogeneous handlers in one map behind a single `Box<dyn EventHandler>`, without the low-level runner naming the concrete handler type.
impl<W: Window> EventHandler<W> for Box<dyn EventHandler<W>> {
    fn on_resume(&mut self, window: &W) -> bool {
        (**self).on_resume(window)
    }
    fn on_event(&mut self, event: Event, at: web_time::Instant, window: &W) {
        (**self).on_event(event, at, window)
    }
    fn on_redraw(&mut self, window: &W) {
        (**self).on_redraw(window)
    }
    fn on_suspend(&mut self) {
        (**self).on_suspend()
    }
    fn on_leaving(&mut self) {
        (**self).on_leaving()
    }
    fn accessibility(&self) -> Vec<crate::AccessNode> {
        (**self).accessibility()
    }
    fn root_language(&self) -> Option<semantics_core::LocaleTag> {
        (**self).root_language()
    }
    fn on_accessibility_action(&mut self, id: crate::AccessId, action: crate::AccessAction) {
        (**self).on_accessibility_action(id, action)
    }
    fn on_back(&mut self, window: &W) -> bool {
        (**self).on_back(window)
    }
    fn on_close_requested(&mut self, window: &W) -> bool {
        (**self).on_close_requested(window)
    }
    fn remount(&mut self, window: &W) {
        (**self).remount(window)
    }
    fn owe_presentation(&mut self) {
        (**self).owe_presentation()
    }
    fn allow_frame(&mut self) {
        (**self).allow_frame()
    }
    fn new_events(&mut self) {
        (**self).new_events()
    }
    fn about_to_wait(&mut self) -> Option<web_time::Instant> {
        (**self).about_to_wait()
    }
    fn take_exit_request(&mut self) -> bool {
        (**self).take_exit_request()
    }
    fn last_frame_rgba(&self) -> Option<Vec<u8>> {
        (**self).last_frame_rgba()
    }
    fn interactive_rects(&self) -> Vec<geometry_core::Rect> {
        (**self).interactive_rects()
    }
}

/// A backend that opens one window and runs its event loop.
pub trait Platform {
    /// The window this backend hands to each handler.
    type Window: Window;
    /// Where this platform keeps the app's address: a browser's session history, the intent an activity was started with, a history declared for a headless run. `None` where it keeps none. Asked once, before [`run`](Self::run).
    fn location_source(&mut self) -> Option<Box<dyn crate::LocationSource>> {
        None
    }
    /// What the surface this platform shows is like, which the tree on it is built against: its grid, whose keyboard the person at it has, whether its wheel glides and what Tab past an end of the app's focus order does. Asked once, before [`run`](Self::run).
    fn surface_conventions(&self) -> crate::SurfaceConventions {
        crate::SurfaceConventions::default()
    }
    /// Runs `handler` until the app closes.
    ///
    /// `'static` because a platform is allowed to *keep* the handler rather than drive it to completion before returning: a browser owns its own loop, so the run there mounts the app onto it and returns while the app carries on inside callbacks the platform registered.
    fn run<H: EventHandler<Self::Window> + 'static>(
        self,
        config: WindowConfig,
        handler: H,
    ) -> Result<(), PlatformError>;
}

/// Identifies one surface within a [`MultiSurfacePlatform`] run. Assigned by the platform (e.g. one per monitor for a desktop shell). Opaque and cheap to copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SurfaceId(pub u64);

/// A platform that drives **N** independent surfaces from a single run, each with its own [`EventHandler`] — the seam a multi-window app or a desktop shell (a bar/OSD/notification per monitor) needs. It is separate from [`Platform`] so the single-surface contract and every existing single-window entry point stay exactly as they are.
///
/// The handler for each surface is produced by a `factory`, not moved in: this is the *handler-factory* shape, so a factory that builds several surfaces need not clone one app. Every surface shares one UI thread and one reactive runtime (per-surface isolation comes from `ui_core::Surface`), so the factory runs on the UI thread and neither it nor the handler `H` must be `Send`/`Sync` — which lets a `!Send` app (one holding `Rc` state) be produced by the factory.
pub trait MultiSurfacePlatform {
    /// The window this backend hands to each handler.
    type Window: Window;
    /// As [`Platform::surface_conventions`], for every surface this platform shows: asked once, before [`run_surfaces`](Self::run_surfaces).
    fn surface_conventions(&self) -> crate::SurfaceConventions {
        crate::SurfaceConventions::default()
    }
    /// Runs every surface in `surfaces` (each an `(id, config)` pair), building its handler via `factory(id)`. Blocks until all surfaces have closed.
    fn run_surfaces<H, F>(
        self,
        surfaces: Vec<(SurfaceId, WindowConfig)>,
        factory: F,
    ) -> Result<(), PlatformError>
    where
        H: EventHandler<Self::Window> + 'static,
        F: Fn(SurfaceId) -> H + 'static;
}

#[cfg(test)]
#[path = "window.test.rs"]
mod tests;
