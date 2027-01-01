//! A window with no window behind it: a size, a scale factor and nothing to present to.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use platform_core::{ColorScheme, Cursor, DropAnswer, ImeTarget, OutgoingDrag, SurfaceId, Window};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use crate::{HeadlessClock, HeadlessSeat};

/// Every title a [`HeadlessWindow`] was given, oldest first. Shared, because the window is made inside a run that yields nothing back: a caller hands one in with [`HeadlessPlatform::record_titles_into`](crate::HeadlessPlatform::record_titles_into) and reads it after the run returns.
pub type TitleSink = Arc<Mutex<Vec<String>>>;

/// The one canonical offscreen window marker. It implements [`platform_core::Window`], so a single type satisfies both the renderer bound (which needs only the raw-window-handle traits) and the platform bound (`Window`). Its handles are always [`HandleError::Unavailable`] — there is no surface — so a renderer built against it must use its `new_headless` constructor, and `AppHandler` detects the unavailable handle to build an offscreen renderer. `request_redraw` only wakes a run sleeping through an idle frame: [`crate::HeadlessPlatform`] drives frames explicitly rather than through a windowing system's redraw queue.
///
/// This replaces the ad-hoc `HeadlessWindow` that lived in `renderer-hardware` and the per-test `struct Fake;` markers that renderer tests each defined for themselves.
#[derive(Clone)]
pub struct HeadlessWindow {
    inner: Arc<Inner>,
}

struct Inner {
    width: AtomicU32,
    height: AtomicU32,
    scale_factor: f64,
    cursor: Mutex<Cursor>,
    title: Mutex<String>,
    titles: Mutex<Option<TitleSink>>,
    maximized: AtomicBool,
    decorated: AtomicBool,
    ime_target: Mutex<Option<ImeTarget>>,
    keyboard_raised: AtomicBool,
    ground_scheme: Mutex<Option<ColorScheme>>,
    seat: Mutex<Option<(HeadlessSeat, SurfaceId)>>,
    clock: Mutex<HeadlessClock>,
    wake: Mutex<Arc<Wake>>,
}

/// Whether something asked the run for a frame since it last looked, as work finishing on another thread does through the window's waker.
#[derive(Default)]
pub(crate) struct Wake {
    asked: Mutex<bool>,
    told: Condvar,
}

impl Wake {
    fn ask(&self) {
        *lock(&self.asked) = true;
        self.told.notify_all();
    }

    /// Sleeps as an idle loop does, until something asks for a frame, for at most `patience` of real time: what it waits on is another thread.
    pub(crate) fn sleep(&self, patience: Duration) {
        let asked = lock(&self.asked);
        let (mut asked, _) = self
            .told
            .wait_timeout_while(asked, patience, |asked| !*asked)
            .unwrap_or_else(PoisonError::into_inner);
        *asked = false;
    }
}

impl HeadlessWindow {
    /// A logical `width`×`height` offscreen surface at scale 1.0.
    pub fn new(width: u32, height: u32) -> Self {
        Self::with_scale_factor(width, height, 1.0)
    }

    /// Full control over the reported [`Window::scale_factor`].
    pub fn with_scale_factor(width: u32, height: u32, scale_factor: f64) -> Self {
        Self {
            inner: Arc::new(Inner {
                width: AtomicU32::new(width),
                height: AtomicU32::new(height),
                scale_factor,
                cursor: Mutex::new(Cursor::Default),
                title: Mutex::new(String::new()),
                titles: Mutex::new(None),
                maximized: AtomicBool::new(false),
                decorated: AtomicBool::new(true),
                ime_target: Mutex::new(None),
                keyboard_raised: AtomicBool::new(false),
                ground_scheme: Mutex::new(None),
                seat: Mutex::new(None),
                clock: Mutex::new(HeadlessClock::new()),
                wake: Mutex::default(),
            }),
        }
    }

    /// Gives the window a new size, as a user dragging its edge would. Every clone sees it: they are one window.
    pub fn resize(&self, width: u32, height: u32) {
        self.inner.width.store(width, Ordering::Relaxed);
        self.inner.height.store(height, Ordering::Relaxed);
    }

    /// The title last given through [`Window::set_title`]: what a real window's title bar, a tab or a task switcher would show. Empty until one is given.
    pub fn title(&self) -> String {
        lock(&self.inner.title).clone()
    }

    /// Writes every title this window is given into `sink`, oldest first, for a caller that asserts on — or a prerender that reads — what the surface was called.
    pub fn record_titles_into(&self, sink: TitleSink) {
        *lock(&self.inner.titles) = Some(sink);
    }

    /// Whether the window system would draw its title bar and borders, as [`Window::set_decorations`] last left it.
    pub fn is_decorated(&self) -> bool {
        self.inner.decorated.load(Ordering::Relaxed)
    }

    /// The field an input method would compose into, as [`Window::set_ime_target`] last said: where its caret is, or `None` for no field.
    pub fn ime_target(&self) -> Option<ImeTarget> {
        *lock(&self.inner.ime_target)
    }

