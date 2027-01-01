//! The layout runtime as widgets reach it: creating nodes, tracking their rects, and the surface-local worlds those live in.

/// Empties the layout runtime for a fresh tree — and the cascade with it.
///
/// A replaced `LayoutRuntime` is a fresh `SlotMap` whose versions start over, so the next tree is handed the previous tree's `NodeId`s exactly. A declaration left behind therefore lands on whatever the next tree builds on that id, which never shows up as a failure: the text under a node nobody declared for simply comes out the wrong size.
///
/// **What this cannot do for you: dispose the previous tree's owners.** Anything still running from the old tree — an effect styling a node, a keyboard walk reading one — names ids the new tree now owns. The surface root is not the thing to dispose here, because it holds app-lifetime state that has nothing to do with the tree being replaced. Whoever mounted the old tree scoped it, and whoever replaces it disposes that scope.
///
/// # Panics
///
/// In a debug build, while a node on this runtime was built by an owner still running: a tree an [`OwnedBuild`](crate::OwnedBuild) holds that was not dropped before its replacement was started, or a tree built under no owner of its own, which nothing can drop.
pub fn reset_layout_runtime() {
    crate::disposal::assert_nothing_built_outlives_its_runtime();
    crate::inherit::reset_cascade();
    crate::annotation::reset();
    crate::anchor_line::reset();
    crate::input_region::reset();
    crate::joined::reset();
    crate::link::reset();
    crate::selection_handles::reset();
    crate::text_selection::reset();
    crate::inline_item::reset();
    crate::focus::forget_nodes();
    crate::presence::reset_exits();
    crate::cursor::reset();
    layout_reactive::reset_layout_runtime();
}
pub use layout_reactive::{
    NodeId, RelayoutHook, after_layout, frames_rows, layout_generation, layout_grid, layout_signal,
    live_node_count, mark_dirty, measure_again, new_container, new_container_holding,
    new_drawn_leaf, new_leaf, new_measured_leaf, node_builder, on_relayout, peek_direction,
    peek_surface_size, record_nodes, remove_node, remove_nodes, set_children, set_direction,
    set_display, set_height_share, set_layout_style, set_leading_margin, set_least_extent,
    set_min_height, set_safe_area_insets, set_sticky_view, set_surface_maximized,
    set_surface_scale_factor, set_surface_size, use_absolute_rect, use_direction,
    use_laid_out_surface_size, use_safe_area_insets, use_surface_height, use_surface_maximized,
    use_surface_scale_factor, use_surface_size, use_surface_width,
};

/// Stands `content` against the surface as declared at `site`, the empty box its parent holds: laid out at the surface's size, it inherits from `site`, takes input as `site` does, and is freed with it.
///
/// What an overlay's content and a fixed layer's are: drawn apart from where they are declared, but in every other way still there.
pub(crate) fn stand_against_surface(
    content: NodeId,
    site: NodeId,
) -> Result<crate::input_region::InputHandle, layout_core::LayoutError> {
    let input = declare_at(content, site)?;
    layout_reactive::free_with(content, site);
    Ok(input)
}

/// [`stand_against_surface`] for content that goes before `site` does and is freed by whoever built it.
pub(crate) fn declare_at(
    content: NodeId,
    site: NodeId,
) -> Result<crate::input_region::InputHandle, layout_core::LayoutError> {
    layout_reactive::lay_out_against_surface(content, site)?;
    crate::inherit::restructured();
    let mut input = crate::input_region::InputHandle::new();
    // Linked as hoisted: whether it takes input is asked of where it was declared, but its geometry is the surface's own.
    input.link(content, site, true);
    Ok(input)
}

/// Lays out `root` in the given space, measuring its text again first if a face has arrived since it was last measured. See [`layout_reactive::compute_layout`].
pub fn compute_layout(
    root: NodeId,
    width: layout_core::AvailableSpace,
    height: layout_core::AvailableSpace,
) -> Result<(), layout_core::LayoutError> {
    remeasure_stale_text();
    layout_reactive::compute_layout(root, width, height)
}

/// Re-lays out whatever changed since the last frame — including every text, once, when a face has arrived since it was measured. See [`layout_reactive::relayout_if_dirty`].
pub fn relayout_if_dirty() {
    remeasure_stale_text();
    layout_reactive::relayout_if_dirty();
}

fn remeasure_stale_text() {
    layout_reactive::remeasure_since(crate::text_metrics::follow_text_metrics_generation());
}
