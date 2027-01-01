//! The app's side of the hot-reload boundary: what each of the [`HotEntries`](super::HotEntries) runs inside the library, every body under [`guest_entry`], every output written through a pointer the host passed in and every rich value read from or lent as bytes.

use std::cell::RefCell;
use std::mem::ManuallyDrop;

use i18n_core::LocaleTag;
use platform_core::guest::{
    CWaker, CallOutcome, FrameContext, Handle, HostServices, LentBytes, Timestamp, WallTimestamp,
    guest_entry, host_epoch,
};
use platform_core::{
    AccessAudit, ColorScheme, Event, Location, SystemPreferences, WindowCommand, WindowConfig,
};
use reactive_core::OpenBatch;
use renderer_core::Color;
use renderer_core::wire::{DrawList, Pixels};
use services_core::guest::UpperTable;
use ui_tree::{PanelAnswer, PanelAsk, SegmentNodeInfo};

use crate::app::App;
use crate::panels::registry::{self, PanelActions};
use crate::tree::hot::HotTree;

/// What a hot-reload library exports, as the `app!` macro writes it: its [`HotEntries`](crate::hot::HotEntries), whose `create` builds the app `make` returns, and the [`HOT_CONTRACT`](crate::hot::HOT_CONTRACT) its host checks before reading them.
#[doc(hidden)]
#[macro_export]
macro_rules! __hot_guest {
    ($make:expr) => {
        #[doc(hidden)]
        unsafe extern "C" fn __telar_hot_create(
            app: *mut $crate::hot::Handle<$crate::hot::guest::GuestApp>,
        ) -> $crate::hot::CallOutcome {
            unsafe { $crate::hot::guest::create(app, $make) }
        }

        #[doc(hidden)]
        #[unsafe(export_name = "telar_hot_entries")]
        pub static TELAR_HOT_ENTRIES: $crate::hot::HotEntries =
            $crate::hot::HotEntries::serving(__telar_hot_create);

        $crate::hot::export_contract_stamp!($crate::hot::HOT_CONTRACT);
    };
}

/// The app a library built, behind the handle its host holds.
pub struct GuestApp {
    app: Box<dyn App>,
    /// What the controls of the panel its host read last do.
    panel_actions: RefCell<PanelActions>,
}

reactive_core::dropless_thread_local! {
    // Never dropped, which costs nothing: `OpenBatch` is zero-sized, so the `Vec` never allocates.
    static HOST_BATCHES: RefCell<ManuallyDrop<Vec<OpenBatch>>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) };
}

/// Builds the app the library serves, with the setup its `app!` invocation names, and hands the host a handle on it.
///
/// # Safety
///
/// `app` must be writable, and the handle written there released only through this library's `release`.
pub unsafe fn create(
    app: *mut Handle<GuestApp>,
    make: impl FnOnce() -> Box<dyn App>,
) -> CallOutcome {
    guest_entry(|| {
        let made = GuestApp {
            app: make(),
            panel_actions: RefCell::default(),
        };
        unsafe { app.write(Handle::new(made)) };
    })
}

/// Fills this copy's stores from the host's table, has its shaper defer to the host's font database, and opens the shaper's measurer on this copy's surface, as the runner of the app this library swaps in opens its renderer's: the dev host draws with the glyph shaper, and a measurer is code that cannot cross. The table is the host's, kept until it has unloaded this copy.
pub(super) unsafe extern "C" fn install_services(
    services: HostServices<UpperTable>,
) -> CallOutcome {
    guest_entry(move || {
        let fonts = unsafe { services_core::guest::install_host_services(services) };
        #[cfg(any(feature = "shaper", feature = "font-faces"))]
        if let Some(fonts) = fonts {
            renderer_text::fonts::defer_to(fonts);
        }
        #[cfg(not(any(feature = "shaper", feature = "font-faces")))]
        drop(fonts);
        #[cfg(feature = "shaper")]
        crate::backend::init_default_text_metrics();
    })
}

/// Drops the app on the side whose code its destructor is.
pub(super) unsafe extern "C" fn release(app: Handle<GuestApp>) -> CallOutcome {
    guest_entry(|| unsafe { app.release() })
}

pub(super) unsafe extern "C" fn window_config(
    app: Handle<GuestApp>,
    config: *mut LentBytes<Option<WindowConfig>>,
) -> CallOutcome {
    guest_entry(|| {
        let configured = unsafe { app.get() }.app.window_config();
        unsafe { config.write(LentBytes::answer(&configured)) };
    })
}

