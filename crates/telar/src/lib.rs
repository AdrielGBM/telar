//! The Telar facade: the crate every application depends on.
//!
//! Re-exports the reactive primitives, the widget kernel and the geometry types, and carries the runner that turns a mounted tree into a window. The widget catalog and the page stack are not here: they are the `telar-components` and `telar-navigate` plugins, which an application adds beside this crate.
//!
//! # Feature flags
//!
//! Enable one target and stop. The list below is long because nothing is bundled, not because a build
//! carries it: a terminal app links far fewer crates than a desktop one (see docs/targets.md).
#![cfg_attr(
    feature = "document-features",
    doc = document_features::document_features!()
)]
#![warn(rustdoc::broken_intra_doc_links)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_auto_cfg))]

mod macros;

#[cfg(feature = "runtime")]
mod config;

mod licenses;

#[cfg(feature = "runtime")]
mod app;
#[cfg(feature = "runtime")]
mod app_config;
#[cfg(feature = "runtime")]
mod app_identity;
#[cfg(feature = "runtime")]
mod app_runtime;
#[cfg(feature = "runtime")]
mod application;
#[cfg(feature = "runtime")]
pub mod backend;
#[cfg(feature = "runtime")]
mod direction;
#[cfg(feature = "runtime")]
pub mod files;
#[cfg(feature = "highlight")]
#[doc(hidden)]
pub mod highlight;
#[cfg(all(
    feature = "dev",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
pub mod hot;
#[cfg(any(
    feature = "dev",
    feature = "prerender",
    all(feature = "web-dom", target_arch = "wasm32")
))]
mod hot_state;
#[cfg(feature = "svg")]
mod icon_name;
#[cfg(feature = "icons")]
#[doc(hidden)]
pub mod icons;
#[cfg(feature = "runtime")]
mod location;
#[cfg(feature = "runtime")]
mod location_locale;
#[cfg(feature = "runtime")]
pub mod panels;
#[cfg(feature = "runtime")]
#[doc(hidden)]
pub mod probe;
#[cfg(feature = "runtime")]
#[cfg(feature = "headless")]
mod raster;
#[cfg(feature = "runtime")]
pub mod remote;
#[cfg(feature = "runtime")]
mod runner;
#[cfg(feature = "runtime")]
mod surface;
#[cfg(feature = "runtime")]
mod system_locale;
#[cfg(all(feature = "runtime", feature = "testing"))]
pub mod testing;
#[cfg(feature = "hardware")]
mod texture_ui;
#[cfg(feature = "runtime")]
mod tree;
#[cfg(feature = "runtime")]
pub mod user_preferences;
#[cfg(feature = "runtime")]
pub mod window;

pub use telar_protocol::RendererChoice;

#[cfg(feature = "runtime")]
pub mod inspect;

#[cfg(feature = "previews")]
pub mod preview;

#[doc(hidden)]
#[path = "markup.rs"]
pub mod __markup;

/// Keeps items that exist only for previews — preview tables, props metadata, preview-only builder methods — in a crate's source while compiling them only when `telar/previews` is on, so a dependency carries its previews to an app that asks for them and costs every other build nothing.
#[cfg(feature = "previews")]
#[doc(hidden)]
#[macro_export]
macro_rules! __previews {
    ($($item:tt)*) => {
        $($item)*
    };
}

#[cfg(not(feature = "previews"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __previews {
    ($($item:tt)*) => {};
}

/// The other side of `__previews!`: keeps what a build without previews does in place of what a build with them does.
#[cfg(feature = "previews")]
#[doc(hidden)]
#[macro_export]
macro_rules! __without_previews {
    ($($item:tt)*) => {};
}

#[cfg(not(feature = "previews"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __without_previews {
    ($($item:tt)*) => {
        $($item)*
    };
}

#[cfg(test)]
#[path = "previews_gate.test.rs"]
mod previews_gate_tests;

#[cfg(all(doctest, feature = "runtime"))]
#[path = "route_errors.test.rs"]
mod route_errors_tests;

#[cfg(test)]
#[path = "root_exports.test.rs"]
mod root_exports;

#[cfg(test)]
#[path = "backend_exports.test.rs"]
mod backend_exports_tests;

