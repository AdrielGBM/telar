//! The frame loop: one surface's [`EventHandler`](platform_core::EventHandler), from resume to teardown.

use platform_core::{
    AppAttention, Connection, Delivery, Event, EventHandler, PointerButton, PointerHover,
    SystemPreferences, Window, WindowCommand,
};
use reactive_core::{FlushNotifyHandle, set_flush_notify};
use renderer_core::RenderBackend;
use services_core::AppPathsProvider;
use std::sync::Arc;
use telar_protocol::RendererChoice;
use ui_core::EventResult;
use ui_tree::{DevAction, DevOverlay};

use crate::app_runtime::AppRuntime;
use crate::config;
use crate::panels::registry::{self, PanelActions};
use crate::user_preferences;

use super::COMMAND_BUF_POOL_CAP;
use super::HW_KEEPALIVE_INTERVAL;
use super::frame_queue::{FrameMsg, RenderThread};
use super::frame_thread::{Recovery, RenderRecovery, Retry, draw};
use super::host::{RawHandles, RendererHost, RendererRequest, RendererStart, SurfaceRenderer};
use super::state::{AppEnv, FramePacer, LoopBatch, WindowTitle};

pub(super) struct AppHandler<W, D: DevOverlay>
where
    W: Window + Clone + 'static,
{
    pub(super) app: Box<dyn AppRuntime>,
    // Activated around every lifecycle call so build, event and frame resolve against the right surface. `None` for a single-window app, whose ambient thread-local world is its one surface.
    pub(super) surface: Option<std::rc::Rc<ui_core::Surface>>,
    // Entered alongside `surface`, so a title-bar action pushed by one window's widgets targets that window and never a sibling sharing the UI thread. A single-window app keeps the ambient queue.
    pub(super) window_commands: std::rc::Rc<platform_core::WindowCommandContext>,
    // From the app rather than built here: under hot reload the tree has to live in the dylib's runtime for its segments to subscribe to anything.
    pub(super) tree: Option<Box<dyn crate::tree::UiTree>>,
    // Driven inline on this thread. `None` for an on-screen surface, whose renderer lives on the render thread.
    pub(super) renderer: Option<Box<dyn RenderBackend>>,
    // Behind `dyn` because the frame loop must work for a renderer it cannot name.
    pub(super) renderer_host: Box<dyn RendererHost<W>>,
    // `None` when the window has none, so the entry point that knows the window type supplies this.
    pub(super) raw_handles: Option<RawHandles<W>>,
    pub(super) pacer: FramePacer,
    // The transparency the live renderer was built for. Only `remount` reads it: asking the app after a rebuild would compare the new answer with itself.
    pub(super) renderer_transparent: bool,
    pub(super) generation: FrameGeneration,
    pub(super) backend: RendererChoice,
    pub(super) env: AppEnv,
    pub(super) pending_restart: bool,
    pub(super) recovery: RenderRecovery,
    pub(super) _flush_notify: Option<FlushNotifyHandle>,
    pub(super) loop_batch: LoopBatch,
    pub(super) scale_factor: f32,
    // Set when the app pushed `WindowCommand::Close`; polled via `take_exit_request` to leave the run loop.
    pub(super) exit_requested: bool,
    // Whether the app kept the window open the last time it was asked to close, and the person has done nothing in it since.
    pub(super) close_refused: bool,
    // Built from the window at resume and handed to app code, so background threads can request a redraw.
    pub(super) redraw_waker: Option<platform_core::RedrawWaker>,
    // Reused across frames, so command scaling allocates neither a fresh Vec nor redundant style Arcs.
    pub(super) scale_scratch: renderer_core::ScaleScratch,
    pub(super) dev: D,
    // What the controls of the panel the overlay shows do, for one in this process; a library keeps its own.
    pub(super) panel_actions: PanelActions,
    pub(super) fonts: super::font_config::FontSetup,
    pub(super) _window: std::marker::PhantomData<W>,
    // Refilled by the send path with buffers the render thread hands back, instead of allocating each frame.
    pub(super) command_buf_pool: Vec<Vec<renderer_core::DrawCommand>>,
    /// Just what the accessibility tree reads of the last frame — its text, its artwork and its element nesting — kept so the tree can be built when it is asked for rather than on every frame. Every one of those commands is held by refcount, so the copy costs no allocation per command.
    pub(super) frame_text: Vec<renderer_core::DrawCommand>,
    // The snapshot last applied, so the theme hears only a changed scheme and a hot swap can hand the new runtime what the old one knew.
    pub(super) system_preferences: Option<SystemPreferences>,
    // The hover last applied, so a hot swap can hand the new runtime what the old one knew.
    pub(super) pointer_hover: Option<PointerHover>,
    // Who was last said to look at the app and what of the network, likewise.
    pub(super) attention: Option<AppAttention>,
    pub(super) connection: Option<Connection>,
    // Only the surface that owns the app's address has one; a window opened beside it moves no history.
    pub(super) location: Option<super::location::LocationBinding>,
    // `None` where the entry point named no window title, which leaves the app's part of the derived title unset.
    pub(super) title: Option<WindowTitle>,
    // The inputs of the prerendered page this surface takes over, until the first tree has been built from them.
    pub(super) hydration: Option<super::hydration::Hydration>,
    // What the window was last told about the field taking text, so it hears only a change.
    pub(super) ime_target: Option<platform_core::ImeTarget>,
    // What the window was last told of the ground the app draws on, so it hears only a change.
    pub(super) ground_scheme: Option<platform_core::ColorScheme>,
    // What the window was last told about Tab leaving the app, so it hears only a change.
    pub(super) tab_leaves: platform_core::TabLeaves,
    // What the window was last told the app and its overlay keep from the host, so it hears only a change.
    pub(super) consumed_keys: platform_core::SurfaceConsumedKeys,
    pub(super) conventions: platform_core::SurfaceConventions,
    pub(super) uri_schemes: platform_core::UriSchemes,
    // The insets last reported, so a tree built again, a hot-reloaded runtime's too, starts with them rather than with none until the next report.
    pub(super) safe_area: geometry_core::Insets,
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    pub(super) hot: Option<crate::hot::HotLink>,
}

/// The number a renderer compares against the last one it drew, and the whole of its monotonicity.
///
/// A renderer skips its pipeline and re-presents the texture it retained when the generation it is handed matches the last one it rendered — so equal generations have to mean identical draw commands, and the number must never go backwards. Three loose `u64` fields written from three places said that only by convention, and disagreed on overflow: one used `+ 1`, the others saturated.
///
/// Three things break the invariant on their own. A remount: the compose counter lives on the tree, so a new tree starts over and a surface whose content never changes hands out the number it did before — which is why `restart` steps past everything already drawn. And a continuous region: its commands are identical every frame while the picture they point at is not, so `next` steps per frame while one is alive. And a dev overlay whose own picture changed: its commands are not the tree's, so the tree's number cannot see them move, and `next` steps for that frame too.
#[derive(Default)]
pub(super) struct FrameGeneration {
    base: u64,
    last: u64,
    continuous_frames: u64,
}

impl FrameGeneration {
    /// Starts the next tree past every generation this surface has already handed out.
    fn restart(&mut self) {
        self.base = self.last.saturating_add(1);
    }

    /// This frame's generation, and the only place the three counters move.
    fn next(&mut self, composed: u64, unseen_change: bool) -> u64 {
        if unseen_change {
            self.continuous_frames = self.continuous_frames.saturating_add(1);
        }
        let generation = self
            .base
            .saturating_add(composed)
            .saturating_add(self.continuous_frames);
        self.last = self.last.max(generation);
        generation
    }
}

