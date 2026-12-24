//! Where a panel stands: floating while the surface is wide, beside the control it opened from or, for a dialog, centered over the page, and while it is narrow on a sheet, a drawer's panel pinned below over a scrim. [`Presentation::now`] says which for every `popover`, `select`, `color_input`, `menu`, `context_menu`, submenu and held `hover_card` alike, and for a `dialog` that becomes a drawer when narrow, and [`standing`] moves a panel that is open from one to the other as the surface crosses the theme's `breakpoint_narrow`.

use std::rc::Rc;

use telar::{
    AlignItems, ControlSize, Handler, JustifyContent, LayoutError, LayoutItem, LayoutStyle,
    Movable, NodeId, PointerButton, PressAway, ReactiveList, Rect, RectStyle, RwSignal, ShapeStyle,
    Side, StyledContainer, Transition, box_item, box_transform, effect, layout_signal, memo,
    signal, untrack, use_context, use_surface_width, use_theme_tokens,
};

use crate::overlays::drawer::drawer::{DrawerSnap, Pinned};
use crate::overlays::drawer::drawer_handle::HandleReach;
use crate::shared;

/// How a panel stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Presentation {
    /// Floating over the page: beside the control it opened from, or centered, as a dialog is.
    Floating,
    /// On a sheet pinned to the bottom of the window.
    Sheet,
}

impl Presentation {
    /// How a panel that follows the surface's width stands now: on a sheet while the surface is narrower than the theme's `breakpoint_narrow`, else floating. Read reactively, so a panel open as the surface is resized across it changes its stand.
    pub(crate) fn now() -> Self {
        match use_surface_width() < use_theme_tokens().breakpoint_narrow() {
            true => Self::Sheet,
            false => Self::Floating,
        }
    }
}

/// What a control built inside a panel opened from a control finds in force: it may come to stand on a sheet, where it takes the sheet's whole width.
#[derive(Clone, Copy, telar::Context)]
pub(crate) struct OnPanel;

/// Whether a control built here stands on a sheet now, where it takes the sheet's whole width rather than the width it prefers. Asks once, as it is called, whether it is inside a panel, and then follows the surface reactively, as the panel moves between its sheet and beside its control.
pub(crate) fn filling() -> impl Fn() -> bool + Clone + 'static {
    let on_panel = use_context::<OnPanel>().is_some();
    move || on_panel && Presentation::now() == Presentation::Sheet
}

/// What a sheet is drawn at and put away with.
#[derive(Clone)]
pub(crate) struct Sheet {
    /// How large its handle and the lane the handle stands in are drawn.
    pub size: ControlSize,
    /// Puts the sheet away: a swipe that throws it down, or a press on its scrim that [dismisses](PressAway::Dismisses).
    pub dismiss: Handler,
    /// What a press on the scrim does: puts the panel away, or [holds](PressAway::Holds) against it, for a dialog a stray press must not throw away.
    pub press_away: PressAway,
    /// Where the scrim dims the page.
    pub scrim: Scrim,
    /// Runs each time the sheet has finished crossing in.
    pub on_arrived: Option<Handler>,
}

/// Where the scrim behind a panel [`standing`] as the surface says dims the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scrim {
    /// Only behind the sheet: a panel floating beside its control leaves the page as it is.
    OnSheet,
    /// Behind the panel in either form: a dialog dims the page centered over it as it does on its sheet.
    Always,
}

/// The box `panel` is shown in, beside its control or on a sheet: as large as what the panel holds, up to the room the box around it leaves, past which the panel scrolls what it holds.
fn outlet_style() -> LayoutStyle {
    LayoutStyle::column()
        .align_items(AlignItems::STRETCH)
        .min_width(0.0)
        .min_height(0.0)
        .flex_shrink(1.0)
}