#[cfg(test)]
#[path = "ambient_reads.test.rs"]
mod ambient_reads_tests;

#[cfg(all(test, feature = "shaper"))]
#[path = "test_face.test.rs"]
mod test_face;

#[cfg(all(test, feature = "testing", feature = "shaper"))]
#[path = "image.test.rs"]
mod image_tests;

#[cfg(all(test, feature = "dev", target_os = "linux"))]
mod guest_fixture;

#[cfg(feature = "runtime")]
pub use app::App;
#[cfg(feature = "runtime")]
pub use app_config::AppConfig;
#[cfg(feature = "runtime")]
pub use app_identity::AppIdentity;
#[cfg(feature = "runtime")]
pub use application::Application;
#[cfg(feature = "runtime")]
pub use geometry_core::{
    Align, BODY_TEXT_CONTRAST, CellSize, ENHANCED_TEXT_CONTRAST, Insets, NON_TEXT_CONTRAST,
    ObjectFit, Point, Rect, Size, Transform,
};
#[cfg(feature = "runtime")]
pub use layout_core::{
    AlignItems, AvailableSpace, JustifyContent, LayoutError, LayoutStyle, Margin, MeasureInput,
    Rooms, SizeDimension, TemplateTrack,
};
#[cfg(feature = "runtime")]
pub use platform_core::{
    AccessAudit, AccessId, AccessNode, AccessOrigin, AccessPart, AccessRule, AccessSeverity,
    AccessViolation, AppContext, ElementId, FocusId, RedrawWaker, SurfaceKey, Utterance,
};
// Always on: kernel functionality, not an opt-in module. The transpiler emits `motion::` paths against this.
pub use motion_core as motion;
// Always on for the same reason: the transpiler emits `i18n::` paths and the baked catalog module names these types. Inert unless the app has a `locales/` catalog.
#[cfg(feature = "runtime")]
pub use direction::follow_locale_direction;
pub use i18n_core as i18n;
// App lifecycle, like `set_locale`, so it belongs at the root. Its lookup `i18n::t` is deliberately not re-exported: `t` here is already the `t!` macro, and a second `t` resolving at runtime would be unreadable.
pub use i18n_core::set_catalog;
pub use reactive_local::{DroplessKey, dropless_thread_local, thread_exit::on_unload};
// Named by the load-time constructor `app!` and `rsx_modules!` emit to install an application's baked catalog, so an application needs no `ctor` dependency of its own.
#[doc(hidden)]
pub use ctor as __ctor;
// The notice of the icons an application baked, installed by the same constructor and read back by `telar-icons`.
pub use i18n_core::{
    Direction, LocaleTag, LocaleTagError, locale_tag, negotiate_locale, peek_locale, set_locale,
    use_locale,
};
// Always on, as the locale is: a plugin that writes dates, times and numbers follows them in a build with no `runtime`.
#[cfg(feature = "svg")]
pub use icon_name::IconName;
pub use licenses::icon_licenses;
#[doc(hidden)]
pub use licenses::install_icon_licenses as __install_icon_licenses;
#[cfg(feature = "runtime")]
pub use platform_core::{
    AppId, AppIdError, Chord, ChordError, ChordModifiers, ConsumedKeys, Cursor, DragActions,
    DragData, DragIcon, DragOffer, DragOutcome, DropAction, DropAnswer, DroppedData, Event,
    FocusBoundary, FullscreenMode, HasPopup, Key, KeyPosition, KeyPress, KeySequence,
    KeySequenceError, KeyboardConvention, MimeType, MimeTypeError, NamedKey, NumericValue,
    NumericValueError, OutgoingDrag, Representation, ScrollDelta, SortDirection,
    SurfaceConventions, TAP_SLOP, Termination, Toggled, Value, WindowCommand, WindowConfig,
    WindowEdge, WindowPosition, consumes, keyboard_convention, push_window_command,
};
pub use preferences_core::{
    CalendarAlgorithm, Digits, FirstDay, HijriCalendarAlgorithm, HourCycle, RegionalPreferences,
    UnknownRegionalPreferences, peek_regional_preferences_override,
    set_regional_preferences_override, use_regional_preferences, use_regional_preferences_override,
    use_system_regional_preferences,
};
// The seam for an application rendering its own GPU content: it borrows the device Telar draws with, and re-exports the `wgpu` both sides must agree on. Two `wgpu` versions in one binary are two incompatible `Device` types, and the error names neither crate.
#[cfg(feature = "hardware")]
pub use renderer_hardware::gpu;
// The same seam facing the other way: Telar composing into a texture the application owns.
#[cfg(feature = "hardware")]
pub use texture_ui::{TextureUi, TextureUiError};
// Backend-author API: an out-of-tree `Platform` implements these and drives a full app through `run_with_platform` without depending on `platform-core` directly.
#[cfg(feature = "runtime")]
pub use platform_core::{
    Delivery, KeyPairing, ModifiersState, PairedPress, PointerButton, PointerHover, PointerSource,
    PressCount,
};
#[cfg(all(
    feature = "runtime",
    feature = "desktop-bare",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