pub(super) unsafe extern "C" fn clear_color(
    app: Handle<GuestApp>,
    color: *mut LentBytes<Option<Color>>,
) -> CallOutcome {
    guest_entry(|| {
        let clear: Option<Color> = unsafe { app.get() }.app.clear_color();
        unsafe { color.write(LentBytes::answer(&clear)) };
    })
}

pub(super) unsafe extern "C" fn ground_scheme(
    app: Handle<GuestApp>,
    scheme: *mut LentBytes<ColorScheme>,
) -> CallOutcome {
    guest_entry(|| {
        let clear = unsafe { app.get() }.app.clear_color();
        let ground = crate::app_runtime::ground_scheme(clear);
        unsafe { scheme.write(LentBytes::answer(&ground)) };
    })
}

pub(super) unsafe extern "C" fn on_frame(
    app: Handle<GuestApp>,
    ctx: *mut FrameContext,
) -> CallOutcome {
    guest_entry(|| {
        let app = unsafe { app.get() };
        unsafe { FrameContext::enter(ctx, |ctx| app.app.on_frame(ctx)) };
    })
}

/// Mounted here, where the app's signals live, so the tree's segment effects subscribe in the same reactive runtime as the signals they read.
pub(super) unsafe extern "C" fn mount(
    app: Handle<GuestApp>,
    tree: *mut Handle<HotTree>,
) -> CallOutcome {
    guest_entry(|| {
        let mounted = HotTree::mount(unsafe { app.get() }.app.as_ref());
        unsafe { tree.write(Handle::new(mounted)) };
    })
}

pub(super) unsafe extern "C" fn tree_release(tree: Handle<HotTree>) -> CallOutcome {
    guest_entry(|| unsafe { tree.release() })
}

pub(super) unsafe extern "C" fn tree_on_event(
    tree: Handle<HotTree>,
    event: LentBytes<Event>,
    at: Timestamp,
    handled: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let event: Event = unsafe { event.read() };
        let taken = reactive_core::during_event(host_epoch().instant(at), || {
            unsafe { tree.get() }.on_event(&event)
        });
        unsafe { handled.write(taken) };
    })
}

pub(super) unsafe extern "C" fn tree_on_covered_event(
    tree: Handle<HotTree>,
    event: LentBytes<Event>,
    at: Timestamp,
) -> CallOutcome {
    guest_entry(|| {
        let event: Event = unsafe { event.read() };
        reactive_core::during_event(host_epoch().instant(at), || {
            unsafe { tree.get() }.on_covered_event(&event)
        });
    })
}

pub(super) unsafe extern "C" fn tree_end_frame(tree: Handle<HotTree>) -> CallOutcome {
    guest_entry(|| unsafe { tree.get() }.end_frame())
}

pub(super) unsafe extern "C" fn tree_paint(
    tree: Handle<HotTree>,
    frame: *mut LentBytes<DrawList>,
) -> CallOutcome {
    guest_entry(|| {
        let painted = unsafe { tree.get() }.paint();
        unsafe { frame.write(painted) };
    })
}

pub(super) unsafe extern "C" fn tree_pixels(
    tree: Handle<HotTree>,
    image: u64,
    pixels: *mut LentBytes<Pixels>,
    found: *mut bool,
) -> CallOutcome {
    guest_entry(|| unsafe { tree.get().lend_pixels(image, pixels, found) })
}

pub(super) unsafe extern "C" fn tree_reset_frames(tree: Handle<HotTree>) -> CallOutcome {
    guest_entry(|| unsafe { tree.get() }.reset_frames())
}

pub(super) unsafe extern "C" fn tree_is_dirty(
    tree: Handle<HotTree>,
    dirty: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let is_dirty = unsafe { tree.get() }.is_dirty();
        unsafe { dirty.write(is_dirty) };
    })
}

pub(super) unsafe extern "C" fn tree_generation(
    tree: Handle<HotTree>,
    generation: *mut u64,
) -> CallOutcome {
    guest_entry(|| {
        let current = unsafe { tree.get() }.generation();
        unsafe { generation.write(current) };
    })
}

pub(super) unsafe extern "C" fn tree_walk(
    tree: Handle<HotTree>,
    nodes: *mut LentBytes<Vec<SegmentNodeInfo>>,
) -> CallOutcome {
    guest_entry(|| {
        let walked = unsafe { tree.get() }.walk();
        unsafe { nodes.write(LentBytes::answer(&walked)) };
    })
}

/// What a reader is told and what the checks find, for the host's inspector, read from this library's registries, which the host's copies of them never see.
pub(super) unsafe extern "C" fn tree_access_audit(
    tree: Handle<HotTree>,
    background: LentBytes<Option<Color>>,
    audit: *mut LentBytes<AccessAudit>,
) -> CallOutcome {
    guest_entry(|| {
        let background: Option<Color> = unsafe { background.read() };
        let audited = unsafe { tree.get() }.access_audit(background);
        unsafe { audit.write(LentBytes::answer(&audited)) };
    })
}

