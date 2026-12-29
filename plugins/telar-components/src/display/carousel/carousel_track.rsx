[logic]
use telar::{
    Axis, DRAG_THRESHOLD, Direction, NodeId, OwnerCell, Rect, ScrollViewport, use_direction_at,
    use_theme_tokens,
};

use crate::display::carousel::carousel_lane::{CarouselLaneProps, carousel_lane};
use crate::display::carousel::context::Carousel;
use crate::shared::LINE_ROOM;

/// What a [`carousel`](crate::carousel) shows its items on: a scroll that snaps at each position, slid by a finger, a mouse, a touchpad, the wheel or the carousel's own moves, or one cell where each fades in as it comes into view and a swipe across it, as long as the theme's `motion_swipe_share` of it, moves on: toward the end of the line to the next item, toward its start to the one before. A swipe given up before it is let go moves on from nothing.
pub(crate) struct Props {
    /// The carousel whose items it shows.
    pub carousel: Carousel,
    /// What the scroll the items slide along is called while it is a Tab stop of its own, as it is while nothing in view in it is one.
    #[props(into)]
    pub label: Reactive<String>,
    /// The items: [`carousel_item`](crate::carousel_item)s.
    #[props(default)]
    pub children: Children,
}

let carousel = props.carousel;
let arrangement = carousel.arrangement;
let axis = arrangement.axis;
let align = arrangement.align;
let slot = carousel.slot;
let step = move || carousel.step();
let fading: RwSignal<Rect> = signal(Rect::default());
let sliding: RwSignal<Option<ScrollViewport>> = signal(None);
let view = carousel.view;
effect(move || {
    let shown = match sliding.get() {
        Some(viewport) => viewport.rect().get(),
        None => fading.get(),
    };
    untrack(|| view.set_if_changed(axis.of((shown.width, shown.height))));
});
let cell: RwSignal<Option<NodeId>> = signal(None);
let pressed = OwnerCell::new(None::<(f32, f32)>);
let press = move |x: f32, y: f32| {
    pressed.update(|at| {
        at.get_or_insert((x, y));
    });
};
let give_up = move || pressed.update(|at| *at = None);
let let_go = move |x: f32, y: f32| {
    let Some((from_x, from_y)) = pressed.get() else {
        return;
    };
    give_up();
    let toward_end = match axis {
        Axis::Horizontal => match cell.peek().map(use_direction_at) {
            Some(Direction::Rtl) => x - from_x,
            _ => from_x - x,
        },
        Axis::Vertical => from_y - y,
    };
    if toward_end.abs() >= use_theme_tokens().motion_swipe_share() * view.peek() {
        carousel.walk(if toward_end > 0.0 { 1 } else { -1 });
    }
};

[view]
if arrangement.fade
    box track_node_id:cell track_rect:fading width:100% min_width:0 drag_threshold:(DRAG_THRESHOLD)
            on_drag:press on_drag_end:let_go on_drag_cancel:give_up
        carousel_lane carousel:carousel
            children props.children
else if axis == Axis::Horizontal
    scroll track_viewport:sliding width:100% min_width:0 min_height:0 margin_top:(-LINE_ROOM) margin_bottom:(-LINE_ROOM) pad_y:(LINE_ROOM)
            snap_x:(align) snap_near:(arrangement.free) snap_several:(arrangement.free) snap_every:(step()) snapped:slot
            a11y_label:$props.label drag_scrolls bars_hidden wheel_scrolls_sideways
        carousel_lane carousel:carousel
            children props.children
else
    scroll track_viewport:sliding width:100% min_width:0 min_height:0 grow:1
            snap_y:(align) snap_near:(arrangement.free) snap_several:(arrangement.free) snap_every:(step()) snapped:slot
            a11y_label:$props.label drag_scrolls bars_hidden
        carousel_lane carousel:carousel
            children props.children
