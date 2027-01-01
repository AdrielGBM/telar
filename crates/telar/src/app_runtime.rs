//! [`AppRuntime`]: the application as the *runner* drives it, which is not the same object an author writes.
//!
//! Everything an application's widgets touch — signals, layout nodes, overlays, the motion registry, the clock, the task queue — lives in a thread-local. In an ordinary build there is one copy of each and the runner can reach them directly. Under `cargo telar dev` the application is a dylib with its **own** copies, and every one of those has to be driven across the boundary instead: the host's `motion::tick` advances an empty registry, the host's `drain_tasks` runs callbacks nobody queued, the host's overlay dispatch consults a registry no widget ever registered in.
//!
//! So there are two runtimes, and the runner drives whichever it was handed: [`LocalApp`] for a tree in this process, `crate::hot::HotApp` for one behind a dylib. This trait is the difference between them.
//!
//! **It is not part of [`App`]**, so the trait an application implements carries only the methods an author writes; nothing here is reachable from application code.

use platform_core::{
    AppContext, ColorScheme, Event, RedrawWaker, SystemPreferences, WindowCommand, WindowConfig,
};
use renderer_core::Color;
use ui_tree::{PanelAnswer, PanelAsk};
use web_time::{Instant, SystemTime};

use crate::app::App;
use crate::tree::{LocalTree, UiTree};

/// The accessibility reading of a frame drawn by a tree in this process, with the color behind it: [`crate::inspect::audit`].
pub type AuditFn = fn(&[renderer_core::DrawCommand], Option<Color>) -> platform_core::AccessAudit;

/// Whether an application of this runtime that clears to `clear` draws on a light ground or a dark one, by which of black and white reads better on it.
pub(crate) fn ground_scheme(clear: Option<Color>) -> ColorScheme {
    let surface = reactive_core::untrack(|| theme_core::use_theme_tokens().surface());
    let ground = clear.map_or(surface, |clear| clear.over(surface));
    match ground.most_readable(&[Color::BLACK, Color::WHITE]) == Color::BLACK {
        true => ColorScheme::Light,
        false => ColorScheme::Dark,
    }
}