/// The panels registered in this library, none in one built without `panels`. What their controls do stays here, for [`press_panel`] to find by its number.
pub(super) unsafe extern "C" fn read_panels(
    app: Handle<GuestApp>,
    ask: LentBytes<PanelAsk>,
    answer: *mut LentBytes<PanelAnswer>,
) -> CallOutcome {
    guest_entry(|| {
        let ask: PanelAsk = unsafe { ask.read() };
        let read = registry::read_panels(&ask);
        unsafe { answer.write(LentBytes::answer(&read.answer)) };
        unsafe { app.get() }.panel_actions.replace(read.actions);
    })
}

pub(super) unsafe extern "C" fn press_panel(app: Handle<GuestApp>, action: u32) -> CallOutcome {
    guest_entry(|| {
        unsafe { app.get() }.panel_actions.borrow().run(action);
    })
}

pub(super) unsafe extern "C" fn hot_snapshot(blob: *mut LentBytes<String>) -> CallOutcome {
    guest_entry(|| {
        let taken = crate::hot_snapshot_json();
        unsafe { blob.write(LentBytes::answer(&taken)) };
    })
}

pub(super) unsafe extern "C" fn hot_restore(blob: LentBytes<String>) -> CallOutcome {
    guest_entry(|| {
        let blob: String = unsafe { blob.read() };
        crate::hot_restore_json(&blob);
    })
}

/// This library's clock is its own copy, so the host moves it to its time before anything here reads it.
pub(super) extern "C" fn advance_clock(at: Timestamp, wall: WallTimestamp) -> CallOutcome {
    guest_entry(|| reactive_core::advance_clock_to(host_epoch().instant(at), wall.time()))
}

/// The `Animated` values live in this library's motion registry, so the host ticks this one rather than its own.
pub(super) extern "C" fn motion_tick() -> CallOutcome {
    guest_entry(crate::motion::tick)
}

pub(super) unsafe extern "C" fn motion_has_active(active: *mut bool) -> CallOutcome {
    guest_entry(|| unsafe { active.write(crate::motion::has_active()) })
}

pub(super) unsafe extern "C" fn motion_has_continuous(continuous: *mut bool) -> CallOutcome {
    guest_entry(|| unsafe { continuous.write(crate::motion::has_continuous()) })
}

/// The host's batch cannot reach this library's reactive runtime: without this one a handler's write flushes mid-dispatch, and a segment loses its subscriptions while its widget is borrowed.
pub(super) extern "C" fn begin_batch() -> CallOutcome {
    guest_entry(|| HOST_BATCHES.with(|held| held.borrow_mut().push(OpenBatch::open())))
}

pub(super) extern "C" fn end_batch() -> CallOutcome {
    guest_entry(|| {
        if let Some(batch) = HOST_BATCHES.with(|held| held.borrow_mut().pop()) {
            batch.close();
        }
    })
}

pub(super) extern "C" fn relayout() -> CallOutcome {
    guest_entry(crate::relayout_if_dirty)
}

/// The language in force, which the app chooses in this library's own copy.
pub(super) unsafe extern "C" fn locale(locale: *mut LentBytes<Option<LocaleTag>>) -> CallOutcome {
    guest_entry(|| unsafe { locale.write(LentBytes::answer(&i18n_core::peek_locale())) })
}

pub(super) unsafe extern "C" fn dispatch_overlays(
    event: LentBytes<Event>,
    at: Timestamp,
    handled: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let event: Event = unsafe { event.read() };
        let taken = reactive_core::during_event(host_epoch().instant(at), || {
            crate::backend::dispatch_overlays(&event)
        });
        unsafe { handled.write(taken) };
    })
}

pub(super) unsafe extern "C" fn set_system_preferences(
    preferences: LentBytes<SystemPreferences>,
) -> CallOutcome {
    guest_entry(|| {
        let preferences: SystemPreferences = unsafe { preferences.read() };
        crate::backend::set_system_preferences(preferences);
    })
}

pub(super) extern "C" fn set_surface_size(width: f32, height: f32) -> CallOutcome {
    guest_entry(|| crate::backend::set_surface_size(crate::Size::new(width, height)))
}

pub(super) extern "C" fn set_surface_scale_factor(factor: f32) -> CallOutcome {
    guest_entry(|| crate::backend::set_surface_scale_factor(factor))
}

