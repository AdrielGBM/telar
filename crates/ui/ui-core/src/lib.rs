//! The widget catalog's foundation: the primitives every component is built from, and the ambient state they share — focus, pointer, overlays, the cascade and the per-surface worlds all of it lives in.

#![warn(rustdoc::broken_intra_doc_links)]
#![warn(missing_docs)]

pub mod accessibility;
mod anchor_line;
mod annotation;
mod arrival_margin;
#[cfg(feature = "async-assets")]
mod async_asset;
mod border;
mod box_signals;
mod breakpoints;
mod canvas;
mod cap_band;
mod caret;
mod caret_keys;
mod child_host;
mod children;
mod command_set;
mod commands;
mod composition;
mod container;
mod context;
mod conventions;
mod cursor;
pub mod dismiss;
mod disposal;
mod drag;
mod drag_drop;
mod drag_session;
mod edge_scroll;
mod edit_command;
mod element;
mod error_boundary;
mod fixed_layer;
mod fling;
pub mod focus;
mod focus_in_view;
mod focus_mode;
mod focus_ring;
mod folds;
mod foreign_surface;
mod frame_focus;
mod guest_surface;
mod handler;
mod height_index;
mod image;
mod ime_target;
mod inherit;
mod inline_item;
mod input;
mod input_region;
mod item_cursor;
mod joined;
mod kept;
mod keyboard;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "keyed_rows.test.rs"]
mod keyed_rows;
mod keyed_values;
mod keynav;
mod layout_item;
mod layout_leaf;
mod layout_transition;
mod lazy;
mod lease_rows;
mod leave;
mod link;
mod link_ahead;
mod link_watch;
mod loading;
mod look;
mod markup;
mod mask;
mod members;
mod movable;
mod named_overlay;
pub mod overlay;
mod page_anchor;
mod painting;
mod path;
mod pending_keys;
mod pointer;
mod pointer_trace;
mod presence;
mod press;
mod press_away;
mod press_count;
mod reactive_list;
mod rebound_keys;
mod rect;
mod region;
mod reorder;
mod roster;
mod roving;
mod row_keys;
mod scroll_area;
mod scroll_fade;
mod scroll_page;
mod scroll_place;
mod scroll_snap;
mod scroll_timeline;
mod scroll_viewports;
mod selection_handles;
mod serial;
mod snap;
mod step;
mod styled_container;
mod surface;
mod surface_canvas;
mod surface_context;
mod surface_fade;
mod surface_font;
mod surface_frame;
mod surface_links;
mod surface_style;
mod surface_title;
mod surface_uri_schemes;
#[cfg(feature = "svg")]
mod svg;
#[cfg(test)]
mod test_support;
mod text;
mod text_edit;
mod text_editor;
mod text_fit;
mod text_links;
mod text_metrics;
mod text_place;
mod text_runs;
mod text_selection;
mod theme_provider;
mod transform_origin;
pub use text_metrics::{
    BoxText, SINGLE_LINE_LEADING, fitted_font_size, init_surface_text_metrics, line_box,
    measure_ink_bounds, measure_text, peek_text_metrics_generation, single_line_box,
    surface_text_metrics, use_text_metrics_generation,
};
mod virtual_list;
mod visual_lines;
mod window_root;