/// The application as the runner drives it: mount its tree, and reach the runtime that tree lives in.
///
/// An application does not implement this — it implements [`App`], and [`LocalApp`] adapts one. Implement it directly only to host a tree the runner cannot reach any other way, which in this repository means exactly one thing: a dylib.
///
/// Every method defaults to the answer for a tree in **this** process, so an implementor overrides only what its own runtime makes untrue.
pub trait AppRuntime: 'static {
    /// Mounts the UI and hands the runner the tree it will drive.
    ///
    /// Mounting belongs here rather than to the runner because a tree's segment effects must be created in the same reactive runtime as the signals its `view()` reads. Mount on the wrong side and no subscription is ever established: the tree renders once and then never again on its own.
    fn mount(&mut self) -> Box<dyn UiTree>;

    /// The color the surface is cleared to before each frame, or `None` to keep the backend's own.
    fn clear_color(&self) -> Option<Color>;

    /// Whether the ground this application draws on is light or dark: its [`clear_color`](Self::clear_color), over the `surface` of the theme in force where it clears to none or to one that lets it show.
    fn ground_scheme(&self) -> ColorScheme {
        ground_scheme(self.clear_color())
    }

    /// The window configuration this application asks for, or `None` to keep the runner's own.
    fn window_config(&self) -> Option<WindowConfig>;

    /// Called once per frame before rendering.
    fn on_frame(&mut self, ctx: &mut AppContext);

    /// Why this runtime stopped calling the application, the first time it is asked: a panic it stopped at its boundary, or an answer it could not read. A runtime that reports one runs none of the application's code again, and answers every call as an empty application would. Only a runtime behind a dylib stops: a panic in this process unwinds like any other.
    fn take_stop(&self) -> Option<platform_core::guest::GuestStop> {
        None
    }

    /// Serializes the state this application wants to survive a dylib swap, before its library is unloaded.
    fn hot_snapshot(&self) -> Option<String> {
        None
    }

    /// Hands the snapshot the previous library produced to this one, before its tree mounts.
    fn hot_restore(&self, _blob: &str) {}

    /// Moves the clock of the runtime this application's timers, animations and gestures read to `at`, and its wall clock to `wall`, the runner's times; see [`reactive_core::advance_clock_to`].
    fn advance_clock_to(&self, at: Instant, wall: SystemTime) {
        reactive_core::advance_clock_to(at, wall);
    }

    /// Advances the motion engine this application's animations were registered in to that runtime's clock.
    fn motion_tick(&self) {
        motion_core::tick();
    }

    /// Whether any animation is still in flight.
    fn motion_has_active(&self) -> bool {
        motion_core::has_active()
    }

    /// Whether any region repaints itself outside Telar's knowledge, which is what keeps the frame generation moving while its draw commands do not change.
    fn motion_has_continuous(&self) -> bool {
        motion_core::has_continuous()
    }

    /// Re-lays out any dirtied layout root, so a reactive change is reflected before the frame is composed.
    fn relayout(&self) {
        ui_core::relayout_if_dirty();
    }

    /// Runs `dispatch` inside a reactive batch of the runtime this application's tree lives in, so a handler's write flushes once every borrow taken for `on_event` is released rather than re-running a segment's effect under one, which skips that render and silently drops the segment's subscriptions.
    fn in_event_batch(&self, dispatch: &mut dyn FnMut()) {
        reactive_core::batch(dispatch);
    }

    /// Offers a positioned event to the overlay layer before the widget tree sees it, reporting whether an overlay consumed it.
    fn dispatch_overlays(&self, event: &Event) -> bool {
        ui_core::dispatch_overlays(event) == ui_core::EventResult::Handled
    }

    /// Describes the window to a screen reader from the commands of the last frame, read against the focus and layout registries this application's widgets live in; a tree behind a dylib marks its frame as a [foreign surface](ui_core::ForeignSurface), which reports itself.
    ///
    /// Asked only of a runtime whose type is known, never through the runner's `dyn AppRuntime`, and bounded by `Sized` so it stays out of that vtable: in it, the reading would ship in every build that links the runner.
    fn access_snapshot(
        &self,
        frame: &[renderer_core::DrawCommand],
    ) -> Vec<platform_core::AccessNode>
    where
        Self: Sized,
    {
        ui_core::accessibility::snapshot(frame)
    }

    /// What a screen reader is told about the window that drew `frame` and what the accessibility checks find in it, read against the focus and layout registries this application's widgets live in. `None` where they cannot be read.
    ///
    /// `audit_here` is that reading for a tree in this process, [`crate::inspect::audit`], handed in by the caller rather than named here: every method of this trait is linked wherever an application is, and named here the checker would ship in every build, including the ones whose overlay never asks for it.
    fn access_audit(
        &self,
        frame: &[renderer_core::DrawCommand],
        audit_here: AuditFn,
    ) -> Option<platform_core::AccessAudit> {
        Some(audit_here(frame, self.clear_color()))
    }

    /// The panels registered in the runtime this application's tree lives in, with the one `ask` names described. `None` where they cannot be read.
    ///
    /// `read_here` is that reading for a tree in this process, handed in by the caller, which keeps what the controls in the answer do.
    fn read_panels(
        &self,
        ask: &PanelAsk,
        read_here: &mut dyn FnMut(&PanelAsk) -> PanelAnswer,
    ) -> Option<PanelAnswer> {
        Some(read_here(ask))
    }

    /// Does what the control numbered `action` does in the last answer of [`read_panels`](Self::read_panels), by `press_here` for a tree in this process.
    fn press_panel(&self, action: u32, press_here: &mut dyn FnMut(u32)) {
        press_here(action);
    }

    /// Drains the window-management commands a UI closure queued during dispatch — a title bar's drag, a close button — so the runner can apply them to the OS window.
    fn drain_window_commands(&self) -> Vec<WindowCommand> {
        platform_core::take_window_commands()
    }

    /// Where the field that holds the keyboard has its caret, read against the focus and layout registries this application's widgets live in. See [`ui_core::peek_ime_target`].
    fn ime_target(&self) -> Option<platform_core::ImeTarget> {
        ui_core::peek_ime_target()
    }

    /// Puts the surface being mounted on what its platform says about it, in the worlds this application's widgets live in. See [`ui_core::set_surface_conventions`].
    fn set_surface_conventions(&self, conventions: platform_core::SurfaceConventions) {
        ui_core::set_surface_conventions(conventions);
    }

    /// Puts the surface being mounted on the schemes its configuration states, in the worlds this application's widgets live in. See [`ui_core::set_surface_uri_schemes`].
    fn set_surface_uri_schemes(&self, schemes: &platform_core::UriSchemes) {
        ui_core::set_surface_uri_schemes(schemes.clone());
    }

    /// Which of Tab and Shift+Tab would leave the application now, read against the focus registry this application's widgets live in. See [`ui_core::focus::tab_leaves`].
    fn tab_leaves(&self) -> platform_core::TabLeaves {
        ui_core::focus::tab_leaves()
    }

    /// The keys and chords the application keeps from its host now, its focused control's and its shortcut tables', read against the registries this application's widgets live in. See [`ui_core::peek_surface_consumed_keys`].
    fn consumed_keys(&self) -> platform_core::SurfaceConsumedKeys {
        ui_core::peek_surface_consumed_keys()
    }

    /// Logs the commands that cannot be used as they stand, now that a frame settled. See [`ui_core::report_unusable_commands`].
    fn report_unusable_commands(&self) {
        ui_core::report_unusable_commands();
    }

    /// Reports the user's system preferences into the store [`use_system_preferences`](crate::use_system_preferences) reads, which the theme's `follow_system_scheme` and the motion engine follow from there.
    fn set_system_preferences(&self, preferences: &SystemPreferences) {
        preferences_core::set_system_preferences(preferences.clone());
    }

    /// Reports how big the surface being driven is into the store [`use_surface_size`](crate::use_surface_size) reads and the layout pass resolves surface fractions against.
    fn set_surface_size(&self, size: geometry_core::Size) {
        ui_core::set_surface_size(size);
    }

    /// Reports how many device pixels one logical unit of the surface being driven covers into the store [`use_surface_scale_factor`](crate::use_surface_scale_factor) reads.
    fn set_surface_scale_factor(&self, factor: f32) {
        ui_core::set_surface_scale_factor(factor);
    }

    /// Reports how far in from each edge the system keeps the surface for itself into the store [`use_safe_area_insets`](crate::use_safe_area_insets) reads.
    fn set_safe_area_insets(&self, insets: geometry_core::Insets) {
        ui_core::set_safe_area_insets(insets);
    }

    /// Reports whether the window being driven is maximized into the store [`window::use_maximized`](crate::window::use_maximized) reads.
    fn set_surface_maximized(&self, maximized: bool) {
        ui_core::set_surface_maximized(maximized);
    }

    /// Reports whether the pointer can hover into the store [`use_pointer_hover`](crate::use_pointer_hover) reads.
    fn set_pointer_hover(&self, hover: platform_core::PointerHover) {
        ui_core::set_pointer_hover(hover);
    }

    /// Reports who is looking at the application into the store [`use_app_attention`](crate::use_app_attention) reads.
    fn set_app_attention(&self, attention: platform_core::AppAttention) {
        lifecycle_core::set_app_attention(attention);
    }

    /// Reports whether there is a network into the store [`use_connection`](crate::remote::use_connection) reads.
    fn set_connection(&self, connection: platform_core::Connection) {
        lifecycle_core::set_connection(connection);
    }

    /// Runs what the application asked to run while it is still sure to; see [`on_leaving`](crate::on_leaving).
    fn leaving(&self) {
        lifecycle_core::tell_leaving();
    }

    /// Hands over the history the platform stands on, in the store [`location_history`](crate::location_history) reads and a following navigator adopts.
    fn set_location_history(&self, history: &[platform_core::Location]) {
        platform_core::receive_location_history(history.to_vec());
    }

    /// Tells the surface's title what its window was opened as and what it shows now, in the store [`peek_surface_title`](crate::peek_surface_title) reads; see [`init_surface_title`](crate::backend::init_surface_title).
    fn open_title(&self, app: &str, showing: &str) {
        ui_core::init_surface_title(app, showing);
    }

    /// Tells the surface the family its configuration names, in the store its text cascade starts from; see [`init_surface_font_family`](crate::backend::init_surface_font_family).
    fn open_font_family(&self, family: Option<&renderer_core::FontFamily>) {
        ui_core::init_surface_font_family(family.cloned());
    }

    /// One back as the user means it; see [`navigate_back`](crate::navigate_back).
    fn navigate_back(&self) -> bool {
        crate::location::navigate_back()
    }

    /// Asks the window to close, as the application's own button does; see [`window::close`](crate::window::close).
    fn request_close(&self) {
        crate::window::close();
    }

    /// Whether the application still has the question [`request_close`](Self::request_close) asked; see [`is_asking_to_leave`](ui_core::is_asking_to_leave).
    fn is_asking_to_leave(&self) -> bool {
        ui_core::is_asking_to_leave()
    }

    /// Runs the completion callbacks of `spawn_task` work that finished since the last frame, on the UI thread.
    fn drain_tasks(&self) {
        reactive_core::drain_tasks();
    }

    /// Runs the callbacks of the [`run_after`](crate::run_after) timers that have come due, on the UI thread.
    fn fire_timers(&self) {
        reactive_core::fire_timers();
    }

    /// When the earliest pending timer comes due, on the runner's time, so the loop sleeps until exactly then rather than drawing frames to find out.
    fn next_timer_due(&self) -> Option<Instant> {
        reactive_core::next_timer_due()
    }

    /// Gives the reactive runtime the wake a finishing worker, or a timer due sooner than the loop meant to sleep, uses to run a frame. Without it a task delivers its result into a runtime whose waker slot is empty, and nothing runs until the next input event.
    fn install_task_waker(&self, waker: RedrawWaker) {
        reactive_core::set_task_waker(move || waker.wake());
    }
}