pub use platform_desktop::DesktopPathsProvider;
#[cfg(feature = "runtime")]
pub use reactive_core::{
    AnswerSender, AtDisposal, Binding, Canceled, Emitter, IntoReactive, LentRows, Memo, OwnerCell,
    OwnerGuard, OwnerId, Pace, PaceEdge, Paced, Reactive, ReactiveSource, ReadSignal, RowSource,
    RwSignal, Task, TaskEnding, TaskEvent, TaskId, TaskInfo, TaskKind, TaskOrigin,
    TaskRegistration, Timer, Transaction, TransactionError, TransactionGesture, Unanswered,
    WorkerFuture, after_settle, answer, batch, cancel_task, clock_now, current_owner, delayed,
    detached, dispose_owner, effect, event_time, memo, observe_tasks, on_cleanup, owner_in_force,
    owner_is_alive, owner_scope, owner_within, released_static, run_after, run_on_worker,
    running_tasks, signal, spawn_future, spawn_stream, spawn_task, threads, untrack, wait,
    wall_now, with_owner,
};
#[cfg(feature = "runtime")]
pub use remote_core::{
    Fetch, Mutate, Mutation, Remote, RemoteCache, RemoteState, mutation, remote, remote_cache,
    remote_when,
};
#[cfg(feature = "svg")]
pub use renderer_assets::{ArtworkStroke, PixelGrid, SvgData, SvgError, VectorCommand};
#[cfg(feature = "runtime")]
pub use renderer_core::{
    Autofill, BlendMode, Border, BorderKind, BorderRadius, Characters, Clamp, Color, Dash,
    Declared, DecorationLength, DecorationMetric, DecorationStyle, DrawCommand, FillRule, FitWidth,
    FontFamily, FontFeatures, FontFit, FontStyle, FontTag, FontVariations, ForcedColors, Gradient,
    GradientKind, GradientStop, GradientStops, HeadingLevel, ImageData, ImageDataError, ImageFill,
    ImageSlice, LayerMask, LetterCase, LineCap, LineHeight, LineJoin, Link, Paint, PathData,
    PathStyle, PathVerb, Raster, RectStyle, RendererError, Role, RubyStyle, Scale, Semantics,
    Shadow, ShapeStyle, Span, Stroke, TextAlign, TextCase, TextDecoration, TextKind, TextLength,
    TextShadow, TextStyle, TextWrap, decimal_digit,
};
// The drawing half of the backend-author API: a frontend implements `RendererFactory`, whose `TextMetrics` says what "how wide is this string" means on the surface it draws.
#[cfg(feature = "runtime")]
pub use geometry_core::{InvalidStep, LayoutGrid};
#[cfg(feature = "runtime")]
pub use renderer_core::{
    DebugSettings, FontAsset, FontAxis, FontSource, FontWeight, WeightRangeError,
};

/// Whether this build turns font files into glyphs itself.
///
/// The question an application asks before embedding a face in [`AppConfig::fonts`](crate::AppConfig::fonts): a shaper on a target with no font directory behind it — a browser — finds nothing and measures every string to zero, so the app has to carry a face. A build that draws as a document has no shaper to feed. Its text is laid out and drawn by the browser in the browser's own fonts, and a face baked into the module would be bytes nothing reads.
///
/// A `const` rather than a function so the branch that answers it is folded away, and the faces behind an `include_bytes!` in the arm not taken never reach the binary.
pub const SHAPES_TEXT: bool = cfg!(feature = "shaper");