/// `panel`, built once, standing as `stands` says, read reactively: [`Presentation::now`] for a panel that follows the surface's width. Floating, it stands as `floating` sets the box it is shown in, beside its control or centered over the page; on a sheet, it is pinned to the bottom of the window over a scrim, painted as `paint` says on the drawer's corners. As the surface is resized across the breakpoint while it is open, the panel moves from one to the other rather than being built again, so what it holds, the keyboard inside it and what a reader knows of it stay as they are.
///
/// The form it moves into plays its entrance, the sheet crossing in from the bottom edge and a floating panel emerging as its `floating` box says, while the form it leaves is gone at once, so the panel is never drawn twice. The scrim fades in with the panel, behind its sheet alone or in either form as `sheet.scrim` says, staying put as the panel moves between forms it dims in both, and on the sheet it dims the page as far as the sheet is open, as a drawer's does, lighter as it is dragged down. Under reduced motion each stands in place at once.
///
/// On the sheet it is as tall as `panel` up to all but the drawer's peek of the window, and is put away by a swipe down on it or on the grab handle over its top edge, a grip only the pointer drags, or by a press on the scrim unless `sheet.press_away` holds. It adds nothing a reader hears or Tab reaches either way: `panel` keeps its own role and name, and the overlay it stands in is what makes it modal or leaves the page usable. In a modeless overlay, as a hover card's, the page around the panel keeps the pointer: the scrim and the sheet take it over themselves, and so must the box `floating` sets the panel in.
pub(crate) fn standing(
    panel: Movable,
    stands: impl Fn() -> Presentation + 'static,
    floating: impl Fn(Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    sheet: Sheet,
    paint: impl Fn(Rect) -> RectStyle + 'static,
) -> Result<Standing, LayoutError> {
    let painted = signal(None);
    let presentation = memo(stands);
    let on_sheet = move || presentation.get() == Presentation::Sheet;
    let dims = sheet.scrim;
    let scrim_box = move || {
        LayoutStyle::column()
            .absolute_fill()
            .shown(dims == Scrim::Always || on_sheet())
    };
    let pinned = Pinned::new(
        Side::Below,
        sheet.size,
        None,
        vec![DrawerSnap::Content],
        sheet.dismiss.clone(),
    );
    let swipe = pinned.swipe();
    let scrim = StyledContainer::new(
        scrim_box(),
        |_| RectStyle::default().with_fill(shared::overlay()),
        Vec::new(),
    )?
    .styled_by(scrim_box)
    .with_opacity(move || match on_sheet() {
        true => swipe.openness(),
        false => 1.0,
    })
    .input_opaque()
    .presence(Transition::default());
    let scrim = match sheet.press_away {
        PressAway::Dismisses => {
            let dismiss = sheet.dismiss;
            // Put away as the button goes down, as a press away from a panel beside its control is: a hand that presses and moves on never lets go over the scrim.
            scrim
                .on_drag(move |_x, _y| dismiss.run())
                .drag_button(PointerButton::Secondary)
        }
        PressAway::Holds => scrim,
    };
    pinned.backdrop().set(Some(scrim.layout_node()));
    let paint: Rc<dyn Fn(Rect) -> RectStyle> = Rc::new(paint);
    let on_arrived = sheet.on_arrived;
    let forms = ReactiveList::swapping(
        LayoutStyle::column()
            .flex_grow(1.0)
            .min_height(0.0)
            .justify_content(JustifyContent::END)
            .align_items(AlignItems::STRETCH),
        move || vec![presentation.get()],
        |form: &Presentation| *form,
        move |form| {
            let outlet = box_item(panel.outlet(outlet_style())?);
            let shown = match form {
                Presentation::Floating => floating(outlet),
                Presentation::Sheet => {
                    sheet_form(&pinned, outlet, Rc::clone(&paint), on_arrived.clone())
                }
            }?;
            painted.set(Some(shown.layout_node()));
            Ok(shown)
        },
    )?;
    // Over the whole window, so a floating panel is placed against all of it, yet letting a press beside the panel through to the scrim or to what is under the frame.
    let over = StyledContainer::new(
        LayoutStyle::column().absolute_fill(),
        |_| RectStyle::default(),
        vec![box_item(forms)],
    )?
    .input_transparent();
    let item = box_item(
        StyledContainer::new(
            LayoutStyle::column().absolute_fill(),
            |_| RectStyle::default(),
            vec![box_item(scrim), box_item(over)],
        )?
        .input_transparent(),
    );
    Ok(Standing { item, painted })
}

/// A panel standing as [`standing`] sets it.
pub(crate) struct Standing {
    /// The panel floating or on its sheet, with the scrim it stands over.
    pub item: Box<dyn LayoutItem>,
    /// The box `paint` paints in the form the panel is shown in now, `floating`'s or the sheet: what is drawn in the panel's paint over it is laid over this box, so the two line up.
    pub painted: RwSignal<Option<NodeId>>,
}

/// The sheet `panel` stands on, laid out and moved by `pinned` as a drawer below is, standing whole each time the panel moves onto it, and running `on_arrived` each time it has crossed in.
fn sheet_form(
    pinned: &Rc<Pinned>,
    panel: Box<dyn LayoutItem>,
    paint: Rc<dyn Fn(Rect) -> RectStyle>,
    on_arrived: Option<Handler>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let swipe = pinned.swipe();
    untrack(|| swipe.reset());

    let held = {
        let pinned = Rc::clone(pinned);
        move || {
            let (margins, clear) = (pinned.margins(), pinned.clear());
            let held = LayoutStyle::column()
                .align_items(AlignItems::STRETCH)
                .min_width(0.0)
                .min_height(0.0)
                .margin_block_start(margins.top)
                .margin_block_end(margins.bottom)
                .margin_inline_start(margins.start)
                .margin_inline_end(margins.end)
                .padding_top(pinned.pad() + clear.top)
                .padding_bottom(clear.bottom)
                .padding_start(clear.start)
                .padding_end(clear.end)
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
        let pinned = Rc::clone(pinned);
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
    .presence(shared::motion::crossing(pinned.side()))
    .maybe_on_arrived(on_arrived);
    pinned.panel().set(Some(held.layout_node()));
    let laid = layout_signal(held.layout_node()).expect("a sheet's panel is laid out");
    let whole = pinned.whole();
    effect(move || {
        let height = laid.get().height;
        if height > 0.0 && whole.peek() != height {
            whole.set(height);
        }
    });
    Ok(box_item(held))
}

#[cfg(test)]
#[path = "sheet.test.rs"]
mod tests;