// The one place the large field literal lives, shared by the single-surface runner and the per-surface handler factory. Builds no renderer and touches no thread-local state, so it is safe to call on whatever thread will later drive the handler.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_app_handler<W, D>(
    app: Box<dyn AppRuntime>,
    paths: Arc<dyn AppPathsProvider>,
    fonts: super::font_config::FontSetup,
    backend: RendererChoice,
    debug: renderer_core::DebugSettings,
    app_name: String,
    renderer: SurfaceRenderer<W>,
) -> AppHandler<W, D>
where
    W: Window + Clone + 'static,
    D: DevOverlay,
{
    let SurfaceRenderer { host, raw_handles } = renderer;
    AppHandler::<W, D> {
        app,
        surface: None,
        window_commands: std::rc::Rc::new(platform_core::WindowCommandContext::new()),
        tree: None,
        renderer: None,
        renderer_host: host,
        raw_handles,
        pacer: FramePacer::new(),
        renderer_transparent: false,
        generation: FrameGeneration::default(),
        backend,
        pending_restart: false,
        recovery: RenderRecovery::default(),
        _flush_notify: None,
        loop_batch: LoopBatch::default(),
        scale_factor: 1.0,
        exit_requested: false,
        close_refused: false,
        redraw_waker: None,
        scale_scratch: renderer_core::ScaleScratch::new(),
        dev: D::default(),
        panel_actions: PanelActions::default(),
        env: AppEnv {
            app_name,
            paths,
            debug,
        },
        fonts,
        _window: std::marker::PhantomData,
        command_buf_pool: Vec::new(),
        frame_text: Vec::new(),
        system_preferences: None,
        pointer_hover: None,
        attention: None,
        connection: None,
        location: None,
        title: None,
        hydration: None,
        ime_target: None,
        ground_scheme: None,
        tab_leaves: platform_core::TabLeaves::default(),
        consumed_keys: platform_core::SurfaceConsumedKeys::default(),
        conventions: platform_core::SurfaceConventions::default(),
        uri_schemes: platform_core::UriSchemes::default(),
        safe_area: geometry_core::Insets::default(),
        #[cfg(all(
            feature = "dev",
            not(target_os = "android"),
            not(target_arch = "wasm32")
        ))]
        hot: None,
    }
}

/// The tree goes first, inside its own surface: its widgets withdraw what they registered from that surface's worlds, which do not outlive the `Surface`, and under hot reload its closures are code in the app's dylib, which dropping `app` unmaps. The frames it drew go next, for the same reason.
impl<W, D> Drop for AppHandler<W, D>
where
    W: Window + Clone + 'static,
    D: DevOverlay,
{
    fn drop(&mut self) {
        self.entered(|this| {
            // First, as what the tree writes while it is torn down would ask a window that has closed for a frame.
            this._flush_notify = None;
            this.tree = None;
            this.forget_frames();
        });
    }
}

/// One frame's pass through `on_redraw`, opened once the frame is known to be due.
///
/// Opened after the reactive flush that settles this frame's commands, so a phase holding a `FramePass` composes no frame of the one before it.
struct FramePass {
    /// The window's physical size this frame is composed for.
    size: (u32, u32),
    /// Whether the frame carries new content, or is the keepalive blit that only re-presents.
    has_content: bool,
}

/// What draining the window-command queue did.
#[derive(Default)]
struct AppliedCommands {
    any: bool,
    /// A move, a resize or a drag handed the pointer stroke under way to the window system.
    took_stroke: bool,
    drop_answer: Option<platform_core::DropAnswer>,
}

/// The release the stroke `event` belongs to will now never deliver, as if the pointer had let go where it stood.
fn release_of_taken_stroke(event: &Event) -> Option<Event> {
    let (x, y, source) = match event {
        Event::PointerPressed { x, y, source, .. } | Event::PointerMoved { x, y, source } => {
            (*x, *y, source.clone())
        }
        _ => return None,
    };
    let held = ui_core::pointer_buttons();
    let button = if held.primary {
        PointerButton::Primary
    } else if held.secondary {
        PointerButton::Secondary
    } else if held.auxiliary {
        PointerButton::Auxiliary
    } else {
        return None;
    };
    Some(Event::PointerReleased {
        x,
        y,
        button,
        source,
        delivery: Delivery::Direct,
    })
}