pub use anchor_line::use_page_anchor_at;
pub use annotation::{A11y, Accessible, Announcement, IntoDirection, IntoWords};
#[cfg(feature = "async-assets")]
pub use async_asset::{AssetDecoder, AssetError, AssetKey, AssetLoader, AssetTransport};
pub use border::{logical_border_radius, logical_border_widths, logical_insets};
pub use breakpoints::{Breakpoints, breakpoint};
pub use canvas::Canvas;
pub use child_host::{
    ChildSlot, branch_cell, branches, fragment, fragment_positional, slots_as_items,
    swapped_branches,
};
pub use children::{
    Children, Context, KeptChildren, KeptTemplate, Membership, Template, use_context,
    use_membership,
};
pub use command_set::{AnyCommand, CommandSet, DeclaredCommand};
pub use commands::{
    CommandAt, CommandBarrier, CommandBinding, CommandScope, CommandTable, CommandTables,
    FoundCommand, PressOutcome, PressReport, commands, commands_from, peek_command_keys,
    peek_surface_consumed_keys, report_unusable_commands, run_command, use_command,
};
#[cfg(feature = "panels")]
pub use commands::{
    KeyConflict, LiveCommand, LiveKeys, MakePressWitness, PressWitness, ToldBox, leave_keys_untold,
    peek_box, peek_live_keys, witness_presses,
};
pub use container::Container;
pub use context::{
    NodeId, RelayoutHook, compute_layout, layout_grid, layout_signal, live_node_count, mark_dirty,
    new_container, new_leaf, node_builder, on_relayout, peek_direction, peek_surface_size,
    relayout_if_dirty, remove_node, reset_layout_runtime, set_children, set_direction, set_display,
    set_min_height, set_safe_area_insets, set_surface_maximized, set_surface_scale_factor,
    set_surface_size, use_absolute_rect, use_direction, use_safe_area_insets, use_surface_height,
    use_surface_maximized, use_surface_scale_factor, use_surface_size, use_surface_width,
};
pub use conventions::{
    OnADocument, host_reserves, on_a_document, set_surface_conventions, surface_conventions,
};
pub use cursor::requested_cursor;
pub use dismiss::{
    CloseCause, CloseRequest, DismissRegistration, confirm_top, dismiss_top,
    dismiss_with_transaction, dismiss_with_transaction_within, peek_dismiss_depth,
    use_dismiss_depth,
};
pub use disposal::OwnedBuild;
pub use drag::{
    DragAxis, DragStart, HeldStroke, HoldStroke, StrokeEvent, drag_start, drag_travel,
    finger_holds_stroke,
};
pub use drag_drop::DropTarget;
pub use drag_session::{
    AreaLayout, CarriedItem, DragItem, DragSession, DropArea, DropAreaId, DropPlace,
    IntoCarriedItem,
};
pub use edge_scroll::ScrollEdge;
pub use edit_command::EditCommand;
pub use error_boundary::{BuildFailure, ErrorBoundary};
pub use fixed_layer::FixedLayer;
pub use fling::GestureVelocity;
pub use focus_ring::{FocusRing, focus_ring};
pub use foreign_surface::{ForeignBoundary, ForeignSurface};
pub use frame_focus::{FrameFocus, KeyRoute};
pub use guest_surface::{GuestAudit, GuestSurface};
pub use handler::{Handler, HandlerSignature, IntoHandler, KeptHandler};
pub use height_index::HeightIndex;
pub use image::{Image, ImageSource};
pub use ime_target::peek_ime_target;
pub use inherit::{
    AuthoredText, Inherited, author, context, declare, undeclare, use_direction_at,
    use_inherited_text_style,
};
pub use inline_item::InlineItem;
pub use input::Input;
pub use input_region::{
    DRAG_THRESHOLD, MIN_TARGET, control_height, control_width, interactive_rects, least_target,
    peek_hidden, use_hidden, use_inside, visible_rect,
};
pub use item_cursor::ItemCursor;
pub use joined::Joined;
pub use kept::kept;
#[cfg(feature = "panels")]
pub use keyboard::{HeldKeys, peek_held_keys};
pub use keyboard::{
    chord_pressed, end_frame as end_keyboard_frame, key_held, key_pressed, modifiers,
    observe as observe_keyboard, peek_key_press, reset as reset_keyboard,
};
pub use keyed_values::RowItem;
pub use keynav::{KeyNav, KeyNavMove, key_nav_apply, key_nav_apply_grid};
pub use layout_core::Axis;
pub use layout_item::{
    Clip, ClipAxis, ClipPointer, ClipRadius, ClippedItem, IntoClip, LayoutItem, box_item,
};
pub use layout_leaf::LayoutLeaf;
pub use layout_transition::{LayoutTransition, animate_layout};
pub use lazy::Lazy;
pub use lease_rows::{lease_branch, lease_places, lease_rows};
pub use leave::{
    HoldPlace, Leave, LeaveCause, ask_to_close, ask_to_leave, hold_leave, holds_in_force,
    is_asking_to_leave, place_holds,
};
pub use link::{
    PageAnchorRegistration, activate_box, activate_run, follow_link, follow_link_beside,
    follow_pressed, has_page_anchor, page_anchors, reader_moved, register_page_anchor,
    reveal_page_anchor,
};
pub use link_watch::LinkWatch;
pub use look::Look;
pub use markup::{
    ChildrenSink, LoopAlone, LoopBeside, Markup, MarkupCall, MarkupCallKeys, MarkupEach,
    MarkupFlow, MarkupNode, MarkupPositional, MarkupVirtual, MarkupVirtualBeside,
    MarkupVirtualPositional, PlacedIn, RowWindow, Unscrolled, WindowedBy, markup, markup_if,
    virtual_loop, virtual_loop_positional,
};
pub use mask::Mask;
pub use members::{MemberId, Members};
pub use movable::{Movable, MovableOutlet};
pub use named_overlay::{
    OverlayName, OverlayOpen, close as close_overlay, open as open_overlay, state as overlay_signal,
};
pub use overlay::{
    AnchorTarget, Anchored, Anchoring, IntoAnchorTarget, IntoOverlayOwner, Modality, Overlay,
    OverlayAnchor, Side, anchor_rect, overlaid_boxes,
};
pub use page_anchor::PageAnchor;
pub use path::Path;
pub use pending_keys::{set_sequence_timeout, use_pending_keys, use_sequence_timeout};
pub use pointer::{
    PointerButtons, covered, observe_pointer, peek_pointer_hover, pointer_buttons,
    pointer_is_finger, pointer_occluded, pointer_position, reset_pointer, set_pointer_hover,
    transform_pointer, use_pointer_hover,
};
pub use pointer_trace::{Place, PointerTrace, Reveal, Taker, TracedEvent, trace_pointer};
pub use presence::{Presence, Transition, exits_in_flight_signal};
pub use press::{Press, PressedBy};
pub use press_away::PressAway;
pub use press_count::count_press;
pub use reactive_list::ReactiveList;
pub use rebound_keys::{
    ReboundKeys, peek_character_shortcuts, peek_rebound_keys, rebind_command, restore_command_keys,
    set_character_shortcuts, set_rebound_keys, use_character_shortcuts, use_rebound_keys,
};
pub use rect::Rectangle;
pub use region::Region;
pub use reorder::{apply_move, insertion_index, item_lines};
pub use roving::{GridStep, RovingAxis, RovingGroup};
pub use scroll_area::{LayoutScrollArea, ScrollViewport, ScrollbarStyle};
pub use scroll_page::ScrollPage;
pub use scroll_place::OpenAt;
pub use scroll_timeline::{
    ScrollLinked, ViewRange, range_progress, scroll_progress_signal, scroll_progress_signal_along,
    use_scroll_viewport,
};
pub use scroll_viewports::{
    enclosing_scroll_viewport, scroll_takes_stroke, scroll_viewports_of, use_primary_scroll,
};
pub use snap::{Landing, Snap, SnapFling, SnapRest, snap_landing};
pub use step::{COARSE_STEP, FINE_STEP, step_factor};
pub use styled_container::{
    IntoChecked, IntoLinkTarget, IntoReachedBy, IntoRole, IntoToggled, KeyAnswer, LinkTarget,
    StyledContainer, box_transform, place_item, style_follows,
};
pub use surface::{ScaffoldPlace, Scrim, SurfaceScaffold, SurfaceTransition};
pub use surface_canvas::{
    NestedCanvas, SurfaceCanvas, SurfaceEnv, composite_surface, follow_box_event,
};
pub use surface_context::Surface;
pub use surface_fade::SurfaceFade;
pub use surface_font::{init_surface_font_family, set_font_family, use_font_family};
pub use surface_frame::SurfaceFrame;
pub use surface_links::{FollowedLink, LinkCatcher, LinkFollowing};
pub use surface_style::amend_surface;
pub use surface_title::{
    TitleParts, compose_title, init_surface_title, peek_surface_title, set_app_title,
    set_page_title, set_title_format, use_surface_title,
};
pub use surface_uri_schemes::{set_surface_uri_schemes, surface_uri_schemes};
#[cfg(feature = "svg")]
pub use svg::Svg;
pub use text::Text;
pub use text_editor::{
    Caret, EnterKey, Lines, PasteAnswer, PasteRequest, Scrub, TabKey, Underline,
};
pub use text_runs::{IntoRubyReading, TextRun, TextRuns, text_runs};
pub use text_selection::{CopiedAs, Selectable, use_text_selected};
pub use theme_core::follow_theme;
pub use theme_provider::{ScopeProvider, provide_theme};
pub use transform_origin::{TransformOrigin, box_transform_about};
pub use ui_tree::{Component, ComponentList, EventResult, NodeVec, RenderNode};
pub use virtual_list::{RowAlign, RowGroup, RunMotion, Sought, VirtualList, VirtualRows};
pub use window_root::WindowRoot;