pub(super) extern "C" fn set_safe_area_insets(
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
) -> CallOutcome {
    guest_entry(|| {
        crate::backend::set_safe_area_insets(crate::Insets::new(top, right, bottom, left))
    })
}

pub(super) extern "C" fn set_surface_maximized(maximized: bool) -> CallOutcome {
    guest_entry(|| crate::backend::set_surface_maximized(maximized))
}

pub(super) unsafe extern "C" fn set_pointer_hover(
    hover: LentBytes<crate::PointerHover>,
) -> CallOutcome {
    guest_entry(|| {
        let hover: crate::PointerHover = unsafe { hover.read() };
        crate::backend::set_pointer_hover(hover);
    })
}

pub(super) unsafe extern "C" fn set_app_attention(
    attention: LentBytes<crate::AppAttention>,
    returns: u64,
) -> CallOutcome {
    guest_entry(|| {
        let attention: crate::AppAttention = unsafe { attention.read() };
        lifecycle_core::mirror_app_attention(attention, returns);
    })
}

pub(super) unsafe extern "C" fn set_connection(
    connection: LentBytes<crate::remote::Connection>,
) -> CallOutcome {
    guest_entry(|| {
        let connection: crate::remote::Connection = unsafe { connection.read() };
        lifecycle_core::set_connection(connection);
    })
}

pub(super) extern "C" fn leaving() -> CallOutcome {
    guest_entry(crate::backend::tell_leaving)
}

pub(super) unsafe extern "C" fn set_surface_conventions(
    conventions: LentBytes<crate::SurfaceConventions>,
) -> CallOutcome {
    guest_entry(|| {
        let conventions: crate::SurfaceConventions = unsafe { conventions.read() };
        crate::backend::set_surface_conventions(conventions);
    })
}

pub(super) unsafe extern "C" fn set_surface_uri_schemes(
    schemes: LentBytes<crate::UriSchemes>,
) -> CallOutcome {
    guest_entry(|| {
        let schemes: crate::UriSchemes = unsafe { schemes.read() };
        crate::backend::set_surface_uri_schemes(schemes);
    })
}

pub(super) unsafe extern "C" fn drain_window_commands(
    commands: *mut LentBytes<Vec<WindowCommand>>,
) -> CallOutcome {
    guest_entry(|| {
        let drained = crate::backend::take_window_commands();
        unsafe { commands.write(LentBytes::answer(&drained)) };
    })
}

pub(super) unsafe extern "C" fn set_location_history(
    history: LentBytes<Vec<Location>>,
) -> CallOutcome {
    guest_entry(|| {
        let history: Vec<Location> = unsafe { history.read() };
        crate::backend::receive_location_history(history);
    })
}

pub(super) unsafe extern "C" fn open_title(title: LentBytes<(String, String)>) -> CallOutcome {
    guest_entry(|| {
        let (app, showing): (String, String) = unsafe { title.read() };
        crate::backend::init_surface_title(&app, &showing);
    })
}

pub(super) unsafe extern "C" fn open_font_family(
    family: LentBytes<Option<crate::FontFamily>>,
) -> CallOutcome {
    guest_entry(|| {
        let family: Option<crate::FontFamily> = unsafe { family.read() };
        crate::backend::init_surface_font_family(family);
    })
}

pub(super) unsafe extern "C" fn navigate_back(handled: *mut bool) -> CallOutcome {
    guest_entry(|| unsafe { handled.write(crate::navigate_back()) })
}

pub(super) extern "C" fn request_close() -> CallOutcome {
    guest_entry(crate::window::close)
}

pub(super) unsafe extern "C" fn is_asking_to_leave(asking: *mut bool) -> CallOutcome {
    guest_entry(|| unsafe { asking.write(ui_core::is_asking_to_leave()) })
}

pub(super) extern "C" fn drain_tasks() -> CallOutcome {
    guest_entry(crate::backend::drain_tasks)
}

pub(super) extern "C" fn fire_timers() -> CallOutcome {
    guest_entry(crate::backend::fire_timers)
}

/// The earliest deadline on this library's clock, as a timestamp on the host's.
pub(super) unsafe extern "C" fn next_timer_due(
    due: *mut Timestamp,
    found: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let stamp = crate::backend::next_timer_due().map(|next| host_epoch().stamp(next));
        unsafe {
            found.write(stamp.is_some());
            due.write(stamp.unwrap_or_default());
        }
    })
}

/// Keeps the reference `waker` is, which this library drops, and with it hands back to the host, when it is replaced or the library unloads.
pub(super) extern "C" fn install_task_waker(waker: CWaker) -> CallOutcome {
    guest_entry(move || crate::backend::set_task_waker(move || waker.wake()))
}
