[logic]
use std::rc::Rc;

use crate::overlays::drawer::drawer::{DrawerSnap, Pinned};
use crate::overlays::drawer::drawer_handle::{DrawerHandleProps, HandleReach, drawer_handle};
use crate::shared;
use crate::shared::sheet::{Presentation, Scrim};
use telar::{
    CloseCause, CloseRequest, ControlSize, NodeId, PressAway, RwSignal, Side, untrack,
};

/// A panel standing as the width of the surface says: floating while it is wide, as `floating` sets the box it is shown in, beside its control or centered over the page, and on a sheet pinned to the bottom of the window over a scrim while it is narrow, painted as `style` amends it on the drawer's corners. The panel is built once: as the surface is resized across the breakpoint while it is open, it moves from one to the other rather than being built again, so what it holds, the keyboard inside it and what a reader knows of it stay as they are.
///
/// The form it moves into plays its entrance, the sheet crossing in from the bottom edge and a floating panel emerging as its `floating` box says, while the form it leaves is gone at once, so the panel is never drawn twice. The scrim fades in with the panel, behind its sheet alone or in either form as `scrim` says, staying put as the panel moves between forms it dims in both, and on the sheet it dims the page as far as the sheet is open, as a drawer's does, lighter as it is dragged down. Under reduced motion each stands in place at once.
///
/// On the sheet it is as tall as the panel up to all but the drawer's peek of the window, and is put away by a swipe down on it or on the grab handle over its top edge, a grip only the pointer drags, or by a press on the scrim unless `press_away` holds. It adds nothing a reader hears or Tab reaches either way: the panel keeps its own role and name, and the overlay it stands in is what makes it modal or leaves the page usable. In a modeless overlay, as a hover card's, the page around the panel keeps the pointer: the scrim and the sheet take it over themselves, and so must the box `floating` sets the panel in.
pub(crate) struct Props {
    /// How large the sheet's handle and the lane the handle stands in are drawn.
    pub size: ControlSize,
    /// Whether it stands on a sheet while the surface is narrow, rather than floating on any surface.
    #[props(default = true)]
    pub follows_width: bool,
    /// Puts the panel away, or holds it where it stood: a swipe that throws the sheet down, or a press on the scrim as `press_away` says.
    #[props(some, default)]
    pub dismiss: Option<Handler<fn(CloseRequest)>>,
    /// What a press on the scrim does: puts the panel away as it goes down, for a menu, or once it is let go, or [holds](PressAway::Holds) against it, for a dialog a stray press must not throw away.
    #[props(default = PressAway::DismissesOnRelease)]
    pub press_away: PressAway,
    /// Where the scrim dims the page.
    #[props(default = Scrim::OnSheet)]
    pub scrim: Scrim,
    /// Runs each time the sheet has finished crossing in.
    #[props(some, default)]
    pub on_arrived: Option<Handler>,
    /// Amends the paint of the sheet, all but its corners.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Receives the box of the sheet while the panel stands on it.
    #[props(default = signal(None))]
    pub track_sheet: RwSignal<Option<NodeId>>,
    /// The box the panel floats in, holding an `outlet` of the panel it is handed.
    pub floating: Template<Movable>,
    /// The panel.
    #[props(default)]
    pub children: Children,
}

let panel = Movable::of(props.children)?;
let (dims, follows_width) = (props.scrim, props.follows_width);
let dismiss = props
    .dismiss
    .unwrap_or_else(|| Handler::from(|_: CloseRequest| {}));
let presentation = memo(move || match follows_width {
    true => Presentation::now(),
    false => Presentation::Floating,
});
let on_sheet = move || presentation.get() == Presentation::Sheet;
let scrim_shown = move || match dims {
    Scrim::OnSheet => on_sheet(),
    Scrim::Never => false,
    Scrim::Always => true,
};
let sheet = props.track_sheet;
let pinned = Pinned::new(
    Side::Below,
    props.size,
    None,
    vec![DrawerSnap::Content],
    dismiss,
    sheet,
);
let swipe = pinned.swipe();
let (backdrop, whole) = (pinned.backdrop(), pinned.whole());
effect({
    let swipe = Rc::clone(&swipe);
    move || {
        if on_sheet() {
            untrack(|| swipe.reset());
        }
    }
});
let laid = signal(Rect::default());
effect(move || {
    let height = laid.get().height;
    if height > 0.0 && whole.peek() != height {
        whole.set(height);
    }
});
let style = props.style;
let on_drawer_corners = {
    let pinned = Rc::clone(&pinned);
    Handler::from(move |sheet: RectStyle, rect: Rect| {
        let corners = pinned.corners();
        amend_surface(sheet.with_radius(corners), rect, &style).with_radius(corners)
    })
};

[view]
box absolute:fill input_transparent
    box absolute:fill shown:(scrim_shown()) fill:(shared::overlay()) opacity:(if on_sheet() { swipe.openness() } else { 1.0 }) input_opaque presence:fade
            on_press_away:(move || dismiss.run(CloseRequest::new(CloseCause::PressAway))) press_away:(props.press_away)
    // Over the whole window, so a floating panel is placed against all of it, yet letting a press beside the panel through to the scrim or to what is under the frame.
    col absolute:fill justify:end align:stretch input_transparent track_node_id:backdrop
        match $presentation swap
            Presentation::Floating
                children props.floating with:panel
            Presentation::Sheet
                view sheet

[view "sheet"]
col align:stretch min_width:0 min_height:0 max_height:(pinned.max_height()) margin_top:(pinned.margins().top) margin_bottom:(pinned.margins().bottom)
        margin_start:(pinned.margins().start) margin_end:(pinned.margins().end)
        pad_top:(pinned.pad() + pinned.clear().top) pad_bottom:(pinned.clear().bottom) pad_start:(pinned.clear().start) pad_end:(pinned.clear().end)
        fill:(shared::surface()) stroke:(shared::border()) stroke_width:(shared::border_width()) surface:(Some(on_drawer_corners))
        translate_x:(swipe.shift().x) translate_y:(swipe.shift().y)
        drag_threshold:(telar::DRAG_THRESHOLD) on_drag:(|_x, _y| swipe.drag()) on_drag_end:(|_x, _y| swipe.let_go()) on_drag_cancel:(|| swipe.give_up())
        presence:(shared::motion::crossing(Side::Below)) on_arrived:props.on_arrived track_node_id:sheet track_rect:laid input_opaque
    drawer_handle swipe:(Rc::clone(&swipe)) side:Side::Below size:(props.size) clear:(pinned.clear()) reach:HandleReach::Pointer
    outlet panel shrink:1 min_width:0 min_height:0
