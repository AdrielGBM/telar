[logic]
use telar::motion::{Animated, plays_instantly};
use telar::{AlignItems, Axis, NodeId, use_membership};

use crate::display::carousel::context::Carousel;
use crate::shared::motion::settling;
use crate::strings;

/// One slide of a [`carousel`](crate::carousel): what it holds, as long along the carousel as its share of the view and as tall as the carousel's tallest slide, or its own height where the carousel follows the slide in view.
///
/// A reader hears it as a group named "2 of 5", or by its `label`, and called a slide. While it is out of view it takes no pointer, Tab passes it and no reader hears it, though it is still drawn as it slides in and out.
///
/// Built outside a [`carousel`](crate::carousel), it is a plain group of what it holds.
pub struct Props {
    /// What a reader calls the slide. `None` (the default) is where it stands, "2 of 5" in the locale's words, the localized `telar_components.one_of` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What the slide shows: a picture, a card, words, controls of its own.
    #[props(default)]
    pub children: Children,
}

let carousel = use_membership::<Carousel>();
let content = props.children.without_membership::<Carousel>();
let node: RwSignal<Option<NodeId>> = signal(None);
let member = carousel.map(|carousel| (carousel, carousel.join(node)));
let index = move || member.and_then(|(carousel, member)| carousel.index_of(member));
let shown = move || match carousel {
    Some(carousel) => index().is_some_and(|index| carousel.in_view().contains(&index)),
    None => true,
};
let label = props.label;
let name = move || match (label, carousel, index()) {
    (Some(label), _, _) => Some(label.get()),
    (None, Some(carousel), Some(index)) => Some(strings::text_with(
        strings::ONE_OF,
        &[
            ("position", &(index + 1).to_string()),
            ("count", &carousel.items().to_string()),
        ],
    )),
    _ => None,
};
let kind = move || carousel.map(|_| strings::text(strings::SLIDE));
let fades = carousel.is_some_and(|carousel| carousel.arrangement.fade);
let shade = fades.then(|| Animated::new(f32::from(untrack(shown)), settling()));
if let Some(shade) = shade {
    effect(move || {
        let to = f32::from(shown());
        untrack(|| match plays_instantly() {
            true => shade.jump(to),
            false => shade.retarget(to),
        });
    });
}
let opacity = move || shade.map(|shade| shade.get());
let along =
    move |axis: Axis| carousel.filter(|carousel| !fades && carousel.arrangement.axis == axis);
let length = move |axis: Axis| along(axis).map(|carousel| carousel.track().item);
let line = move |axis: Axis| {
    carousel?;
    let column =
        along(axis).and_then(|carousel| carousel.track().columns.get(index()?).copied());
    Some(column.map_or(1, |column| column as i16 + 1))
};
let start = carousel
    .filter(|carousel| carousel.arrangement.auto_height)
    .map(|_| AlignItems::START);

[view]
box track_node_id:node role:namedgroup a11y_label:(name()) role_description:(kind()) inert:(!shown()) opacity:(opacity()) min_width:0 min_height:0
        align_self:(start) width:(length(Axis::Horizontal)) height:(length(Axis::Vertical)) col_at:(line(Axis::Horizontal)) row_at:(line(Axis::Vertical))
    children content
