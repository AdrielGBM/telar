//! The other side of an application: what a platform, a renderer or a tool drawn over the app implements, and what whoever drives one by hand calls each frame. An out-of-tree [`Platform`] or [`RendererFactory`] drives a full app through [`run_with_platform`] without a dependency on the crates behind this one.
//!
//! A platform installs [`set_loop_waker`] once at startup, before its first surface resumes: a scroll, a guest and a thread of the app's ask for a frame through it. Everything else it answers through [`Window`], or tells its [`EventHandler`] as it happens.
//!
//! An application implements [`App`](crate::App) and needs none of it.

use crate::Event;

pub use lifecycle_core::{set_app_attention, tell_leaving};
#[cfg(feature = "local-day")]
pub use platform_core::LocalDay;
pub use platform_core::accessibility::transcript;
pub use platform_core::build_report::{
    BuildError, BuildNote, BuildReport, NoteKind, SourceExcerpt, SourceSpot,
};
pub use platform_core::guest::{GuestPanic, GuestStop};
pub use platform_core::{
    AccessAction, ActionSupport, EventHandler, Ime, ImeTarget, Live, MultiSurfacePlatform,
    Platform, PlatformError, Positioning, SetPosition, SurfaceConsumedKeys, SurfaceId, TabLeaves,
    TextDeletion, TextSelection, TextWay, ToggleKind, Window, history_with_link, logical_extent,
    platform_locales, receive_location_history, set_loop_waker, system_locales_from_env,
    system_regional_preferences_from_env, take_window_commands, window_waker,
};
pub use preferences_core::set_system_preferences;
pub use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
#[cfg(feature = "runtime")]
pub use reactive_core::SurfaceHandle;
pub use reactive_core::{drain_tasks, fire_timers, next_timer_due, set_task_waker};
pub use renderer_core::{
    FontConfig, RenderBackend, RendererBuild, RendererFactory, TextMetrics, for_each_with_matrix,
    transform_clip_rect,
};
#[cfg(feature = "panels")]
pub use ui_core::leave_keys_untold;
pub use ui_core::{
    init_surface_font_family, init_surface_text_metrics, init_surface_title, interactive_rects,
    observe_keyboard, observe_pointer, overlaid_boxes, requested_cursor, set_pointer_hover,
    set_safe_area_insets, set_surface_conventions, set_surface_maximized, set_surface_scale_factor,
    set_surface_size, set_surface_uri_schemes, surface_text_metrics,
};
pub use ui_tree::{
    BuildOutcome, DevAction, DevOverlay, OverlayResponse, PanelAnswer, PanelAsk, PanelBlock,
    PanelCell, PanelControl, PanelCourse, PanelData, PanelDetail, PanelEntry, PanelFact,
    PanelHistory, PanelInfo, PanelKey, PanelNode, PanelReport, PanelRow, PanelTable, PanelText,
    PanelTone, SegmentNodeInfo,
};

pub use crate::app_runtime::{AppRuntime, LocalApp};
#[cfg(feature = "panels")]
pub use crate::panels::registry::{PanelActions, PanelRead, read_panels, read_panels_in};
pub use crate::runner::font_config::FontSetup;
#[cfg(all(
    feature = "desktop-bare",
    feature = "dev",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
pub use crate::runner::run_hot_reload_host;
#[cfg(not(target_os = "android"))]
pub use crate::runner::{
    SurfaceWindow, build_surface_handler, frontend_paths, run_multi_with_platform,
    run_with_platform, run_with_platform_and_renderer,
};
pub use crate::runner::{install_application, start_clock};
pub use crate::tree::{Frame, LocalTree, UiTree};
#[cfg(all(feature = "android-bare", target_os = "android"))]
pub use platform_android::AndroidPathsProvider;

/// Gives the active surface the glyph-shaping text measurer, for code that lays out text with no runner behind it — a layout test, or a tool that composes a tree only to measure it.
///
/// An app never needs this: the runner gives the surface the measurer of the renderer that draws it before it builds the tree. Nothing happens if the surface already has one.
#[cfg(feature = "shaper")]
pub fn init_default_text_metrics() {
    if ui_core::surface_text_metrics().is_none() {
        ui_core::init_surface_text_metrics(std::sync::Arc::new(renderer_text::ShaperMetrics));
    }
}

/// Offers an event to the overlay registry first, returning whether an overlay consumed it.
pub fn dispatch_overlays(event: &Event) -> bool {
    ui_core::dispatch_overlays(event) == crate::EventResult::Handled
}
