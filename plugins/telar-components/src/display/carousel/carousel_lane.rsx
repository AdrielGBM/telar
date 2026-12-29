[logic]
use std::cell::Cell;

use telar::motion::{Animated, plays_instantly};
use telar::{AlignItems, Axis, SizeDimension};

use crate::display::carousel::context::Carousel;

/// What a [`carousel`](crate::carousel)'s items stand in: one row of columns as long as each item along a horizontal carousel, one column of rows down a vertical one, with the room the ends keep before the first and after the last, or one cell they share where it fades. It is as tall as its tallest item, or, where the carousel follows the item in view, as tall as that one, over the theme's `motion_long`, at once the first time and under reduced motion.
pub(crate) struct Props {
    /// The carousel whose items it holds.
    pub carousel: Carousel,
    /// The items: [`carousel_item`](crate::carousel_item)s.
    #[props(default)]
    pub children: Children,
}

let carousel = props.carousel;
let arrangement = carousel.arrangement;
let content = carousel.content;
let follows_height = arrangement.auto_height && arrangement.axis == Axis::Horizontal;
let height = follows_height.then(|| Animated::new(0.0_f32, crate::shared::motion::settling()));
if let Some(height) = height {
    let first = Cell::new(true);
    effect(move || {
        let Some(to) = carousel.shown_height() else {
            return;
        };
        untrack(|| match first.replace(false) || plays_instantly() {
            true => height.jump(to),
            false => height.retarget(to),
        });
    });
}
let tall = move || height.map(|height| height.get());
let align = height.map(|_| AlignItems::START);
let across = (arrangement.fade || arrangement.axis == Axis::Vertical)
    .then_some(SizeDimension::Percent(1.0));
let ends =
    move |axis: Axis| (!arrangement.fade && arrangement.axis == axis).then(|| carousel.track());
let lead = move |axis: Axis| ends(axis).map(|track| track.lead);
let trail = move |axis: Axis| ends(axis).map(|track| track.trail);

[view]
grid cols(auto) track_node_id:content width:(across) height:(tall()) align:(align) gap:(arrangement.gap)
        pad_start:(lead(Axis::Horizontal)) pad_end:(trail(Axis::Horizontal)) pad_top:(lead(Axis::Vertical)) pad_bottom:(trail(Axis::Vertical))
    children props.children member_of:(carousel)