/// Whether `family` names a font installed on this system.
///
/// Both [`AppConfig::font_family`](crate::AppConfig::font_family) and [`TextStyle::with_font_family`](crate::TextStyle::with_font_family) take any face by name ([`FontFamily::named`](crate::FontFamily::named)) and fall back silently when it is not installed, so this is how an application warns instead. Answered by the database the text shaper already loaded — asking it costs nothing, where a second `fontdb` is a full system font scan and a second answer that can disagree with the one the text is shaped in.
#[cfg(feature = "shaper")]
pub fn font_family_available(family: &str) -> bool {
    renderer_text::font_family_available(family)
}

/// Every font family text can be set in on this system, sorted and each once, for a list that offers them to [`set_font_family`] or [`TextStyle::with_font_family`](crate::TextStyle::with_font_family).
///
/// Read from the database the text shaper already loaded, like [`font_family_available`], and kept with it, so asking again copies a list rather than scanning, and every name in it is one text resolves. The faces an application ships ([`AppConfig::fonts`](crate::AppConfig::fonts)) are listed under the family they declare. A name starting with a dot is a face the platform keeps for itself and is left out.
///
/// The database only grows: a face added while the app runs is listed from then on. A list that should follow it reads [`use_text_metrics_generation`] beside this, which moves when one lands.
#[cfg(feature = "shaper")]
pub fn font_families() -> Vec<String> {
    renderer_text::font_families()
}

#[cfg(feature = "font-faces")]
#[doc(hidden)]
pub use renderer_text::fonts::install_face as install_font_face;