impl<W, D> AppHandler<W, D>
where
    W: Window + Clone + 'static,
    D: DevOverlay,
{
    /// Drains and applies the window-management commands a handler enqueued — from a title-bar control during event dispatch, or from `on_frame` (e.g. raising this window on a routed handoff). Routed through the App bridge so the dylib-backed `HotApp` drains the dylib's own queue.
    fn apply_window_commands(&mut self, window: &W) -> AppliedCommands {
        let mut applied = AppliedCommands::default();
        let mut refused_drags = 0;
        for cmd in self.app.drain_window_commands() {
            applied.any = true;
            match cmd {
                WindowCommand::Drag => {
                    window.drag_window();
                    applied.took_stroke = true;
                }
                WindowCommand::DragResize(edge) => {
                    window.drag_resize_window(edge);
                    applied.took_stroke = true;
                }
                WindowCommand::SetDecorations(decorated) => window.set_decorations(decorated),
                WindowCommand::Minimize => window.set_minimized(true),
                WindowCommand::ToggleMaximize => window.set_maximized(!window.is_maximized()),
                WindowCommand::SetMaximized(v) => window.set_maximized(v),
                WindowCommand::SetTitle(title) => {
                    window.set_title(&title);
                    if let Some(window_title) = &mut self.title {
                        window_title.showing = title;
                    }
                }
                WindowCommand::Focus => window.focus_window(),
                WindowCommand::SetCursor(cursor) => window.set_cursor(cursor),
                WindowCommand::Close => self.exit_requested = true,
                WindowCommand::HoldUnload(is_held) => window.hold_unload(is_held),
                WindowCommand::SetBackHandled(is_handled) => window.set_back_handled(is_handled),
                WindowCommand::Navigate(update) => {
                    if let Some(location) = &mut self.location {
                        location.apply(&update);
                    }
                }
                WindowCommand::StartDrag(drag) => {
                    if window.start_drag(drag) {
                        applied.took_stroke = true;
                    } else {
                        refused_drags += 1;
                    }
                }
                WindowCommand::AcceptDrop(answer) => applied.drop_answer = Some(answer),
                WindowCommand::ShowDragIcon(shown) => window.show_drag_icon(shown),
            }
        }
        for _ in 0..refused_drags {
            self.dispatch_to_app(&Event::DragEnded {
                outcome: platform_core::DragOutcome::NotStarted,
            });
            let after = self.apply_window_commands(window);
            applied.took_stroke |= after.took_stroke;
        }
        applied
    }

    /// Tells the window where the field taking text has its caret now that a frame drew it, when that changed: an input method composes into the field only while the window knows of one. The on-screen keyboard is raised only for a field that just took the keyboard or that was tapped while it held it.
    fn report_ime_target(&mut self, window: &W) {
        let input = self.app.ime_target();
        if input == self.ime_target {
            return;
        }
        // A composition belongs to the field it began in: turning the input method off between two fields is what keeps it from carrying one into the next.
        if let (Some(was), Some(now)) = (self.ime_target, input)
            && was.field != now.field
        {
            window.set_ime_target(None);
        }
        window.set_ime_target(input);
        let asked = |target: platform_core::ImeTarget| (target.field, target.asks);
        if input.is_some() && self.ime_target.map(asked) != input.map(asked) {
            window.raise_keyboard();
        }
        self.ime_target = input;
    }

    /// Tells the window whether the app drew this frame on a light ground or a dark one, when that changed: a theme switched with the app running changes it.
    fn report_ground_scheme(&mut self, window: &W) {
        let scheme = self.app.ground_scheme();
        if self.ground_scheme.replace(scheme) != Some(scheme) {
            window.set_ground_scheme(scheme);
        }
    }

    /// Tells the window which Tab would leave the app now that a frame settled, when that changed: a platform that decides about a Tab before the app hears it hands the key to its surroundings only for these.
    fn report_tab_leaves(&mut self, window: &W) {
        let leaves = self.app.tab_leaves();
        if leaves != self.tab_leaves {
            window.set_tab_leaves(leaves);
            self.tab_leaves = leaves;
        }
    }

    /// Tells the window which keys the app keeps from its host now, when that changed: what its focused control keeps, and what its shortcut tables and the dev overlay answer wherever focus is. A platform that decides about a key before the app hears it keeps these from its host too.
    fn report_consumed_keys(&mut self, window: &W) {
        let app = self.app.consumed_keys();
        let kept = platform_core::SurfaceConsumedKeys {
            commands: app.commands | self.dev.command_keys(),
            ..app
        };
        if kept != self.consumed_keys {
            window.set_consumed_keys(kept);
            self.consumed_keys = kept;
        }
    }

    /// Tells the window no field takes text, when it was last told one did: that field was the tree's, which is gone, and a composition begun in it must not carry into whatever the next tree focuses, even a field it reports the same way.
    fn release_ime_target(&mut self, window: &W) {
        if self.ime_target.take().is_some() {
            window.set_ime_target(None);
        }
    }

    /// Follows a box event the window reported, or carries out a screen reader's action, as [`ui_core::follow_box_event`] does: `None` for any other event, otherwise whether it was taken. What has to travel through the tree to a nested surface goes the way [`dispatch_to_app`](Self::dispatch_to_app) sends an event, overlays first.
    fn follow_box_event(&mut self, event: &Event) -> Option<bool> {
        let (app, tree) = (&self.app, &mut self.tree);
        ui_core::follow_box_event(event, |event| {
            app.event_batch(|| {
                if !app.dispatch_overlays(event)
                    && let Some(tree) = tree
                {
                    tree.on_event(event);
                }
            });
        })
    }

    /// Hands `event` to the app's overlays, and to its tree where no overlay took it.
    fn dispatch_to_app(&mut self, event: &Event) -> EventResult {
        // A hot-reloaded app dylib links its own reactive-core copy, which the host's batch cannot reach; a handler's signal write would flush immediately and re-run a segment's effect while its widget is still borrowed for `on_event`, silently dropping that segment's subscriptions.
        let (app, tree) = (&self.app, &mut self.tree);
        app.event_batch(|| {
            // Overlays paint on top, so positioned events must reach them first; registry is consulted via the bridge before tree dispatch.
            if app.dispatch_overlays(event) {
                if let (Some(_), Some(tree)) = (event.leaving(), tree.as_mut()) {
                    tree.on_covered_event(event);
                }
                EventResult::Handled
            } else {
                tree.as_mut()
                    .map(|tree| tree.on_event(event))
                    .unwrap_or(EventResult::Ignored)
            }
        })
    }

    /// Gives the app's runtime the history this surface's platform stands on, before a tree is built from it. A surface with no address of its own leaves the app's alone.
    fn hand_over_location(&mut self) {
        if let Some(location) = &mut self.location {
            let history = location.open().to_vec();
            self.app.set_location_history(&history);
        }
    }

    /// The platform moved the history by itself; the app's pages follow inside one batch, and whatever they could not show as given is rewritten on the platform straight after.
    fn follow_location(&mut self, history: Vec<platform_core::Location>, window: &W) {
        let Some(location) = &mut self.location else {
            return;
        };
        location.follow(history.clone());
        let app = &self.app;
        app.event_batch(|| app.set_location_history(&history));
        self.apply_window_commands(window);
        window.request_redraw();
    }

    /// Writes a snapshot into the app's runtime, batched so the effects it drives — the theme's `follow_system_scheme` among them — re-render once across the hot-reload boundary.
    fn apply_system_preferences(&mut self, preferences: SystemPreferences) {
        let app = &self.app;
        app.event_batch(|| app.set_system_preferences(&preferences));
        self.system_preferences = Some(preferences);
    }

    /// Hands a freshly loaded runtime the preferences the previous one had been told, since its own copy starts out knowing nothing.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn replay_system_preferences(&mut self) {
        if let Some(preferences) = self.system_preferences.take() {
            self.apply_system_preferences(preferences);
        }
    }

    /// Puts this surface on what its platform says about it and opens the measurer its renderer lays text out with, before anything is built on it: the app's tree, and what a dev overlay builds as soon as it hears the renderer is up, which for a renderer started in place is before the tree.
    fn open_surface(&self) {
        ui_core::set_surface_conventions(self.conventions);
        if let Some(metrics) = self.renderer_host.text_metrics() {
            ui_core::init_surface_text_metrics(metrics);
        }
    }

    /// Writes whether the pointer can hover into the app's runtime, batched as a snapshot of the preferences is.
    fn apply_pointer_hover(&mut self, hover: PointerHover) {
        let app = &self.app;
        app.event_batch(|| app.set_pointer_hover(hover));
        self.pointer_hover = Some(hover);
    }

    /// Writes who is looking at the app into its runtime, batched as a snapshot of the preferences is.
    fn apply_app_attention(&mut self, attention: AppAttention) {
        let app = &self.app;
        app.event_batch(|| app.set_app_attention(attention));
        self.attention = Some(attention);
    }

    /// Writes whether there is a network into the app's runtime, batched likewise.
    fn apply_connection(&mut self, connection: Connection) {
        let app = &self.app;
        app.event_batch(|| app.set_connection(connection));
        self.connection = Some(connection);
    }

    /// Hands a freshly loaded runtime who the previous one had been told is looking and what of the network, since its own copy starts out at the defaults.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn replay_lifecycle(&mut self) {
        if let Some(attention) = self.attention {
            self.apply_app_attention(attention);
        }
        if let Some(connection) = self.connection {
            self.apply_connection(connection);
        }
    }

    /// Hands a freshly loaded runtime the hover the previous one had been told, since its own copy starts out at the default.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn replay_pointer_hover(&mut self) {
        if let Some(hover) = self.pointer_hover {
            self.apply_pointer_hover(hover);
        }
    }

    /// Drops the previous tree and builds the app's UI again, then fits it to the surface as [`fit_tree_to`](Self::fit_tree_to) does.
    fn mount_tree(&mut self, window: &W) {
        // Dropped before the new one is built: an effect from the outgoing tree re-running mid-assembly would write into widgets nothing is drawing any more.
        self.tree = None;
        self.release_ime_target(window);
        let hydration = self.hydration.take();
        let (width, height) = match &hydration {
            Some(hydration) => {
                self.apply_system_preferences(hydration.preferences.clone());
                self.apply_pointer_hover(super::hydration::PAGE_POINTER_HOVER);
                self.apply_app_attention(super::hydration::PAGE_ATTENTION);
                self.apply_connection(super::hydration::PAGE_CONNECTION);
                hydration.restore();
                hydration.surface
            }
            None => self.logical_size(window),
        };
        self.report_surface_size(width, height);
        self.hand_over_location();
        if let Some(title) = &self.title {
            self.app.open_title(&title.app, &title.showing);
        }
        self.app.open_font_family(self.fonts.family.as_ref());
        self.app.set_surface_conventions(self.conventions);
        self.app.set_surface_uri_schemes(&self.uri_schemes);
        self.app.set_safe_area_insets(self.safe_area);
        self.app.set_surface_scale_factor(self.scale_factor);
        self.tree = Some(self.app.mount());
        self.fit_tree_to(window);
        if let Some(hydration) = hydration {
            self.catch_up_with(hydration);
        }
    }

    /// Brings a tree built from a prerendered page's inputs up to this browser: the preferences it really reports and the choices its reader kept (scheme, reduced motion), as any later change would arrive, and what its data has become since, with every animation at the end the page was written at.
    fn catch_up_with(&mut self, hydration: super::hydration::Hydration) {
        if let Some(reported) = hydration.reported {
            self.apply_system_preferences(reported);
        }
        if let Some(hover) = hydration.reported_pointer_hover {
            self.apply_pointer_hover(hover);
        }
        if let Some(attention) = hydration.reported_attention {
            self.apply_app_attention(attention);
        }
        if let Some(connection) = hydration.reported_connection {
            self.apply_connection(connection);
        }
        crate::user_preferences::follow_stored_choices();
        remote_core::engine::leave_page();
        super::hydration::settle_motion(self.app.as_ref(), &mut self.loop_batch);
    }

    /// Readies the tree for a presentation that has retained nothing of it: past every generation already drawn (see [`FrameGeneration`]), and at the surface's real size. Callers must have `scale_factor` and `renderer_transparent` current before calling.
    fn fit_tree_to(&mut self, window: &W) {
        self.generation.restart();
        if self.is_transparent() != self.renderer_transparent {
            self.pending_restart = true;
        }
        // A new tree starts at its 0×0 defaults and a kept one at the size it was last shown at; both learn the real size from this event, as they would from a resize.
        let (width, height) = self.logical_size(window);
        self.report_surface_size(width, height);
        self.app.set_surface_scale_factor(self.scale_factor);
        self.app.set_surface_maximized(window.is_maximized());
        let resize = Event::WindowResized { width, height };
        if let Some(ref mut tree) = self.tree {
            tree.on_event(&resize);
        }
    }

    fn logical_size(&self, window: &W) -> (u32, u32) {
        let scale_factor = window.scale_factor();
        (
            platform_core::logical_extent(window.width(), scale_factor),
            platform_core::logical_extent(window.height(), scale_factor),
        )
    }

    /// Tells the app's runtime how big this surface is, ahead of the tree hearing it: a tree built at a size, and the layout pass answering a resize, both resolve against it rather than against the size before.
    fn report_surface_size(&self, width: u32, height: u32) {
        self.app
            .set_surface_size(geometry_core::Size::new(width as f32, height as f32));
    }

    /// Runs a lifecycle call with this handler's surface world entered, so its build/event/frame resolve layout/overlay/focus (and the reactive current-surface) against the right surface. A single-window app has no surface — its ambient world is its one surface — so `f` just runs. The surface and the command queue are held for the whole call, so `f` may replace either on `self` while their worlds are live.
    fn entered<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let surface = self.surface.clone();
        let commands = std::rc::Rc::clone(&self.window_commands);
        Self::enter_world(surface.as_deref(), &commands, || f(self))
    }

    /// [`entered`](Self::entered) for a call that only reads.
    fn entered_ref<R>(&self, f: impl FnOnce(&Self) -> R) -> R {
        Self::enter_world(self.surface.as_deref(), &self.window_commands, || f(self))
    }

    fn enter_world<R>(
        surface: Option<&ui_core::Surface>,
        commands: &platform_core::WindowCommandContext,
        f: impl FnOnce() -> R,
    ) -> R {
        match surface {
            Some(surface) => surface.with_entered(|| commands.with_entered(f)),
            None => f(),
        }
    }

    /// Swaps in a rebuilt dylib, or shows the banner for one that failed to build or would not load, and tells `cargo telar dev` which a reload came to. `true` means the frame is the reload's own and this pass is over.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn poll_hot_reload(&mut self, window: &W) -> bool {
        let Some(hot) = &self.hot else {
            return false;
        };
        let Ok(event) = hot.events.try_recv() else {
            return false;
        };
        match event {
            crate::hot::HotEvent::BuildFailed(report) => {
                self.dev
                    .set_build_outcome(ui_tree::BuildOutcome::Failed(report));
                window.request_redraw();
                false
            }
            crate::hot::HotEvent::Goto(reference) => {
                self.open_link(&reference, window);
                false
            }
            crate::hot::HotEvent::Building => {
                self.dev.set_building();
                window.request_redraw();
                false
            }
            crate::hot::HotEvent::Focus => {
                window.focus_window();
                false
            }
            crate::hot::HotEvent::Reload(library) => {
                // SAFETY: a rebuild of this app that `cargo telar dev` announced over the channel only it holds the token to.
                let loaded = unsafe { crate::hot::load_hot_app(&library) }
                    .map(|app| Box::new(app) as Box<dyn AppRuntime>)
                    .map_err(|e| e.to_string());
                self.reload(&library, loaded, window)
            }
        }
    }

    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn reload(
        &mut self,
        library: &std::path::Path,
        loaded: Result<Box<dyn AppRuntime>, String>,
        window: &W,
    ) -> bool {
        match loaded {
            Ok(new_app) => {
                self.take_build(new_app, window);
                let outcome = match self.show_app_stop() {
                    Some(platform_core::guest::GuestStop::Panicked(panic)) => {
                        crate::hot::HotOutcome::Panicked(panic.to_string())
                    }
                    Some(platform_core::guest::GuestStop::Unreadable(error)) => {
                        crate::hot::HotOutcome::Unreadable(error)
                    }
                    None => {
                        tracing::info!("hot reloaded: {}", library.display());
                        crate::hot::HotOutcome::Loaded
                    }
                };
                self.answer_reload(library, outcome);
                true
            }
            Err(reason) => {
                self.refuse_reload(library, reason, window);
                false
            }
        }
    }

    /// Runs a build that loaded in place of the one before it, and takes back what the overlay said about the builds and the panics before it. A panic the new build hits while it starts is still to be shown.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn take_build(&mut self, app: Box<dyn AppRuntime>, window: &W) {
        self.swap_app(app, window);
        self.dev.set_build_outcome(ui_tree::BuildOutcome::Loaded);
        self.dev.set_app_stop(None);
        window.request_redraw();
    }

    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn refuse_reload(&mut self, library: &std::path::Path, reason: String, window: &W) {
        tracing::error!("hot reload refused: {reason}");
        self.dev
            .set_build_outcome(ui_tree::BuildOutcome::Refused(reason.clone()));
        window.request_redraw();
        self.answer_reload(library, crate::hot::HotOutcome::Refused(reason));
    }

    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn answer_reload(&self, library: &std::path::Path, outcome: crate::hot::HotOutcome) {
        if let Some(hot) = &self.hot {
            hot.replies.send(crate::hot::HotReply {
                library: library.to_string_lossy().into_owned(),
                outcome,
            });
        }
    }

    /// Replaces the running app with a freshly loaded runtime, hands it what the outgoing one knew and mounts its tree.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn swap_app(&mut self, app: Box<dyn AppRuntime>, window: &W) {
        // Taken while the old tree and its signals are still alive.
        let snapshot = self.app.hot_snapshot();
        // While the tree that asked is still there.
        self.app.leaving();
        // Dropped first, so effect closures holding old-dylib code are destroyed while that lib is still mapped; only then does replacing `self.app` dlclose it.
        self.tree = None;
        self.forget_frames();
        self.app = app;
        // Before anything runs in the new runtime, so a task or timer its restore or its first build starts already wakes the loop.
        self.install_task_waker();
        // Preferences before the snapshot: the incoming `follow_system_scheme` re-drives the mode as its scheme goes from unknown to known, and a mode the user picked by hand must land after that to survive the reload.
        self.replay_system_preferences();
        self.replay_pointer_hover();
        self.replay_lifecycle();
        if let Some(blob) = snapshot {
            self.app.hot_restore(&blob);
        }
        self.mount_tree(window);
    }

    /// Shows why the app's runtime stopped calling it, a panic at its boundary or an answer it could not read, the way the dev overlay shows a failed build, owes the frame that draws it, and hands it back.
    ///
    /// The tree goes with it: it can no longer be asked for anything, and the next one this surface draws has to start past every generation the old one handed out.
    fn show_app_stop(&mut self) -> Option<platform_core::guest::GuestStop> {
        let report = self.app.take_stop()?;
        self.entered(|this| {
            this.tree = None;
            this.generation.restart();
            this.dev.set_app_stop(Some(report.clone()));
            this.pacer.presentation_owed = true;
            this.pacer.frame_owed = true;
        });
        Some(report)
    }

    /// Drops every frame this surface keeps, on this thread and on the render thread, and waits until both have. A command can point into the image of the library that built it, so this runs before a hot-reloaded app is unloaded; the next frame is drawn in full.
    fn forget_frames(&mut self) {
        for buffer in &mut self.command_buf_pool {
            buffer.clear();
        }
        self.frame_text.clear();
        self.scale_scratch.forget();
        if let Some(renderer) = &mut self.renderer {
            renderer.forget_frames();
        }
        self.renderer_host.forget_frames();
        self.panel_actions = PanelActions::default();
        self.dev.forget_frames();
    }

    /// Hands the app's runtime the loop wake, so a task finishing in it, or a timer it schedules, runs a frame. Every runtime swapped in needs it again: a reloaded dylib's reactive-core copy starts with an empty waker slot of its own.
    fn install_task_waker(&self) {
        if let Some(waker) = self.redraw_waker.clone() {
            self.app.install_task_waker(waker);
        }
    }

    /// Opens `reference` as a link opened into the running app would be — on top of where it is — and raises the window to show it. A reference the app's location format cannot read, or a surface with no address of its own, is left alone.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn open_link(&mut self, reference: &str, window: &W) {
        let Some(location) = platform_core::location_format().parse(reference) else {
            tracing::warn!("cannot open `{reference}`: not a location of this app");
            return;
        };
        let Some(binding) = &self.location else {
            return;
        };
        let history = binding.linking(location);
        self.follow_location(history, window);
        window.focus_window();
    }

    /// Puts a relay between the hot-reload watcher and this handler, so a rebuilt dylib wakes the loop. Spawned by the resume that mounts the first tree, which is the first moment a waker exists, and never again: a later resume would chain a second relay onto the first.
    #[cfg(all(
        feature = "dev",
        not(target_os = "android"),
        not(target_arch = "wasm32")
    ))]
    fn relay_hot_reload(&mut self) {
        let Some(hot) = &mut self.hot else {
            return;
        };
        let (relay_tx, relay_rx) = std::sync::mpsc::channel::<crate::hot::HotEvent>();
        let rx = std::mem::replace(&mut hot.events, relay_rx);
        let wake = self.redraw_waker.clone();
        std::thread::Builder::new()
            .name("telar-hot-relay".to_string())
            .spawn(move || {
                while let Ok(event) = rx.recv() {
                    if relay_tx.send(event).is_err() {
                        break;
                    }
                    if let Some(wake) = &wake {
                        wake.wake();
                    }
                }
            })
            .ok();
    }

    /// Asks the host to start a renderer. `false` means the surface cannot present at all; a build still in flight counts as success, because the frame its own wake asks for is what installs it.
    ///
    /// `backend` is passed rather than read from `self` because two callers want something else: the dev toggle asks for hardware before its saved preference is re-read, and the `Auto` fallback asks for software without giving up on hardware for the next restart.
    fn start_renderer(&mut self, window: &W, backend: RendererChoice) -> bool {
        let transparent = self.is_transparent();
        let request = RendererRequest {
            backend,
            transparent,
            fonts: &self.fonts,
            paths: self.env.paths.as_ref(),
            app_name: &self.env.app_name,
            debug: self.env.debug,
        };
        self.pacer.retry = Retry::default();
        match self.renderer_host.start(window, &request) {
            RendererStart::Started { keepalive, label } => {
                self.pacer.renderer_keepalive = keepalive;
                self.pacer.presentation_owed = true;
                self.dev
                    .set_renderer_info(label, self.renderer_host.can_switch());
                // A renderer that cannot leave this thread is driven here. `render_thread()` stays empty, which routes the frame to `render_inline`.
                self.renderer = self.renderer_host.take_inline();
                true
            }
            RendererStart::Building => true,
            RendererStart::Failed(e) => {
                tracing::error!("renderer creation failed: {e}");
                false
            }
        }
    }

    fn poll_pending_renderer(&mut self, window: &W) {
        let Some(outcome) = self.renderer_host.poll(window) else {
            return;
        };
        match outcome {
            RendererStart::Started { keepalive, label } => {
                self.pacer.renderer_keepalive = keepalive;
                self.pacer.presentation_owed = true;
                self.dev
                    .set_renderer_info(label, self.renderer_host.can_switch());
            }
            RendererStart::Building => {}
            // Every path that builds a renderer arrives here, so an `Auto` app with a missing adapter gets software rather than a window that presents nothing. The backend stays `Auto`, so a later restart retries hardware.
            RendererStart::Failed(e) if matches!(self.backend, RendererChoice::Auto) => {
                tracing::warn!("HW renderer unavailable ({e}), falling back to SW");
                self.renderer_host.retire();
                self.start_renderer(window, RendererChoice::Software);
            }
            RendererStart::Failed(e) => {
                tracing::error!("Background HW renderer creation failed: {e}")
            }
        }
        window.request_redraw();
    }

    fn apply_dev_action(&mut self, action: DevAction, window: &W) {
        match action {
            DevAction::Redraw => window.request_redraw(),
            DevAction::ToggleBackend => {
                let next = match user_preferences::stored_backend().unwrap_or(RendererChoice::Auto)
                {
                    RendererChoice::Hardware => RendererChoice::Software,
                    _ => RendererChoice::Hardware,
                };
                user_preferences::store_backend(next);
                self.recovery = RenderRecovery::default();
                match next {
                    RendererChoice::Software => self.pending_restart = true,
                    // Straight to a background build, so the running renderer keeps presenting until the new one lands.
                    _ => {
                        self.backend = next;
                        self.start_renderer(window, RendererChoice::Hardware);
                    }
                }
                window.request_redraw();
            }
            DevAction::RunPanelControl(action) => {
                self.app.press_panel(action, &mut |action| {
                    self.panel_actions.run(action);
                });
                self.loop_batch.flush();
                self.pacer.panels_owed = true;
                window.request_redraw();
            }
        }
    }

    /// Rebuilds the renderer after a backend switch or a transparency change.
    fn apply_pending_restart(&mut self, window: &W) {
        if !self.pending_restart {
            return;
        }
        self.pending_restart = false;
        self.renderer_transparent = self.is_transparent();
        self.backend = if self.recovery.software_forced() {
            RendererChoice::Software
        } else {
            user_preferences::stored_backend().unwrap_or(config::COMPILE_TIME_BACKEND)
        };
        // Before creating the new one, to avoid peak memory overlap. A restart exists to change what a renderer is baked with, so nothing is kept warm.
        drop(self.renderer.take());
        self.renderer_host.retire();
        // Nothing presents until a hardware build lands; the poll site takes the `Auto` fallback if it fails.
        self.start_renderer(window, self.backend);
    }

    /// Whether an idle blit is worth submitting.
    ///
    /// Keepalive is a power policy of the renderer that is running, not a property of having a render thread: hardware keeps taking frames while idle so the blit holds the device in an active power state, whereas re-rasterizing an unchanged frame on the CPU buys nothing. Every backend has a render thread, so the host reports which kind it started rather than it being inferred here.
    ///
    /// What it is worth paying for is decided by **focus**, and that is the whole point: holding the GPU awake is insurance against the next frame arriving late, and a frame only arrives from somebody who is there. A window nobody is looking at will not be typed into, so it can sleep at once; a focused one is one key press away from needing the GPU, however long it has been still. [`IDLE_GRACE`] is only the backstop for the window left focused and abandoned.
    fn keepalive_due(&self, now: web_time::Instant) -> bool {
        if self.dev.needs_frame() {
            return true;
        }
        self.pacer.renderer_keepalive && self.pacer.focused && self.pacer.touched_recently(now)
    }

    /// Whether to submit a frame now, and whether it carries new content. The second of the pass's three clocks: the frame budget gates the whole pass, this gates submission, `about_to_wait` reports the next wake. `None` means skip this turn.
    fn frame_is_due(&self, now: web_time::Instant) -> Option<bool> {
        if self.recovery.abandoned() {
            return None;
        }
        // A continuous region carries content the tree cannot report, since it repaints its own texture and the commands naming it never change. Counting only `is_dirty` drops the frame to the 1 fps keepalive.
        let has_content = self.pacer.presentation_owed
            || self.tree.as_ref().map(|t| t.is_dirty()).unwrap_or(false)
            || self.app.motion_has_continuous();
        // Not content of the app's own: the overlay's change is due now, but the app drew nothing new, which is what an FPS readout counts.
        let fresh = has_content || self.dev.is_dirty() || self.pacer.panels_owed;
        let needs_keepalive = self.keepalive_due(now);
        if !fresh && !needs_keepalive {
            return None;
        }
        // A keepalive blit carries no new content, so it runs at its own cadence. Enforced here rather than in `about_to_wait` because a submitted frame is itself a wakeup: its commit returns the next dispatch at once.
        if !fresh && self.pacer.kept_alive_recently(now) {
            return None;
        }
        Some(has_content)
    }

    /// Whether the app asked for a transparent surface (`WindowConfig::is_transparent`). Read at each renderer creation so hardware picks a premultiplied-alpha composite mode and software presents an alpha-preserving buffer.
    fn is_transparent(&self) -> bool {
        self.app
            .window_config()
            .map(|c| c.is_transparent)
            .unwrap_or(false)
    }

    /// Offscreen renderers read their pixels back in the same call and `!Send` renderers can't move, so both draw here, without `catch_unwind`: a panic in a test is a failure to surface, not a frame to draw again.
    ///
    /// With no renderer the frame goes nowhere, and whichever starts next is owed one.
    fn render_inline(&mut self, frame: FrameMsg, now: web_time::Instant) {
        if let Some(renderer) = &mut self.renderer {
            let drawn = draw(renderer.as_mut(), &frame, &mut self.scale_scratch);
            self.pacer.presentation_owed = !self.pacer.retry.settle(Ok(drawn), now);
        }
        if self.command_buf_pool.len() < COMMAND_BUF_POOL_CAP {
            self.command_buf_pool.push(frame.commands);
        }
    }

    /// Whether a frame starting at `now` may run: not while the previous one is still inside [`FRAME_BUDGET`], which leaves the frame owed, for `about_to_wait` to schedule once the budget allows it.
    ///
    /// Ahead of every other phase because everything below it composes a frame: a platform may call `on_redraw` every loop turn, and the tick's own writes notify it to redraw again, so an ungated pass would free-run instead of sleeping.
    fn claim_frame_budget(&mut self, now: web_time::Instant) -> bool {
        let inside_budget = self.pacer.inside_budget(now);
        self.pacer.frame_owed = inside_budget;
        if !inside_budget {
            self.pacer.last_tick = Some(now);
        }
        !inside_budget
    }

    /// Reads the platform's time and moves the app's clock to it, before the app hears of the event or frame it is the time of. Everything the app times, its timers, its animations and its gestures, reads that clock and nothing else.
    fn follow_time(&mut self, window: &W) -> web_time::Instant {
        let now = window.now();
        self.pacer.read_at = Some(now);
        self.app.advance_clock_to(now, window.wall_now());
        now
    }

    /// Runs the frame's reactive work — due timers and queued tasks, then the motion tick — and relayouts whatever they dirtied, leaving a fresh batch open for the app's own frame.
    ///
    /// Ahead of the dirtiness [`frame_is_due`](Self::frame_is_due) reads: `motion_tick`'s writes only enqueue effects while a batch is open, so flushing here re-runs any segment reading an animated value in this frame rather than the next.
    fn advance_reactive_state(&mut self) {
        // Before the tick: the loop's batch defers their flush to the lift below, so a timer or task that dirties layout is picked up by the `relayout` that follows instead of waiting a frame.
        self.app.fire_timers();
        self.app.drain_tasks();
        self.app.motion_tick();
        // A reactive change may mutate the layout tree during the flush above while the app shell only recomputes on resize or route change. Outside a batch, so the rect updates flush their segment effects before the frame is composed. Routed through the app, so a dylib-backed tree relayouts its own runtime.
        let app = &self.app;
        self.loop_batch.lift(|| app.relayout());
    }

    /// Gives the app its frame: `on_frame`, then the end-of-frame registries, the window commands it queued, and whatever the renderer host has pending.
    fn run_app_frame(&mut self, window: &W) {
        let mut redraw_requested = false;
        {
            // `None` when this surface has no OS handles to give.
            let (raw_window_handle, raw_display_handle) = self
                .raw_handles
                .map(|of| of(window))
                .unwrap_or((None, None));
            let mut ctx = platform_core::AppContext::new(
                &mut redraw_requested,
                self.redraw_waker.as_ref(),
                raw_window_handle,
                raw_display_handle,
            );
            self.app.on_frame(&mut ctx);
        }
        // After `on_frame`, where an app reads them: a press answers true for the whole frame it arrived in.
        ui_core::end_keyboard_frame();
        // And again on the tree's own side, a different set of registries behind a dylib boundary.
        if let Some(ref tree) = self.tree {
            tree.end_frame();
        }
        // `on_event`'s drain runs only on input events, so a frame-driven command would otherwise wait for the next one.
        self.apply_window_commands(window);
        if redraw_requested {
            window.request_redraw();
        }

        self.poll_pending_renderer(window);
        self.apply_pending_restart(window);
    }

    /// Opens this frame's pass, or `None` when nothing is due — no new content, and no keepalive owed.
    ///
    /// The reactive flush lands here rather than in [`build_frame`](Self::build_frame) so `clear_color` and the draw commands come from one pass: without it a redraw firing before `about_to_wait` reads the new color against commands from the previous `view()`.
    fn open_frame_pass(&mut self, now: web_time::Instant, window: &W) -> Option<FramePass> {
        let has_content = self.frame_is_due(now)?;
        self.pacer.last_submit = Some(now);
        self.pacer.panels_owed = false;
        let size = (window.width(), window.height());
        tracing::debug!(
            "on_redraw: window {}x{} scale={} has_content={}",
            size.0,
            size.1,
            self.scale_factor,
            has_content
        );
        self.loop_batch.flush();
        Some(FramePass { size, has_content })
    }

    /// Composes the tree's commands, hands them past the dev overlay, and packs the result into the message a renderer takes.
    ///
    /// The frame's generation is the tree's own, offset past every tree this surface has had before it, and is read last of all: composing is what moves the tree's counter, and what the overlay is handed is what changes the overlay. Read before either, it is the *previous* frame's number beside this frame's commands, and a renderer whose whole contract is "equal generations mean identical commands" re-presents the frame before this one. On a screen with an animation it hides, because the continuous counter moves anyway; on a still screen it costs the change until something else redraws.
    fn build_frame(&mut self, pass: &FramePass) -> FrameMsg {
        renderer_core::perf::tick();
        // Reclaim buffers the render thread finished with, capped so the free-list stays tiny.
        if let Some(thread) = self.renderer_host.render_thread() {
            while let Some(buf) = thread.take_spent() {
                if self.command_buf_pool.len() < COMMAND_BUF_POOL_CAP {
                    self.command_buf_pool.push(buf);
                }
            }
        }
        let build_start = renderer_core::perf::now_if_enabled();
        let clear = self.app.clear_color();
        let commands_ref = self.tree.as_ref().map(|t| t.frame());
        let base_slice: &[renderer_core::DrawCommand] = commands_ref.as_deref().unwrap_or(&[]);
        if let Some(tree) = &self.tree
            && self.dev.wants_tree()
        {
            let mut nodes = Vec::new();
            tree.walk(&mut nodes);
            self.dev.on_tree(&nodes);
        }
        if self.dev.wants_overlaid_boxes() {
            self.dev
                .on_overlaid_boxes(&ui_core::overlaid_boxes(base_slice));
        }
        // The app's own frame, before the overlay draws over it: the overlay inspects the app, not itself.
        if self.dev.wants_access()
            && let Some(audit) = self.app.access_audit(base_slice, crate::inspect::audit)
        {
            self.dev.on_access(&audit.nodes);
            self.dev.on_violations(&audit.violations);
        }
        // Read again while an answer changes what is asked for, as the first one does by naming the panel to show, so the frame shows it whole.
        let mut asked = None;
        while let Some(ask) = self.dev.panel_ask()
            && asked.as_ref() != Some(&ask)
            && let Some(answer) = self.app.read_panels(&ask, &mut |ask| {
                let read = registry::read_panels(ask);
                self.panel_actions = read.actions;
                read.answer
            })
        {
            self.dev.on_panels(answer);
            asked = Some(ask);
        }
        let generation = self.generation.next(
            self.tree.as_ref().map_or(0, |tree| tree.generation()),
            self.app.motion_has_continuous() || self.dev.is_dirty(),
        );
        let (width, height) = pass.size;
        let logical_w = width as f32 / self.scale_factor;
        let logical_h = height as f32 / self.scale_factor;
        let frame_commands = self
            .dev
            .on_frame(base_slice, logical_w, logical_h, pass.has_content);
        renderer_core::perf::record_since(renderer_core::perf::Phase::Build, build_start);
        let clone_start = renderer_core::perf::now_if_enabled();
        // Refill a recycled buffer instead of allocating a fresh Vec every frame.
        let mut commands = self.command_buf_pool.pop().unwrap_or_default();
        commands.clear();
        commands.extend_from_slice(&frame_commands);
        renderer_core::perf::record_since(renderer_core::perf::Phase::Clone, clone_start);
        // Before the frame is handed off: naming a control means asking what text was drawn inside it, and by then the frame belongs to the render thread.
        self.frame_text.clear();
        self.frame_text.extend(
            frame_commands
                .iter()
                .filter(|c| ui_core::accessibility::is_read(c))
                .cloned(),
        );
        // The message owns its commands from here, so release the tree and dev-plugin borrows for the submit below.
        drop(frame_commands);
        drop(commands_ref);
        FrameMsg {
            width,
            height,
            scale_factor: self.scale_factor,
            generation,
            commands,
            clear,
            owed: self.pacer.presentation_owed,
        }
    }

    /// Replaces a render thread that died, with the frame it held: the wake it sent as it went asks for no frame of its own, so this looks whether or not one is due.
    fn recover_lost_render_thread(&mut self, window: &W) {
        let is_lost = self
            .renderer_host
            .render_thread()
            .is_some_and(RenderThread::is_lost);
        if !is_lost || self.recovery.abandoned() {
            return;
        }
        let running_software = matches!(self.backend, RendererChoice::Software);
        match self.recovery.thread_lost(running_software) {
            Recovery::Restart => {
                tracing::error!("the render thread is gone, rebuilding the renderer");
            }
            Recovery::RestartOnSoftware => {
                tracing::error!(
                    "the render thread keeps dying on the {} renderer, switching to software",
                    self.backend.as_str()
                );
            }
            Recovery::GiveUp => {
                tracing::error!(
                    "the software renderer keeps dying, giving up: the window stays on its last frame"
                );
                return;
            }
        }
        self.pending_restart = true;
        self.apply_pending_restart(window);
        window.request_redraw();
    }

    /// Leaves the frame for the render thread, which never waits for one still being drawn and so keeps input handling off the rasterizer's critical path, or draws it inline when this surface has no thread of its own.
    fn submit_frame(&mut self, frame: FrameMsg, now: web_time::Instant) {
        let Some(thread) = self.renderer_host.render_thread() else {
            self.render_inline(frame, now);
            return;
        };
        if thread.submit(frame) {
            self.recovery.frame_accepted();
            self.pacer.presentation_owed = false;
        }
    }

    fn handle_event(&mut self, event: Event, at: web_time::Instant, window: &W) {
        let now = self.follow_time(window);
        reactive_core::during_event(at, || self.dispatch_event(event, now, window));
    }

    fn dispatch_event(&mut self, mut event: Event, now: web_time::Instant, window: &W) {
        ui_core::count_press(&mut event);
        // Before dispatch, so a handler running on this very event sees the state it establishes: a Shift-click must read the modifiers the click arrived under.
        ui_core::observe_keyboard(&event);
        ui_core::observe_pointer(&event);
        // Kept here rather than in the match below, because it reads across events the runner lets straight through.
        if let Event::FocusChanged { is_focused } = &event {
            self.pacer.focused = *is_focused;
        }
        if matches!(
            event,
            Event::KeyPressed(_)
                | Event::KeyReleased { .. }
                | Event::Ime(_)
                | Event::Paste { .. }
                | Event::Delete { .. }
                | Event::PointerMoved { .. }
                | Event::PointerPressed { .. }
                | Event::PointerReleased { .. }
                | Event::Scrolled { .. }
        ) {
            self.pacer.last_input = Some(now);
        }
        if event.is_act() {
            self.close_refused = false;
        }
        match &event {
            Event::ScaleFactorChanged { scale_factor } => {
                self.scale_factor = *scale_factor as f32;
                self.app.set_surface_scale_factor(self.scale_factor);
            }
            Event::WindowResized { width, height } => {
                self.report_surface_size(*width, *height);
                self.app.set_surface_maximized(window.is_maximized());
            }
            Event::SafeAreaChanged { insets } => {
                self.safe_area = *insets;
                self.app.set_safe_area_insets(*insets);
                self.dev.set_safe_area(*insets);
                window.request_redraw();
                return;
            }
            Event::SystemPreferencesChanged { preferences } => {
                if let Some(hydration) = self.hydration.as_mut() {
                    hydration.reported = Some(preferences.clone());
                    return;
                }
                self.apply_system_preferences(preferences.clone());
                window.request_redraw();
                return;
            }
            Event::PointerHoverChanged { hover } => {
                if let Some(hydration) = self.hydration.as_mut() {
                    hydration.reported_pointer_hover = Some(*hover);
                    return;
                }
                self.apply_pointer_hover(*hover);
                window.request_redraw();
                return;
            }
            Event::AppAttentionChanged { attention } => {
                if let Some(hydration) = self.hydration.as_mut() {
                    hydration.reported_attention = Some(*attention);
                    return;
                }
                self.apply_app_attention(*attention);
                window.request_redraw();
                return;
            }
            Event::ConnectionChanged { connection } => {
                if let Some(hydration) = self.hydration.as_mut() {
                    hydration.reported_connection = Some(*connection);
                    return;
                }
                self.apply_connection(*connection);
                window.request_redraw();
                return;
            }
            Event::LocationChanged { history } => {
                self.follow_location(history.clone(), window);
                return;
            }
            _ => {}
        }
        // What a document tells of the app's own boxes: the overlay only learns that focus is the app's again.
        if let Some(followed) = self.follow_box_event(&event) {
            let let_go = self.dev.on_event(&event).action == Some(DevAction::Redraw);
            if followed || let_go {
                window.request_redraw();
            }
            return;
        }
        let overlay = self.dev.on_event(&event);
        if let Some(action) = overlay.action {
            self.apply_dev_action(action, window);
        }
        let hovering = matches!(event, Event::DragOver { .. });
        if overlay.consumed {
            // The dev overlay has the hover now, so what the app had under it hears it leave.
            if let Some(left) = event.leaving() {
                self.dispatch_to_app(&left);
            }
            if hovering {
                window.answer_drag(None);
            }
            return;
        }
        let handled = self.dispatch_to_app(&event);
        // Drag must run inside the pointer-press dispatch it originated from, so this sits right after the walk.
        let applied = self.apply_window_commands(window);
        if hovering {
            window.answer_drag(applied.drop_answer.clone());
        }
        // The window system now owns the stroke and keeps its release, which would leave the gesture that handed it over running into the next time the pointer moves.
        if applied.took_stroke
            && let Some(release) = release_of_taken_stroke(&event)
        {
            ui_core::observe_pointer(&release);
            self.dispatch_to_app(&release);
        }
        if handled == EventResult::Handled || applied.any {
            // Immediately, so `on_redraw` in the same cycle finds the tree dirty rather than deferring a cycle.
            self.loop_batch.flush();
            window.request_redraw();
        } else if matches!(
            event,
            Event::PointerPressed { .. } | Event::FocusChanged { .. }
        ) {
            // Either ends a sequence of chords without anything to draw, and the host has the keys it kept back at once.
            self.report_consumed_keys(window);
        }
    }

    fn redraw(&mut self, window: &W) {
        let now = self.follow_time(window);
        #[cfg(all(
            feature = "dev",
            not(target_os = "android"),
            not(target_arch = "wasm32")
        ))]
        if self.poll_hot_reload(window) {
            return;
        }
        if !self.claim_frame_budget(now) {
            return;
        }
        self.advance_reactive_state();
        self.run_app_frame(window);
        self.recover_lost_render_thread(window);
        if let Some(pass) = self.open_frame_pass(now, window) {
            let frame = self.build_frame(&pass);
            self.submit_frame(frame, now);
            if let Some(location) = &mut self.location {
                location.frame_drawn();
            }
        }
        self.report_ime_target(window);
        self.report_ground_scheme(window);
        self.report_tab_leaves(window);
        self.app.report_unusable_commands();
        self.report_consumed_keys(window);
    }

    fn suspend(&mut self) {
        self.recovery = RenderRecovery::default();
        // Before the host suspends, so the memory it hands back to the allocator includes this one's pixmap.
        self.renderer = None;
        // Let the host keep whatever makes the next resume cheap: for hardware, a device to rebind rather than rebuild.
        self.renderer_host.suspend();
        // Holds the window, which may be gone, and would ask a hidden surface for frames; the resume installs its own.
        self._flush_notify = None;
        // Owed to a surface that is gone: kept, it would wake a suspended loop every frame, and the resume asks for its own first frame.
        self.pacer.frame_owed = false;
        self.pacer.retry = Retry::default();
    }

    fn resume(&mut self, window: &W) -> bool {
        let now = self.follow_time(window);
        self.pacer.last_input.get_or_insert(now);
        // Before the tree measures a word of text. Building a renderer loads them too — which is what makes measure and draw agree — but a hardware renderer builds on its own thread, so the first layout would be sized in the platform's fonts. A renderer that does not shape glyphs skips the scan.
        #[cfg(feature = "shaper")]
        if self.renderer_host.shapes_text() {
            super::font_config::install_window_fonts(&self.fonts, self.env.paths.as_ref());
        }
        let mounting = self.tree.is_none();
        if mounting {
            self.open_surface();
        }
        // Offscreen windows have no surface for a windowed renderer to create, so they rasterize into a CPU pixmap regardless of the configured backend and need no GPU adapter.
        let renderer_ok = if window.is_offscreen() {
            let transparent = self.is_transparent();
            let request = RendererRequest {
                backend: self.backend,
                transparent,
                fonts: &self.fonts,
                paths: self.env.paths.as_ref(),
                app_name: &self.env.app_name,
                debug: self.env.debug,
            };
            self.renderer = self.renderer_host.build_offscreen(window, &request);
            self.renderer.is_some()
        } else {
            self.start_renderer(window, self.backend)
        };
        if !renderer_ok {
            return false;
        }
        self.renderer_transparent = self.is_transparent();
        let sf = window.scale_factor() as f32;
        self.scale_factor = sf;
        // The process-global loop wake redraws every surface without holding any window, so an app can cache it or hand it to a worker and it still reaches content later moved to another window. Falls back to the window's own waker, and to none where a window cannot hand one out.
        self.redraw_waker = super::host::loop_wake(window)
            .map(|wake| platform_core::RedrawWaker::new(move || wake()));
        // The same wake reaches the app's reactive runtime, so `spawn_task` needs no waker ceremony. Under the per-window fallback this points at whichever surface resumed last, which is enough: every frame drains the whole task queue.
        self.install_task_waker();
        if mounting {
            #[cfg(all(
                feature = "dev",
                not(target_os = "android"),
                not(target_arch = "wasm32")
            ))]
            self.relay_hot_reload();
            self.mount_tree(window);
        } else {
            self.fit_tree_to(window);
        }
        // Before the platform first shows the window, so a tree that asked for no decorations is never seen with them.
        self.apply_window_commands(window);
        self.ime_target = None;
        self.ground_scheme = None;
        self.tab_leaves = platform_core::TabLeaves::default();
        self.consumed_keys = platform_core::SurfaceConsumedKeys::default();
        self.pacer.presentation_owed = true;

        let w = window.clone();
        self._flush_notify = Some(set_flush_notify(move || w.request_redraw()));
        window.request_redraw();
        true
    }
}

