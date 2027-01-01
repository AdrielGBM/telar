//! Layout made reactive: a taffy tree whose node rects are signals, so a widget re-renders when its box moves.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod context;
mod direction;
mod grid;
mod surface_size;

pub use direction::{
    DirectionContext, peek_direction, set_direction, set_surface_direction, use_direction,
    use_surface_direction,
};
pub use grid::{LayoutGridContext, layout_grid, set_layout_grid};
pub use surface_size::{
    SurfaceSizeContext, peek_surface_size, set_safe_area_insets, set_surface_maximized,
    set_surface_scale_factor, set_surface_size, use_laid_out_surface_size, use_safe_area_insets,
    use_surface_height, use_surface_maximized, use_surface_scale_factor, use_surface_size,
    use_surface_width,
};

pub use context::{
    Ancestors, HostsContext, LayoutContext, NodeRecording, ParentsContext, RelayoutHook,
    after_layout, ancestors, box_model, children, compute_layout, declared_css, detach_node,
    frames_rows, free_with, inherits_from, is_descendant_of, is_sticky, lay_out_against_surface,
    layout_generation, layout_passes, layout_signal, live_node_builders, live_node_count,
    mark_dirty, measure_again, name_contents, new_container, new_container_holding, new_drawn_leaf,
    new_leaf, new_measured_leaf, new_scroll, node_builder, on_relayout, parent, peek_display_none,
    peek_hidden, place_layout, record_nodes, relayout_if_dirty, remeasure_since, remove_node,
    remove_nodes, report_refused, reset_layout_runtime, runs_past_its_box, set_children,
    set_display, set_height_share, set_layout_style, set_leading_margin, set_least_extent,
    set_min_height, set_own_direction, set_scroll_content, set_scroll_gutter, set_sticky_view,
    sticky_displacement, use_absolute_rect, use_children, use_display_none, use_parent,
    use_stacking_level, use_unrounded_height, use_unrounded_width,
};
pub use layout_core::{
    AlignItems, AvailableSpace, Css, HeldBox, JustifyContent, LayoutError, LayoutStyle, MeasureFn,
    MeasureInput, Measured, NodeId, Occupancy, SizeDimension, StackingLevel, StickyAnchor,
    TemplateTrack,
};