pub use fs_atomic::write_atomically;
#[cfg(feature = "runtime")]
pub use lifecycle_core::{AppAttention, on_leaving, peek_app_attention, use_app_attention};
#[cfg(all(feature = "web-dom", target_arch = "wasm32"))]
pub use platform_web::WebStorage;
#[cfg(any(feature = "software", feature = "hardware", feature = "remote-storage"))]
pub use renderer_cache::CacheStat;
/// What the renderer's caches are holding, summed over every rendering thread and the GPU's shared set. Exposed so an app can answer "is the memory in the renderer?" from outside the renderer, which nothing short of a heap profiler could do before.
#[cfg(any(feature = "software", feature = "hardware"))]
pub use renderer_cache::registry::snapshot as cache_stats;
/// The weight-budgeted LRU every renderer cache is an instance of, and what bounds it: what a [`MemoryCache`](remote::MemoryCache) keeps its bytes in.
#[cfg(feature = "remote-storage")]
pub use renderer_cache::{Cache as LruCache, Policy as CachePolicy};
pub use services_core::app_paths as paths;
pub use services_core::{AppPathsProvider, NoPaths};
pub use services_core::{
    Clipboard, ClipboardContent, FormattedElement, FormattedRun, FormattedText, FormattedWriter,
    clipboard, clipboard_reads_on_demand, clipboard_text, copy_to_clipboard, set_clipboard,
};
pub use services_core::{
    FileStore, MemoryStore, PreferenceStore, preference_store, set_preference_store,
    store_preference, stored_preference,
};
pub use services_core::{
    SourceOpener, UriOpener, open_beside, open_source, open_uri, set_source_opener, set_uri_opener,
};
// Available in every GUI build rather than opt-in: `ui_core::Surface` composes the per-surface service scope, so `runtime` turns on services-core/di. A non-GUI build has no ui-core and nothing to re-export.
#[cfg(feature = "runtime")]
pub use platform_core::{ColorScheme, LocalDate, SystemPreferences, TextScale};
// The app's address: always on, because every target has one to report even where no navigator follows it.
#[cfg(feature = "runtime")]
pub use location::{can_navigate_back, navigate_back};
#[cfg(feature = "runtime")]
pub use location_locale::follow_location_locale;
#[cfg(feature = "runtime")]
pub use platform_core::{
    Adoption, ArgumentLocation, FixedLocation, HistoryFollower, HistoryFollowerId, HistorySink,
    HistoryStep, HistoryUpdate, Location, LocationFormat, LocationSource, follow_location_history,
    history_back, is_following_location_history, location_format, location_history,
    location_locale, location_locales, location_pages, pages_of, push_location, push_page_anchor,
    replace_location, report_location_history, return_to_location_history,
    rewrite_location_history, unfollow_location_history, visit_location_history,
};
#[cfg(feature = "runtime")]
pub use platform_core::{
    CurrentKind, DEFAULT_URI_SCHEMES, DENIED_URI_SCHEMES, Destination, HoldsParams,
    IntoDestination, LinkOpening, Route, RouteAddress, RouteParams, RouteValue, Uri, UriError,
    UriSchemes, absolute_address_of, address_of, external, in_locale, page_anchor,
};
#[cfg(feature = "runtime")]
pub use preferences_core::{
    peek_high_contrast_override, peek_reduced_motion_override, peek_system_preferences,
    set_high_contrast_override, set_reduced_motion_override, use_color_scheme, use_high_contrast,
    use_preferred_locales, use_reduced_motion, use_reduced_motion_override,
    use_system_high_contrast, use_system_preferences, use_system_reduced_motion, use_text_scale,
    use_today,
};
#[cfg(feature = "runtime")]
pub use services_core::{
    AsContext, AsMembership, AsService, Provided, ProvidedKind, Service, provide, use_service,
    with_service,
};
#[cfg(feature = "runtime")]
pub use surface::{SurfaceControl, SurfaceToken};
#[cfg(feature = "runtime")]
pub use system_locale::follow_system_locale;
#[cfg(feature = "runtime")]
pub use theme_core::{
    ColorToken, ContrastLevel, ContrastPair, ContrastShortfall, ContrastUse, ControlSize,
    LoadingMotion, ModeId, ResolvedScheme, SchemePreference, ScopedTheme, Theme, ThemeExtensions,
    ThemeTokens, Tone, UnknownMode, Variant, contrast_shortfalls, follow_system_scheme,
    nearest_theme, peek_mode, peek_scheme_preference, peek_thread_mode, register_mode,
    register_mode_theme, registered_modes, scheme_mode, set_mode, set_mode_scheme,
    set_scheme_preference, set_theme, use_dark, use_mode, use_resolved_scheme,
    use_scheme_preference, use_theme, use_theme_extension, use_theme_tokens,
};
#[cfg(feature = "svg")]
pub use ui_core::Svg;
#[cfg(feature = "runtime")]
pub use ui_core::amend_surface;
#[cfg(feature = "runtime")]
pub use ui_core::{
    Breakpoints, breakpoint, layout_grid, peek_surface_size, surface_conventions,
    surface_uri_schemes, use_safe_area_insets, use_surface_height, use_surface_scale_factor,
    use_surface_size, use_surface_width,
};
#[cfg(feature = "runtime")]
pub use ui_core::{
    FollowedLink, LinkCatcher, LinkFollowing, LinkWatch, NestedCanvas, SurfaceCanvas, SurfaceEnv,
    SurfaceFrame, composite_surface,
};
#[cfg(feature = "runtime")]
pub use ui_core::{
    PageAnchor, PageAnchorRegistration, ScrollLinked, ViewRange, enclosing_scroll_viewport,
    follow_link, has_page_anchor, range_progress, register_page_anchor, reveal_page_anchor,
    scroll_progress_signal, scroll_progress_signal_along, scroll_takes_stroke, scroll_viewports_of,
    use_page_anchor_at, use_primary_scroll, use_scroll_viewport,
};
#[cfg(feature = "runtime")]
pub use ui_core::{
    TitleParts, compose_title, peek_surface_title, set_page_title, set_title_format,
    use_surface_title,
};
#[cfg(feature = "runtime")]
pub use ui_core::{
    fitted_font_size, measure_ink_bounds, measure_text, peek_text_metrics_generation,
    use_text_metrics_generation,
};
// The family a surface's text shapes in where nothing above it names one: seeded from `AppConfig::font_family`, changed live with `set_font_family`.
#[cfg(feature = "runtime")]
pub use ui_core::{set_font_family, use_font_family};
// The seam and nothing behind it: `telar-dynamic` carries the decoders and transports that plug in here, and an application's own plug in exactly the same way.
#[cfg(feature = "runtime")]
pub use ui_core::{
    A11y, Accessible, AnchorTarget, Anchored, Anchoring, Announcement, AnyCommand, AreaLayout,
    AuthoredText, Axis, BoxText, BuildFailure, COARSE_STEP, Canvas, Caret, CarriedItem, ChildSlot,
    Children, Clip, ClipAxis, ClipRadius, ClippedItem, CloseCause, CloseRequest, CommandBinding,
    CommandScope, CommandSet, CommandTable, CommandTables, Component, ComponentList, Container,
    Context, CopiedAs, DRAG_THRESHOLD, DeclaredCommand, DismissRegistration, DragAxis, DragItem,
    DragSession, DragStart, DropArea, DropAreaId, DropPlace, DropTarget, EditCommand, EnterKey,
    ErrorBoundary, EventResult, FixedLayer, FocusRing, FoundCommand, GestureVelocity, GridStep,
    Handler, HandlerSignature, HeldStroke, HoldPlace, HoldStroke, Image, ImageSource, Inherited,
    InlineItem, Input, IntoAnchorTarget, IntoCarriedItem, IntoChecked, IntoClip, IntoDirection,
    IntoHandler, IntoLinkTarget, IntoOverlayOwner, IntoReachedBy, IntoRole, IntoRubyReading,
    IntoToggled, IntoWords, ItemCursor, Joined, KeptChildren, KeptHandler, KeptTemplate, KeyAnswer,
    KeyNav, KeyNavMove, Landing, LayoutItem, LayoutLeaf, LayoutScrollArea, LayoutTransition, Lazy,
    Leave, LeaveCause, Lines, LinkTarget, Look, MIN_TARGET, Mask, MemberId, Members, Membership,
    Modality, NodeId, NodeVec, OpenAt, Overlay, OverlayAnchor, OverlayName, OverlayOpen,
    PasteAnswer, PasteRequest, Path, PointerButtons, Presence, Press, PressAway, PressedBy,
    ReactiveList, ReboundKeys, Rectangle, Region, RelayoutHook, RenderNode, RovingAxis,
    RovingGroup, RowAlign, RowGroup, RowItem, RowWindow, RunMotion, ScaffoldPlace, ScopeProvider,
    Scrim, ScrollEdge, ScrollPage, ScrollViewport, ScrollbarStyle, Scrub, Selectable, Side, Snap,
    SnapFling, SnapRest, Sought, StrokeEvent, StyledContainer, SurfaceFade, SurfaceTransition,
    TabKey, Template, Text, TextRun, TransformOrigin, Transition, Underline, VirtualList,
    VirtualRows, WindowRoot, anchor_rect, animate_layout, apply_move, ask_to_leave, box_item,
    box_transform, box_transform_about, chord_pressed, close_overlay, commands, commands_from,
    compute_layout, confirm_top, control_height, declare, dismiss_top, dismiss_with_transaction,
    dismiss_with_transaction_within, drag_start, exits_in_flight_signal, focus, focus_ring,
    follow_theme, fragment, fragment_positional, hold_leave, host_reserves, item_lines, kept,
    key_held, key_nav_apply, key_nav_apply_grid, key_pressed, layout_signal, line_box, mark_dirty,
    modifiers, new_container, new_leaf, on_relayout, open_overlay, overlay_signal,
    peek_character_shortcuts, peek_command_keys, peek_direction, peek_dismiss_depth, peek_hidden,
    peek_key_press, peek_pointer_hover, peek_rebound_keys, place_holds, place_item,
    pointer_buttons, pointer_position, provide_theme, rebind_command, relayout_if_dirty,
    remove_node, restore_command_keys, run_command, set_character_shortcuts, set_children,
    set_direction, set_display, set_rebound_keys, set_sequence_timeout, single_line_box,
    snap_landing, step_factor, style_follows, transform_pointer, undeclare, use_absolute_rect,
    use_character_shortcuts, use_command, use_context, use_direction, use_direction_at,
    use_dismiss_depth, use_hidden, use_inherited_text_style, use_inside, use_membership,
    use_pending_keys, use_pointer_hover, use_rebound_keys, use_sequence_timeout, use_text_selected,
    visible_rect,
};
#[cfg(feature = "async-assets")]
pub use ui_core::{AssetDecoder, AssetError, AssetKey, AssetLoader, AssetTransport};
/// A subtree built once and moved between the boxes that show it, so an arrangement rebuilt around it — a breakpoint crossed, a pane moved to another edge — keeps everything the subtree held.
#[cfg(feature = "runtime")]
pub use ui_core::{Movable, MovableOutlet};