impl<W, D> EventHandler<W> for AppHandler<W, D>
where
    W: Window + Clone + 'static,
    D: DevOverlay,
{
    fn accessibility(&self) -> Vec<platform_core::AccessNode> {
        self.entered_ref(|this| ui_core::accessibility::snapshot(&this.frame_text))
    }

    fn root_language(&self) -> Option<i18n_core::LocaleTag> {
        self.entered_ref(|_| i18n_core::use_locale())
    }

    fn on_accessibility_action(
        &mut self,
        id: platform_core::AccessId,
        action: platform_core::AccessAction,
    ) {
        self.entered(|this| {
            this.close_refused = false;
            this.follow_box_event(&Event::AccessAction { id, action });
        });
    }

    /// Starts a renderer and presents the tree: the one a previous [`on_suspend`](EventHandler::on_suspend) kept, or one built from the app on the first resume. Either way the renderer has retained nothing, so the first frame is drawn whole.
    fn on_resume(&mut self, window: &W) -> bool {
        self.entered(|this| this.resume(window))
    }

    /// Builds the app's UI again on the surface it is already running on, dropping the previous tree first so its effects and their subscriptions go with it. The window, the renderer and the surface's place on screen are untouched — this is a re-render, not a restart. The one exception is transparency, which a renderer is *built* with: an app that now asks for the other kind gets its renderer rebuilt on the next frame, which is the same path a backend switch takes.
    fn remount(&mut self, window: &W) {
        self.entered(|this| {
            this.follow_time(window);
            this.mount_tree(window);
            window.request_redraw();
        });
    }

    fn on_event(&mut self, event: Event, at: web_time::Instant, window: &W) {
        self.entered(|this| this.handle_event(event, at, window));
    }

    fn on_back(&mut self, window: &W) -> bool {
        self.entered(|this| {
            this.follow_time(window);
            let app = &this.app;
            let went_back = app.event_batch(|| app.navigate_back());
            this.apply_window_commands(window);
            if went_back {
                this.loop_batch.flush();
                window.request_redraw();
            }
            went_back
        })
    }

    /// Asks the app, which may keep the window open while it asks about work that would be lost, again however often it is asked. A request after one whose question was lost, with nothing done in the window since, closes it whatever the app says: nobody saw what kept it open.
    fn on_close_requested(&mut self, window: &W) -> bool {
        self.entered(|this| {
            let was_refused = std::mem::replace(&mut this.close_refused, true);
            if was_refused && !this.app.is_asking_to_leave() {
                return true;
            }
            this.follow_time(window);
            let app = &this.app;
            app.event_batch(|| app.request_close());
            this.loop_batch.flush();
            this.apply_window_commands(window);
            window.request_redraw();
            let closes = std::mem::take(&mut this.exit_requested);
            this.close_refused = !closes;
            closes
        })
    }

    fn on_redraw(&mut self, window: &W) {
        self.entered(|this| this.redraw(window));
    }

    /// Releases everything that presents the surface and keeps the tree, so a later [`on_resume`](EventHandler::on_resume) shows the same UI again.
    fn on_suspend(&mut self) {
        self.entered(Self::suspend);
    }

    /// With the turn's batch closed, where the platform tells of it inside one: what is written here has to have reached its effects before this returns.
    fn on_leaving(&mut self) {
        self.entered(|this| {
            let app = &this.app;
            this.loop_batch.lift(|| app.leaving());
        });
    }

    fn owe_presentation(&mut self) {
        self.pacer.presentation_owed = true;
    }

    fn allow_frame(&mut self) {
        self.pacer.last_tick = None;
    }

    fn new_events(&mut self) {
        self.loop_batch.open();
    }

    fn take_exit_request(&mut self) -> bool {
        std::mem::take(&mut self.exit_requested)
    }

    fn about_to_wait(&mut self) -> Option<web_time::Instant> {
        self.show_app_stop();
        self.loop_batch.close();
        // A handler that has handled nothing yet has no tree and owes no frame.
        let now = self.pacer.read_at?;
        let tree_dirty = self.tree.as_ref().map(|t| t.is_dirty()).unwrap_or(false);
        // Against `last_tick`, the clock `on_redraw` gates on: reporting a deadline the pass would decline wakes the loop early and it spins re-asking.
        let budget_ends = self.pacer.budget_ends(now);
        // An unsettled animation must keep the loop scheduling frames even while the tree is momentarily clean.
        let frame = if self.pacer.frame_owed
            || tree_dirty
            || self.app.motion_has_active()
            || self.app.motion_has_continuous()
        {
            Some(budget_ends)
        } else if self.keepalive_due(now) {
            Some(now + HW_KEEPALIVE_INTERVAL)
        } else {
            None
        };
        // Timers fire inside the frame pass, so the same budget bounds how early one may wake the loop.
        let timer = self.app.next_timer_due().map(|due| due.max(budget_ends));
        let retry = self.pacer.retry.at().map(|due| due.max(budget_ends));
        [frame, timer, retry].into_iter().flatten().min()
    }

    // Only the windowless software renderer holds a readable pixmap; the windowed paths present and return `None`.
    fn last_frame_rgba(&self) -> Option<Vec<u8>> {
        self.renderer.as_ref().and_then(|r| r.read_rgba())
    }

    // Entering the surface is the point: the registry is one of its per-surface worlds, so a caller outside this handler would read the ambient, always empty one.
    fn interactive_rects(&self) -> Vec<geometry_core::Rect> {
        self.entered_ref(|_| ui_core::interactive_rects())
    }
}

#[cfg(test)]
#[path = "handler.test.rs"]
mod tests;

#[cfg(test)]
#[path = "handler.safe_area.test.rs"]
mod safe_area_tests;

#[cfg(test)]
#[path = "handler.ground_scheme.test.rs"]
mod ground_scheme_tests;

#[cfg(all(test, feature = "dev", target_os = "linux"))]
#[path = "handler.unload.test.rs"]
mod unload_tests;

#[cfg(test)]
#[path = "handler.scale_factor.test.rs"]
mod scale_factor_tests;

#[cfg(test)]
#[path = "handler.frames.test.rs"]
mod frames_tests;