    /// Whether an on-screen keyboard would be up: raised by [`Window::raise_keyboard`], until no field takes text or it is [put away](Self::put_keyboard_away).
    pub fn is_keyboard_raised(&self) -> bool {
        self.inner.keyboard_raised.load(Ordering::Relaxed)
    }

    /// Puts the on-screen keyboard away, as a person does with its own button: the field keeps the keyboard, and the application is told nothing.
    pub fn put_keyboard_away(&self) {
        self.inner.keyboard_raised.store(false, Ordering::Relaxed);
    }

    /// Whether the application drew on a light ground or a dark one, as [`Window::set_ground_scheme`] last said: what a system draws its clock and icons over. `None` until a frame was drawn.
    pub fn ground_scheme(&self) -> Option<ColorScheme> {
        *lock(&self.inner.ground_scheme)
    }

    /// The time this window reads as [`Window::now`]: its own, starting when it was made, until [`run_on`](Self::run_on) puts it on a run's.
    pub fn clock(&self) -> HeadlessClock {
        lock(&self.inner.clock).clone()
    }

    /// Reads `clock` from now on, as every window of one run reads the same time.
    pub fn run_on(&self, clock: HeadlessClock) {
        *lock(&self.inner.clock) = clock;
    }

    /// What wakes the run this window is on.
    pub(crate) fn wake(&self) -> Arc<Wake> {
        Arc::clone(&lock(&self.inner.wake))
    }

    /// Wakes the run through `wake`, which every window of a run shares.
    pub(crate) fn wake_through(&self, wake: Arc<Wake>) {
        *lock(&self.inner.wake) = wake;
    }

    /// Puts this window on `seat` as `surface`, which is how the seat's script names it.
    pub fn attach_to(&self, seat: HeadlessSeat, surface: SurfaceId) {
        seat.attach(surface);
        *lock(&self.inner.seat) = Some((seat, surface));
    }

    pub(crate) fn seat(&self) -> Option<(HeadlessSeat, SurfaceId)> {
        lock(&self.inner.seat).clone()
    }

    /// The pointer shape last requested through [`Window::set_cursor`], so a test can see what a real window would show.
    pub fn cursor(&self) -> Cursor {
        *self
            .inner
            .cursor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl HasWindowHandle for HeadlessWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl HasDisplayHandle for HeadlessWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl Window for HeadlessWindow {
    fn redraw_waker(&self) -> Option<std::sync::Arc<dyn Fn() + Send + Sync>> {
        Some(platform_core::window_waker(self))
    }

    fn width(&self) -> u32 {
        self.inner.width.load(Ordering::Relaxed)
    }
    fn height(&self) -> u32 {
        self.inner.height.load(Ordering::Relaxed)
    }
    fn request_redraw(&self) {
        lock(&self.inner.wake).ask();
    }
    fn now(&self) -> web_time::Instant {
        lock(&self.inner.clock).now()
    }
    fn wall_now(&self) -> web_time::SystemTime {
        lock(&self.inner.clock).wall_now()
    }
    fn scale_factor(&self) -> f64 {
        self.inner.scale_factor
    }
    fn set_cursor(&self, cursor: Cursor) {
        *self
            .inner
            .cursor
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = cursor;
    }
    fn set_title(&self, title: &str) {
        *lock(&self.inner.title) = title.to_owned();
        if let Some(sink) = lock(&self.inner.titles).as_ref() {
            lock(sink).push(title.to_owned());
        }
    }
    fn set_maximized(&self, maximized: bool) {
        self.inner.maximized.store(maximized, Ordering::Relaxed);
    }
    fn is_maximized(&self) -> bool {
        self.inner.maximized.load(Ordering::Relaxed)
    }
    fn set_decorations(&self, decorated: bool) {
        self.inner.decorated.store(decorated, Ordering::Relaxed);
    }
    fn set_ime_target(&self, input: Option<ImeTarget>) {
        *lock(&self.inner.ime_target) = input;
        if input.is_none() {
            self.put_keyboard_away();
        }
    }
    fn raise_keyboard(&self) {
        self.inner.keyboard_raised.store(true, Ordering::Relaxed);
    }
    fn set_ground_scheme(&self, scheme: ColorScheme) {
        *lock(&self.inner.ground_scheme) = Some(scheme);
    }
    fn is_offscreen(&self) -> bool {
        true
    }
    fn start_drag(&self, drag: OutgoingDrag) -> bool {
        self.seat()
            .is_some_and(|(seat, surface)| seat.start_drag(surface, drag))
    }
    fn answer_drag(&self, answer: Option<DropAnswer>) {
        if let Some((seat, surface)) = self.seat() {
            seat.answer_drag(surface, answer);
        }
    }
    fn show_drag_icon(&self, shown: bool) {
        if let Some((seat, _)) = self.seat() {
            seat.show_drag_icon(shown);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
#[path = "window.test.rs"]
mod tests;