/// Empties the layout runtime for a fresh tree, and gives the active surface the glyph measurer if it has none.
///
/// The measurer rides along because sizing text is part of laying it out, and this is the first call every tree makes: a tree built with no runner behind it — a layout test, a tool measuring a page — would otherwise have to ask for one separately. A surface the runner gave its renderer's measurer keeps it; see [`init_default_text_metrics`](backend::init_default_text_metrics).
///
/// A build with no shaper has no measurer to fall back to, and needs none: the only frontend that comes without one draws as a document, whose runner sets the measurer of the engine that will draw the text before the first tree is built.
#[cfg(feature = "runtime")]
pub fn reset_layout_runtime() {
    #[cfg(feature = "shaper")]
    backend::init_default_text_metrics();
    ui_core::reset_layout_runtime();
}

#[cfg(all(feature = "preview-headless", not(target_os = "android")))]
pub use preview::host::run_preview_png;
#[cfg(all(feature = "headless", feature = "hardware"))]
pub use raster::{GpuRedrawCheck, check_partial_redraw_on_gpu};
#[cfg(feature = "headless")]
pub use raster::{RasterError, RedrawCheckError, check_partial_redraw, rasterize};

#[cfg(any(
    feature = "dev",
    feature = "prerender",
    all(feature = "web-dom", target_arch = "wasm32")
))]
pub use hot_state::hot_signal;
#[cfg(any(feature = "dev", feature = "prerender"))]
pub use hot_state::{hot_restore_json, hot_snapshot_json};

