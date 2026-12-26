//! [`carousel_track`]: what a [`carousel`](crate::carousel) shows its items on, a scroll they slide along or a cell they fade in and out of.

use std::cell::Cell;
use std::rc::Rc;

use telar::motion::{Animated, plays_instantly};
use telar::{
    AlignItems, Axis, Children, Container, DRAG_THRESHOLD, Direction, LayoutError, LayoutItem,
    LayoutScrollArea, LayoutStyle, Props, Reactive, RectStyle, SizeDimension, Snap,
    StyledContainer, TemplateTrack, box_item, effect, untrack, use_direction_at, use_theme_tokens,
};

use crate::display::carousel::context::{Carousel, CarouselContext};
use crate::shared::LINE_ROOM;

/// What a [`carousel_track`] shows.
#[derive(Props)]
pub(crate) struct CarouselTrackProps {
    /// The carousel whose items it shows.
    pub carousel: Rc<Carousel>,
    /// What the scroll the items slide along is called while it is a Tab stop of its own, as it is while nothing in view in it is one.
    #[props(into)]
    pub label: Reactive<String>,
    /// The items: [`carousel_item`](crate::carousel_item)s.
    #[props(default)]
    pub children: Children,
}

/// The items of a carousel on a scroll that snaps at each position, slid by a finger, a mouse, a touchpad, the wheel or the carousel's own moves, or stacked in one cell where each fades in as it comes into view and a swipe across it moves on; as tall as the tallest item, or, where the carousel follows the item in view, as tall as it, over the theme's `motion_long`.
pub(crate) fn carousel_track(
    props: CarouselTrackProps,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let CarouselTrackProps {
        carousel,
        label,
        children,
    } = props;
    let items = children.build_with_membership(CarouselContext {
        carousel: Rc::clone(&carousel),
    })?;
    let height = shown_height(&carousel);
    let style = {
        let carousel = Rc::clone(&carousel);
        move || content(&carousel, height.as_ref().map(|height| height.get()))
    };
    let held = Container::new(untrack(&style), items)?.styled_by(style);
    carousel.content.set(Some(held.layout_node()));
    match carousel.arrangement.fade {
        true => fading(carousel, held),
        false => sliding(carousel, held, label),
    }
}

/// The scroll a sliding carousel's items stand on.
fn sliding(
    carousel: Rc<Carousel>,
    held: Container,
    label: Reactive<String>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let arrangement = carousel.arrangement;
    let mut handed = None;
    let style = LayoutStyle::new()
        .width(SizeDimension::Percent(1.0))
        .min_width(0.0)
        .min_height(0.0);
    let style = match arrangement.axis {
        Axis::Horizontal => style
            .margin_top(-LINE_ROOM)
            .margin_bottom(-LINE_ROOM)
            .pad_y(LINE_ROOM),
        Axis::Vertical => style.grow(1.0),
    };
    let scroll = LayoutScrollArea::new_with(style, |viewport| {
        handed = Some(viewport);
        Ok(box_item(held))
    })?;
    let snap = Snap::new(arrangement.axis, arrangement.align);
    let snap = match arrangement.free {
        true => snap.near().several(),
        false => snap,
    };
    let stepped = Rc::clone(&carousel);
    let scroll = scroll
        .snap(snap)
        .snap_every(move || stepped.step())
        .snapped(carousel.slot)
        .drag_scrolls()
        .bars_hidden()
        .stop_label(move || label.get());
    let scroll = match arrangement.axis {
        Axis::Horizontal => scroll.wheel_scrolls_sideways(),
        Axis::Vertical => scroll,
    };
    let viewport = handed.expect("a scroll area builds its content before it returns");
    let rect = viewport.rect();
    let view = carousel.view;
    effect(move || {
        let rect = rect.get();
        let along = match arrangement.axis {
            Axis::Horizontal => rect.width,
            Axis::Vertical => rect.height,
        };
        untrack(|| view.set_if_changed(along));
    });
    Ok(box_item(scroll))
}

/// The cell a fading carousel's items share, which a swipe across, as long as the theme's `motion_swipe_share` of it, moves on from: toward the end of the line to the next item, toward its start to the one before. One given up before it is let go moves on from nothing.
fn fading(carousel: Rc<Carousel>, held: Container) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let pressed: Rc<Cell<Option<(f32, f32)>>> = Rc::default();
    let cell = StyledContainer::new(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0))
            .min_width(0.0),
        |_| RectStyle::default(),
        vec![box_item(held)],
    )?
    .drag_threshold(DRAG_THRESHOLD);
    let node = cell.layout_node();
    let view = carousel.view;
    let rect = telar::layout_signal(node).expect("a box is laid out once built");
    let axis = carousel.arrangement.axis;
    effect(move || {
        let rect = rect.get();
        let along = match axis {
            Axis::Horizontal => rect.width,
            Axis::Vertical => rect.height,
        };
        untrack(|| view.set_if_changed(along));
    });
    let (start, given_up) = (Rc::clone(&pressed), Rc::clone(&pressed));
    let cell = cell
        .on_drag(move |x, y| {
            if start.get().is_none() {
                start.set(Some((x, y)));
            }
        })
        .on_drag_end(move |x, y| {
            let Some((from_x, from_y)) = pressed.take() else {
                return;
            };
            let toward_end = match axis {
                Axis::Horizontal => match use_direction_at(node) {
                    Direction::Rtl => x - from_x,
                    _ => from_x - x,
                },
                Axis::Vertical => from_y - y,
            };
            if toward_end.abs() >= use_theme_tokens().motion_swipe_share() * view.peek() {
                carousel.walk(if toward_end > 0.0 { 1 } else { -1 });
            }
        })
        .on_drag_cancel(move || given_up.set(None));
    Ok(box_item(cell))
}

/// The height the box holding the items is drawn at, following the item in view over the theme's `motion_long`, at once the first time and under reduced motion; `None` where the carousel is as tall as its tallest item.
fn shown_height(carousel: &Rc<Carousel>) -> Option<Animated<f32>> {
    let arrangement = carousel.arrangement;
    if !arrangement.auto_height || arrangement.axis == Axis::Vertical {
        return None;
    }
    let height = Animated::new(0.0, crate::shared::motion::settling());
    let carousel = Rc::clone(carousel);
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
    Some(height)
}

/// How the box holding the items lays them out: in one row of columns as long as each item along a horizontal carousel, one column of rows down a vertical one, with the room the ends keep before the first and after the last, or all in one cell when it fades; `height` tall where it follows the item in view.
fn content(carousel: &Carousel, height: Option<f32>) -> LayoutStyle {
    let arrangement = carousel.arrangement;
    let style = LayoutStyle::new().display_grid();
    let style = match height {
        Some(height) => style.height(height).align(AlignItems::START),
        None => style,
    };
    if arrangement.fade {
        return style.width(SizeDimension::Percent(1.0));
    }
    let track = carousel.track();
    let lane = vec![TemplateTrack::px(track.item)];
    match arrangement.axis {
        Axis::Horizontal => style
            .gap(arrangement.gap)
            .auto_cols(lane)
            .pad_start(track.lead)
            .pad_end(track.trail),
        Axis::Vertical => style
            .gap(arrangement.gap)
            .auto_rows(lane)
            .width(SizeDimension::Percent(1.0))
            .pad_top(track.lead)
            .pad_bottom(track.trail),
    }
}
