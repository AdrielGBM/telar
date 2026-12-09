//! The sheet a panel opened from a control stands on while the surface is narrow: a drawer's panel pinned below, over a scrim, holding the panel that would otherwise float beside the control. Whether a panel opens as one is decided once, as it opens, by [`Presentation::opening`], for every `popover`, `select`, `color_input`, `menu`, `context_menu` and submenu alike.

use std::rc::Rc;

use telar::{
    AlignItems, ControlSize, Handler, JustifyContent, LayoutError, LayoutItem, LayoutStyle,
    PointerButton, Rect, RectStyle, ShapeStyle, Side, StyledContainer, Transition, box_item,
    box_transform, effect, track_layout, untrack, use_surface_width, use_theme_tokens,
};

use crate::overlays::drawer::drawer::{DrawerSnap, Pinned};
use crate::overlays::drawer::drawer_handle::HandleReach;
use crate::shared;

/// How a panel opened from a control stands, decided as it opens and kept until it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presentation {
    /// Floating beside the control it opened from.
    Beside,
    /// On a sheet pinned to the bottom of the window.
    Sheet,
}

impl Presentation {
    /// How a panel opening now stands: on a sheet while the surface is narrower than the theme's `breakpoint_narrow`, else beside its control. Read without subscribing, so a surface resized while the panel is open leaves it as it opened.
    pub(crate) fn opening() -> Self {
        untrack(
            || match use_surface_width() < use_theme_tokens().breakpoint_narrow() {
                true => Self::Sheet,
                false => Self::Beside,
            },
        )
    }
}

/// What a sheet is drawn at and put away with.
pub(crate) struct Sheet {
    /// How large its handle and the lane the handle stands in are drawn.
    pub size: ControlSize,
    /// Puts the sheet away: a swipe that throws it down, or a press on its scrim.
    pub dismiss: Handler,
}

/// `panel` on a sheet pinned to the bottom of the window over a scrim, as a drawer below is, painted as `paint` says on the drawer's corners: it crosses in from the bottom edge with the drawer's motion, is as tall as `panel` up to all but the drawer's peek of the window, past which `panel` scrolls what it holds, and is put away by a press on the scrim or by a swipe down on it or on the grab handle over its top edge, a grip only the pointer drags.
///
/// It adds nothing a reader hears or Tab reaches: `panel` keeps its own role and name, and the overlay the sheet stands in is what makes it modal, as it is for a panel beside its control.
pub(crate) fn sheet(
    spec: Sheet,
    panel: Box<dyn LayoutItem>,
    paint: impl Fn(Rect) -> RectStyle + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let Sheet { size, dismiss } = spec;
    let pinned = Pinned::new(
        Side::Below,
        size,
        None,
        vec![DrawerSnap::Content],
        dismiss.clone(),
    );
    let swipe = pinned.swipe();

    let scrim = StyledContainer::new(
        LayoutStyle::column().absolute_fill(),
        |_| RectStyle::default().with_fill(shared::overlay()),
        Vec::new(),
    )?
    .presence(Transition::default())
    // Put away as the button goes down, as a press away from a panel beside its control is: a hand that presses and moves on never lets go over the scrim.
    .on_drag(move |_x, _y| dismiss.run())
    .drag_button(PointerButton::Secondary);
    pinned.backdrop().set(Some(scrim.layout_node()));

    let held = {
        let pinned = Rc::clone(&pinned);
        move || {
            let inset = pinned.inset();
            let held = LayoutStyle::column()
                .align_items(AlignItems::STRETCH)
                .min_width(0.0)
                .min_height(0.0)
                .margin_block_start(inset)
                .margin_block_end(inset)
                .margin_inline_start(inset)
                .margin_inline_end(inset)
                .padding_top(pinned.pad())
                .bordered();
            match pinned.max_height() {
                Some(max) => held.max_height(max),
                None => held,
            }
        }
    };
    let mut parts = pinned.handle(HandleReach::Pointer, None).build()?;
    parts.push(panel);
    let corners = {
        let pinned = Rc::clone(&pinned);
        move || pinned.corners()
    };
    let (shift, drag, let_go) = (Rc::clone(&swipe), Rc::clone(&swipe), swipe);
    let held = StyledContainer::new(
        held(),
        move |rect| paint(rect).with_radius(corners()),
        parts,
    )?
    .styled_by(held)
    .with_transform(move |rect| {
        let by = shift.shift();
        box_transform(rect, 0.0, 1.0, 1.0, by.x, by.y)
    })
    .on_drag(move |_x, _y| drag.drag())
    .on_drag_end(move |_x, _y| let_go.let_go())
    .drag_threshold(telar::DRAG_THRESHOLD)
    .input_opaque()
    .presence(shared::motion::crossing(pinned.side()));
    pinned.panel().set(Some(held.layout_node()));
    let laid = track_layout(held.layout_node()).expect("a sheet's panel is laid out");
    let whole = pinned.whole();
    effect(move || {
        let height = laid.get().height;
        if height > 0.0 && whole.peek() != height {
            whole.set(height);
        }
    });

    let frame = LayoutStyle::column()
        .absolute_fill()
        .justify_content(JustifyContent::END)
        .align_items(AlignItems::STRETCH);
    Ok(box_item(StyledContainer::new(
        frame,
        |_| RectStyle::default(),
        vec![box_item(scrim), box_item(held)],
    )?))
}

#[cfg(test)]
#[path = "sheet.test.rs"]
mod tests;