/// Routes an event to the overlay layer before the widget tree sees it, telling a held stroke where the pointer went and resolving a live drag first, then Escape/Enter against the dismiss stack, ahead of `ui_tree`'s own pointer routing.
///
/// Every runner offers each event here first, a window's and a nested canvas's alike, so this is where any press says [the pointer took over](focus::pointer_took_over), and any key the keyboard did, in the surface it reaches, whatever goes on to take it.
pub fn dispatch_overlays(event: &platform_core::Event) -> EventResult {
    use platform_core::{Event, Key, KeyPress, NamedKey};
    let key = match event {
        Event::KeyPressed(KeyPress {
            key: Key::Named(key),
            ..
        }) => Some(key),
        _ => None,
    };
    match event {
        Event::PointerPressed { .. } => focus::pointer_took_over(),
        Event::KeyPressed(KeyPress { key, .. }) => focus::keyboard_took_over(key),
        _ => {}
    }
    pending_keys::follow(event);
    let telling = commands::Telling::of(event);
    if let Event::KeyPressed(press) = event
        && commands::continues(press, &telling)
    {
        return EventResult::Handled;
    }
    drag::follow_held(event);
    if matches!(event, Event::Scrolled { .. } | Event::ScrollEnded { .. })
        && drag::finger_holds_stroke()
    {
        return EventResult::Handled;
    }
    let canceled_drag = match event {
        Event::PointerPressed { button, .. } => drag::cancel_live_by(button),
        _ => key == Some(&NamedKey::Escape) && drag::cancel_live(),
    };
    if canceled_drag {
        telling.ended(|| PressOutcome::CanceledDrag);
        return EventResult::Handled;
    }
    // A focused editor gets first refusal on Escape and hands the keyboard to the dialog around it, so a second press closes the dialog: dismissing first would make Escape unable to leave a field without tearing down its form. No other control keeps Escape, so one holding focus — a slider just dragged — does not stand between it and the dialog. Enter goes past focus only where the focused control has no use for it: a button, a field or a spin button acts on it itself.
    let decided = match key {
        Some(NamedKey::Escape) => {
            !focus::text_entry_focused() && dismiss::dismiss_top(CloseCause::Escape)
        }
        Some(NamedKey::Enter) => {
            !focus::focused_consumes(platform_core::ConsumedKeys::ENTER) && dismiss::confirm_top()
        }
        _ => false,
    };
    if decided {
        telling.ended(|| match key {
            Some(NamedKey::Enter) => PressOutcome::ConfirmedLayer,
            _ => PressOutcome::ClosedLayer,
        });
        return EventResult::Handled;
    }
    let answer = focus::deliver(event, || ui_tree::dispatch_overlays(event));
    if answer == EventResult::Handled {
        telling.taken();
    }
    answer
}
