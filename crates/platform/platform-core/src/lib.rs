//! The seam between Telar and whatever opens its windows.
//!
//! A backend implements [`Platform`] and [`Window`] against these types; everything above this crate speaks only in them, so a frontend can be swapped without touching the UI.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

// Named by the macros a boundary declares its tables with, which expand in other crates.
#[doc(hidden)]
pub use wire_core;
pub mod access_audit;
pub mod accessibility;
pub mod app_context;
pub mod app_id;
pub mod asset_base;
pub mod build_report;
pub mod consumed_keys;
pub mod destination;
pub mod document_key;
pub mod drag_drop;
pub mod error;
pub mod event;
pub mod event_sink;
pub mod focus_boundary;
pub mod guest;
pub mod history;
pub mod ime;
pub mod key_pairing;
pub mod keyboard_convention;
pub mod local_date;
#[cfg(feature = "local-day")]
pub mod local_day;
pub mod location_format;
pub mod location_source;
mod logical_extent;
pub mod loop_waker;
pub mod primary_scroll;
mod regional_env;
pub mod regional_preferences;
pub mod route;
pub mod route_params;
#[doc(hidden)]
pub mod route_parts;
pub mod route_value;
pub mod surface_conventions;
pub mod system_preferences;
pub mod termination;
pub mod window;
pub mod window_command;
mod wire;

pub use access_audit::{AccessAudit, AccessRule, AccessSeverity, AccessViolation};
pub use accessibility::{
    AccessAction, AccessId, AccessNode, AccessOrigin, AccessPart, ActionSupport, Axis, CurrentKind,
    Fact, FocusId, HasPopup, HeadingLevel, LayerMark, Link, Live, Modal, Needed, NumericValue,
    NumericValueError, Positioning, Role, SetPosition, SortDirection, TextSelection, ToggleKind,
    Toggled, Utterance, Value,
};
pub use app_context::{AppContext, RedrawWaker};
pub use app_id::{AppId, AppIdError};
pub use asset_base::{asset_base, asset_url, set_asset_base};
pub use consumed_keys::SurfaceConsumedKeys;
pub use destination::{
    DEFAULT_URI_SCHEMES, DENIED_URI_SCHEMES, Destination, FollowedBy, IntoDestination, LinkOpening,
    RouteAddress, Uri, UriError, UriSchemes, absolute_address_of, address_of, external, in_locale,
    page_anchor,
};
pub use document_key::DocumentKey;
pub use drag_drop::{
    DragActions, DragData, DragIcon, DragOffer, DragOutcome, DropAction, DropAnswer, DroppedData,
    MimeType, MimeTypeError, OutgoingDrag, Representation,
};
pub use error::PlatformError;
pub use event::{
    ActivatedBy, AppAttention, Connection, DocumentSelection, Event, PointerButton, PointerHover,
    PointerSource, PressCount, ScrollDelta, TAP_SLOP, TextPlace,
};
pub use event_sink::{post_event, set_event_sink};
pub use focus_boundary::{FocusBoundary, TabLeaves};
pub use history::{
    Adoption, HistoryFollower, HistoryFollowerId, LocaleFollower, bind_location_locale,
    follow_location_history, history_back, history_can_back, history_with_link,
    is_following_location_history, location_has_page, location_history, location_locale,
    location_locales, location_pages, pages_of, prepare_location, push_location, push_page_anchor,
    receive_location_history, rename_page_anchor, replace_location, report_location_history,
    return_to_location_history, rewrite_location_history, set_history_listener,
    set_location_locale, set_page_anchor_revealer, unfollow_location_history,
    visit_location_history,
};
pub use ime::{Ime, ImeTarget, TextDeletion, TextWay};
pub use key_pairing::{KeyPairing, PairedPress};
pub use keyboard_convention::{
    KeyboardConventionContext, keyboard_convention, set_keyboard_convention,
};
pub use local_date::LocalDate;
#[cfg(feature = "local-day")]
pub use local_day::LocalDay;
pub use location_format::{
    LocationFormat, installed_location_format, location_format, set_location_format,
};
pub use location_source::{
    ArgumentLocation, FixedLocation, HistorySink, HistoryStep, HistoryUpdate, LocationSource,
};
pub use logical_extent::logical_extent;
pub use loop_waker::{loop_waker, set_loop_waker};
pub use primary_scroll::{
    PrimaryScroll, PrimaryScrollClaim, claim_primary_scroll, primary_scroll_offset,
    scroll_primary_to,
};
pub use regional_env::system_regional_preferences_from_env;
pub use regional_preferences::{
    CalendarAlgorithm, Digits, FirstDay, HijriCalendarAlgorithm, HourCycle, RegionalPreferences,
    UnknownRegionalPreferences,
};
pub use route::Route;
pub use route_params::{HoldsParams, RouteParams};
pub use route_value::RouteValue;
pub use semantics_core::{
    Chord, ChordError, ChordModifiers, ConsumedKeys, Delivery, Direction, ElementId, Key,
    KeyPosition, KeyPress, KeyReading, KeySequence, KeySequenceError, KeyboardConvention,
    LocaleTag, LocaleTagError, Location, ModifiersState, NamedKey, SurfaceKey, TextKind, consumes,
    key_member, locale_tag, member_keys, press_keys,
};
pub use surface_conventions::SurfaceConventions;
pub use system_preferences::{
    ColorScheme, SystemPreferences, TextScale, UnknownColorScheme, locales_from_env,
    platform_locales, posix_locale_to_bcp47, system_locales_from_env,
};
pub use termination::Termination;
pub use window::{
    Cursor, EventHandler, FullscreenMode, MultiSurfacePlatform, Platform, SurfaceId,
    UnknownWindowOption, Window, WindowConfig, WindowEdge, WindowPosition, window_waker,
};
pub use window_command::{
    WindowCommand, WindowCommandContext, push_window_command, take_window_commands,
};
