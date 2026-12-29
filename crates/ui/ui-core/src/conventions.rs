//! The [`SurfaceConventions`] a surface was put on, kept in that surface's own worlds.

use platform_core::{ConsumedKeys, KeySequence, SurfaceConventions, keyboard_convention};

/// What a surface does by itself with the tree on it, and the chords it never hands that tree.
#[derive(Clone, Copy, Default)]
struct OwnWork {
    reads_elements: bool,
    scrolls_content: bool,
    selects_text: bool,
    reserved_keys: ConsumedKeys,
}

reactive_core::surface_local! {
    /// What the active surface does by itself.
    slot OWN_WORK: OwnWork = OwnWork::default();
    access with_own_work, with_own_work_ref;
    context OwnWorkContext;
}

/// Puts the active surface on `conventions`, what the platform showing it says about it. Whatever hosts a tree calls this before building it, as a runner does for its window and a canvas for its own surface.
pub fn set_surface_conventions(conventions: SurfaceConventions) {
    let SurfaceConventions {
        grid,
        keyboard,
        smooth_wheel,
        reserved_keys,
        focus_boundary,
        reads_elements,
        scrolls_content,
        selects_text,
    } = conventions;
    layout_reactive::set_layout_grid(grid);
    platform_core::set_keyboard_convention(keyboard);
    ui_tree::set_smooth_wheel(smooth_wheel);
    crate::focus::set_boundary(focus_boundary);
    with_own_work(|own| {
        *own = OwnWork {
            reads_elements,
            scrolls_content,
            selects_text,
            reserved_keys,
        }
    });
}

/// The conventions the active surface was put on: the defaults until [`set_surface_conventions`] is called in it.
pub fn surface_conventions() -> SurfaceConventions {
    let OwnWork {
        reads_elements,
        scrolls_content,
        selects_text,
        reserved_keys,
    } = with_own_work_ref(|own| *own);
    SurfaceConventions {
        grid: layout_reactive::layout_grid(),
        keyboard: platform_core::keyboard_convention(),
        smooth_wheel: ui_tree::smooth_wheel(),
        reserved_keys,
        focus_boundary: crate::focus::boundary(),
        reads_elements,
        scrolls_content,
        selects_text,
    }
}

/// [`SurfaceConventions::reads_elements`] of the active surface.
pub(crate) fn reads_elements() -> bool {
    with_own_work_ref(|own| own.reads_elements)
}

/// [`SurfaceConventions::scrolls_content`] of the active surface.
pub(crate) fn scrolls_content() -> bool {
    with_own_work_ref(|own| own.scrolls_content)
}

/// [`SurfaceConventions::selects_text`] of the active surface.
pub(crate) fn selects_text() -> bool {
    with_own_work_ref(|own| own.selects_text)
}

/// Whether what shows the active surface keeps a step of `keys` for itself ([`SurfaceConventions::reserved_keys`]), so that nothing in it can ever run on them: what a person who picks a shortcut has to be told.
pub fn host_reserves(keys: &KeySequence) -> bool {
    let convention = keyboard_convention();
    let reserved = with_own_work_ref(|own| own.reserved_keys);
    keys.steps()
        .any(|step| reserved.intersects(step.consumed_keys(convention)))
}

/// The active surface shown as a document, for a test of what a tree tells one, until this is dropped.
#[must_use = "the surface is drawn again once this is dropped"]
pub struct OnADocument(SurfaceConventions);

/// Shows the active surface as a document until what this returns is dropped. See [`SurfaceConventions::as_document`].
pub fn on_a_document() -> OnADocument {
    let was = surface_conventions();
    set_surface_conventions(was.as_document());
    OnADocument(was)
}

impl Drop for OnADocument {
    fn drop(&mut self) {
        set_surface_conventions(self.0);
    }
}

#[cfg(test)]
#[path = "conventions.test.rs"]
mod tests;
