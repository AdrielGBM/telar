//! [`carousel_item`]: one slide of a [`carousel`](crate::carousel).

use std::rc::Rc;

use telar::focus::Role;
use telar::motion::{Animated, plays_instantly};
use telar::{
    Accessible, Axis, Children, LayoutError, LayoutItem, LayoutStyle, NodeId, Props, Reactive,
    RectStyle, RwSignal, StyledContainer, box_item, effect, signal, untrack, use_membership,
};

use crate::display::carousel::context::{Carousel, CarouselContext};
use crate::strings;

/// What a [`carousel_item`] holds.
#[derive(Props)]
pub struct CarouselItemProps {
    /// What a reader calls the slide. `None` (the default) is where it stands, "2 of 5" in the locale's words, the localized `telar_components.one_of` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What the slide shows: a picture, a card, words, controls of its own.
    #[props(default)]
    pub children: Children,
}

/// One slide of a [`carousel`](crate::carousel): what it holds, as long along the carousel as its share of the view and as tall as the carousel's tallest slide, or its own height where the carousel follows the slide in view.
///
/// A reader hears it as a group named "2 of 5", or by its `label`, and called a slide. While it is out of view it takes no pointer, Tab passes it and no reader hears it, though it is still drawn as it slides in and out.
///
/// Built outside a [`carousel`](crate::carousel), it is a plain group of what it holds.
pub fn carousel_item(props: CarouselItemProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let CarouselItemProps { label, children } = props;
    let carousel = use_membership::<CarouselContext>().map(|joined| joined.carousel);
    let held = children.without_membership::<CarouselContext>().build()?;
    let Some(carousel) = carousel else {
        let alone = StyledContainer::new(
            LayoutStyle::new().flex_column(),
            |_| RectStyle::default(),
            held,
        )?
        .role(Role::NamedGroup);
        return Ok(box_item(match label {
            Some(label) => alone.a11y_label(move || label.get()),
            None => alone,
        }));
    };
    let node: RwSignal<Option<NodeId>> = signal(None);
    let member = carousel.join(node);
    let index = {
        let carousel = Rc::clone(&carousel);
        move || carousel.index_of(member)
    };
    let shown = {
        let (carousel, index) = (Rc::clone(&carousel), index.clone());
        move || index().is_some_and(|index| carousel.in_view().contains(&index))
    };
    let style = {
        let (carousel, index) = (Rc::clone(&carousel), index.clone());
        move || placed(&carousel, index())
    };
    let name = {
        let (carousel, index) = (Rc::clone(&carousel), index.clone());
        move || match (&label, index()) {
            (Some(label), _) => label.get(),
            (None, Some(index)) => strings::text_with(
                strings::ONE_OF,
                &[
                    ("position", &(index + 1).to_string()),
                    ("count", &carousel.items().to_string()),
                ],
            ),
            (None, None) => String::new(),
        }
    };
    let item = StyledContainer::new(untrack(&style), |_| RectStyle::default(), held)?
        .styled_by(style)
        .role(Role::NamedGroup)
        .a11y_label(name)
        .a11y_role_description(|| strings::text(strings::SLIDE))
        .inert({
            let shown = shown.clone();
            move || !shown()
        });
    let item = match carousel.arrangement.fade {
        true => {
            let opacity = Animated::new(
                f32::from(untrack(&shown)),
                crate::shared::motion::settling(),
            );
            effect(move || {
                let to = f32::from(shown());
                untrack(|| match plays_instantly() {
                    true => opacity.jump(to),
                    false => opacity.retarget(to),
                });
            });
            item.with_opacity(move || opacity.get())
        }
        false => item,
    };
    node.set(Some(item.layout_node()));
    Ok(box_item(item))
}

/// How the item at `index` of `carousel` is laid out: as long as its share of the view along the track and in its column there, or in the one cell every item of a fading carousel shares.
fn placed(carousel: &Carousel, index: Option<usize>) -> LayoutStyle {
    let style = LayoutStyle::new()
        .flex_column()
        .min_width(0.0)
        .min_height(0.0);
    let Some(index) = index else {
        return style;
    };
    let auto_height = carousel.arrangement.auto_height;
    let style = match auto_height {
        true => style.align_self_start(),
        false => style,
    };
    if carousel.arrangement.fade {
        return style.grid_column(1, 1).grid_row(1, 1);
    }
    let track = carousel.track();
    let line = track
        .columns
        .get(index)
        .map_or(1, |column| *column as i16 + 1);
    match carousel.arrangement.axis {
        Axis::Horizontal => style.width(track.item).grid_column(line, 1).grid_row(1, 1),
        Axis::Vertical => style.height(track.item).grid_row(line, 1).grid_column(1, 1),
    }
}
