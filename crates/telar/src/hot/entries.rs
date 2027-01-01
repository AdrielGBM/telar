//! [`HotEntries`]: the one table a hot-reload library exports, and the [`HOT_CONTRACT`] its host checks before reading it.

use platform_core::guest::{
    CWaker, ContractStamp, Entries, FrameContext, Handle, LentBytes, Timestamp, WallTimestamp,
};

use i18n_core::LocaleTag;
use platform_core::{
    AccessAudit, AppAttention, ColorScheme, Connection, Event, Location, PointerHover,
    SurfaceConventions, SystemPreferences, UriSchemes, WindowCommand, WindowConfig,
};
use renderer_core::wire::{DrawList, Pixels};
use renderer_core::{Color, FontFamily};
use ui_tree::{PanelAnswer, PanelAsk, SegmentNodeInfo};

use super::guest::{self, GuestApp};
use crate::tree::hot::HotTree;

platform_core::entry_table! {
    /// Every entry of a hot-reload library after its lifecycle, each the guest's function of the same name in [`guest`] but `create`, which the `app!` macro writes, and the `report` of what a mounted tree tells the host about the window it fills: named for the method of the host's it serves, those on a mounted tree prefixed `tree_`. Each returns a `CallOutcome` and writes what it answers through the pointers it is handed.
    pub struct HotEntries {
        kind: HotReload,
        symbol: "telar_hot_entries",
        guest: guest,
        settings: ["shaper" => cfg!(feature = "shaper")],
        services: services_core::guest::UpperTable,
        create: fn(*mut Handle<GuestApp>) as CreateApp;
        report: HotTree;
        release: fn(Handle<GuestApp>);
        window_config: fn(Handle<GuestApp>, *mut LentBytes<Option<WindowConfig>>);
        clear_color: fn(Handle<GuestApp>, *mut LentBytes<Option<Color>>);
        ground_scheme: fn(Handle<GuestApp>, *mut LentBytes<ColorScheme>);
        on_frame: fn(Handle<GuestApp>, *mut FrameContext);
        mount: fn(Handle<GuestApp>, *mut Handle<HotTree>);
        tree_release: fn(Handle<HotTree>);
        tree_on_event: fn(Handle<HotTree>, LentBytes<Event>, Timestamp, *mut bool);
        tree_on_covered_event: fn(Handle<HotTree>, LentBytes<Event>, Timestamp);
        tree_end_frame: fn(Handle<HotTree>);
        tree_paint: fn(Handle<HotTree>, *mut LentBytes<DrawList>);
        tree_pixels: fn(Handle<HotTree>, u64, *mut LentBytes<Pixels>, *mut bool);
        tree_reset_frames: fn(Handle<HotTree>);
        tree_is_dirty: fn(Handle<HotTree>, *mut bool);
        tree_generation: fn(Handle<HotTree>, *mut u64);
        tree_walk: fn(Handle<HotTree>, *mut LentBytes<Vec<SegmentNodeInfo>>);
        tree_access_audit: fn(Handle<HotTree>, LentBytes<Option<Color>>, *mut LentBytes<AccessAudit>);
        read_panels: fn(Handle<GuestApp>, LentBytes<PanelAsk>, *mut LentBytes<PanelAnswer>);
        press_panel: fn(Handle<GuestApp>, u32);
        hot_snapshot: fn(*mut LentBytes<String>);
        hot_restore: fn(LentBytes<String>);
        advance_clock: fn(Timestamp, WallTimestamp);
        motion_tick: fn();
        motion_has_active: fn(*mut bool);
        motion_has_continuous: fn(*mut bool);
        begin_batch: fn();
        end_batch: fn();
        relayout: fn();
        locale: fn(*mut LentBytes<Option<LocaleTag>>);
        dispatch_overlays: fn(LentBytes<Event>, Timestamp, *mut bool);
        set_system_preferences: fn(LentBytes<SystemPreferences>);
        set_surface_size: fn(f32, f32);
        set_surface_scale_factor: fn(f32);
        set_safe_area_insets: fn(f32, f32, f32, f32);
        set_surface_maximized: fn(bool);
        set_pointer_hover: fn(LentBytes<PointerHover>);
        set_app_attention: fn(LentBytes<AppAttention>, u64);
        set_connection: fn(LentBytes<Connection>);
        leaving: fn();
        set_surface_conventions: fn(LentBytes<SurfaceConventions>);
        set_surface_uri_schemes: fn(LentBytes<UriSchemes>);
        drain_window_commands: fn(*mut LentBytes<Vec<WindowCommand>>);
        set_location_history: fn(LentBytes<Vec<Location>>);
        open_title: fn(LentBytes<(String, String)>);
        open_font_family: fn(LentBytes<Option<FontFamily>>);
        navigate_back: fn(*mut bool);
        request_close: fn();
        is_asking_to_leave: fn(*mut bool);
        drain_tasks: fn();
        fire_timers: fn();
        next_timer_due: fn(*mut Timestamp, *mut bool);
        install_task_waker: fn(CWaker);
    }
}

/// The stamp of the hot-reload boundary, which a library exports and its host refuses it without. Besides the layouts it hashes `shaper`: a library without it would leave the font database the host serves unused and measure its text in faces other than the ones the host draws it in.
pub const HOT_CONTRACT: ContractStamp = <HotEntries as Entries>::CONTRACT;

#[cfg(test)]
#[path = "entries.test.rs"]
mod tests;