/// Without `dev` there is no dylib swap to survive, without `prerender` no page to carry it in, and without a page to take over none to read it back from, so the key is inert and this degrades to a plain signal. The bounds match the keyed build's so a type that compiles here cannot fail once either is on — letting hand-written app state (a navigation stack, an active locale) be declared once instead of behind a `cfg`.
#[cfg(all(
    feature = "runtime",
    not(any(
        feature = "dev",
        feature = "prerender",
        all(feature = "web-dom", target_arch = "wasm32")
    ))
))]
pub fn hot_signal<T>(key: &str, init: T) -> reactive_core::RwSignal<T>
where
    T: Clone + serde::Serialize + serde::Deserialize<'static> + 'static,
{
    let _ = key;
    reactive_core::signal(init)
}
#[cfg(all(feature = "android-bare", target_os = "android"))]
pub use platform_android::AndroidApp;
#[cfg(all(feature = "prerender", not(target_arch = "wasm32")))]
pub use runner::prerender_page;
#[cfg(all(
    feature = "runtime",
    feature = "desktop-bare",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
pub use runner::{open_window, run_desktop_app, run_multi_window_app};
#[cfg(all(feature = "android-bare", target_os = "android"))]
pub use runner::{run_android_app, run_android_app_with_devtools};
// The frontend an app actually starts on. Not gated on `desktop`: choosing between the frontends a build has is the whole point of it, and a terminal-only build has no window to open.
#[cfg(all(feature = "runtime", feature = "tui", not(target_os = "android")))]
pub use runner::{TuiOptions, run_tui_app};
#[cfg(all(feature = "runtime", not(target_os = "android")))]
pub use runner::{run_app, run_app_with_devtools};

// Always present, like `Props`: an enum derives it in every build, and the impl it expands to is gated behind `__previews!`.
pub use telar_macros::{
    Commands, ComponentTokens, Context, Membership, PreviewArg, Props, Service, ThemeTokens, app,
    component, identity, keys, library_previews, rsx_modules, t,
};
#[cfg(feature = "runtime")]
pub use telar_macros::{Route, RouteParams, RouteValue};
// Reached only through a macro naming a baked asset by id, such as `icon!`.
#[doc(hidden)]
pub use telar_macros::__baked_id;

#[cfg(all(feature = "previews", not(target_os = "android")))]
pub use preview::host::{dev_entry, try_run_test};
#[cfg(feature = "runtime")]
pub use user_preferences::keep_rebound_keys;