impl dyn AppRuntime {
    /// [`in_event_batch`](AppRuntime::in_event_batch) for a dispatch that answers something.
    pub(crate) fn event_batch<R>(&self, dispatch: impl FnOnce() -> R) -> R {
        let mut dispatch = Some(dispatch);
        let mut answer = None;
        self.in_event_batch(&mut || answer = dispatch.take().map(|dispatch| dispatch()));
        answer.expect("`in_event_batch` runs its dispatch exactly once")
    }
}

/// An [`App`] whose tree lives in this process — every application that is not a hot-reloaded dylib.
///
/// Holds nothing but the app: each of the runtime methods above is already correct for a tree on this side, so this overrides only what an application actually answers — the four of [`App`], plus the system-preference hook, the default's own work followed by the application's.
pub struct LocalApp<A: App>(pub A);

impl<A: App> AppRuntime for LocalApp<A> {
    fn mount(&mut self) -> Box<dyn UiTree> {
        Box::new(LocalTree::new(|| self.0.root()))
    }

    fn clear_color(&self) -> Option<Color> {
        self.0.clear_color()
    }

    fn window_config(&self) -> Option<WindowConfig> {
        self.0.window_config()
    }

    fn on_frame(&mut self, ctx: &mut AppContext) {
        self.0.on_frame(ctx)
    }

    // The store is written first, so a hook fanning the snapshot out to other runtimes sees a state that already agrees with it.
    fn set_system_preferences(&self, preferences: &SystemPreferences) {
        preferences_core::set_system_preferences(preferences.clone());
        self.0.on_system_preferences(preferences);
    }
}
