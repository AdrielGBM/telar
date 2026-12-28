[logic]
use std::rc::Rc;
use std::time::Duration;

use crate::display::carousel::context::{Arrangement, Carousel, Handlers};
use crate::display::carousel::track::{CarouselTrackProps, carousel_track};
use crate::shared::{self, IconContent, Mark};
use crate::strings;
use telar::focus::{holds_focus_within, pass_to, stops_in};
use telar::{
    Align, Axis, ControlSize, Direction, Key, NamedKey, NodeId, Press, Tone, use_direction_at,
};

/// Where a [`carousel`] draws Previous and Next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum CarouselArrows {
    /// Under the slides, at the end of the row of controls, after the dots.
    #[default]
    Beside,
    /// Over the slides, Previous at their start edge and Next at their end, centered across them, filled so they read over a picture; above and below them in a vertical carousel.
    Over,
    /// Not drawn, for a carousel moved by its dots, a finger, a drag and the wheel: it needs its `dots`, the controls the keyboard walks it from, and is an error when it is built without them.
    Hidden,
}

/// A row of slides shown a few at a time: pictures, cards, the screens of an introduction, a feature to see one after another. It holds [`carousel_item`](crate::carousel_item)s, laid side by side, or one under the other with a vertical `orientation`, and under them Previous and Next, which move a page at a time and do nothing past either end unless it `loops`, and optional `dots`, one to each position it rests at, each a button that goes there. Previous and Next may stand over the slides at their edges instead, or be left out where the dots are drawn (`arrows`).
///
/// A finger, a mouse dragging the slides, a touchpad and the wheel slide them along, and letting go comes to rest at the nearest position, or the next one the way it was thrown; `free` lets a throw carry past several and come to rest near where it stops. A carousel that `loops` goes round from the last back to the first, by the buttons, the keys and a drag alike. The move takes the theme's `motion_long`, and is at once under reduced motion.
///
/// `per_view` items show at once, `narrow_per_view` of them on a surface narrower than the theme's `breakpoint_narrow`, each as long as its share of the view less the `gap` between them; each move steps a page of as many, or `step` of them. `align` says where an item it comes to rest at stands in the view, and the first and the last stay within it unless `contain` is off. `fade` stacks the slides in one place, each fading in as it comes into view, for one at a time; `auto_height` draws the carousel as tall as the slide in view rather than its tallest.
///
/// Given a delay to `autoplay`, it moves on by itself every that long, back to the first after the last; it holds while the pointer is over it, the keyboard is in it or a finger is on it, and a Pause button among the controls stops it until it is pressed again, named Play then. Under reduced motion it starts stopped.
///
/// A reader hears a region named by its `label` and called a carousel, each slide in view a group named "2 of 5" and called a slide; the slides out of view are out of Tab's reach and unheard. With the keyboard on one of its controls, the arrow keys along it move to the position before or after, mirrored in a right-to-left surface. Each move the person makes is announced, "Slide 2 of 5" or "Slides 4 to 6 of 9", and the ones it makes by itself are not, so it does not speak every few seconds.
pub struct Props {
    /// What the carousel is called: the region's name to assistive technology, never drawn.
    #[props(into)]
    pub label: Reactive<String>,
    /// The slides: [`carousel_item`](crate::carousel_item)s, in the order they come.
    #[props(default)]
    pub children: Children,
    /// The position it rests at, counted from 0, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)): written as the person or the carousel moves it, and moved to what is written there. A position is a page of slides, one each while a page holds one. What it holds as the carousel is built is where it opens. `None` (the default) holds its own, opening at the first.
    #[props(some, into, default)]
    pub value: Option<Binding<usize>>,
    /// Fires with the position the person or the carousel moved it to, not one written into `value`.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(usize)>>,
    /// A signal the carousel keeps at how many positions it rests at, one dot each. Whatever else is written into it is written over.
    #[props(some, default)]
    pub track_count: Option<RwSignal<usize>>,
    /// How many slides show at once, side by side along it. At least one.
    #[props(default = 1)]
    pub per_view: usize,
    /// How many show at once on a surface narrower than the theme's `breakpoint_narrow`. `None` (the default) is `per_view` there too.
    #[props(some, default)]
    pub narrow_per_view: Option<usize>,
    /// How many slides each move steps. `None` (the default) is a page, as many as show at once; never more than that.
    #[props(some, default)]
    pub step: Option<usize>,
    /// Space between the slides in px.
    #[props(default, control = range(0, 32).step(1))]
    pub gap: f32,
    /// The way the slides run: side by side from the inline start (`horizontal`, the default), or one under the other (`vertical`), which wants a height from what holds it or its own.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// Where a slide it comes to rest at stands in the view: at its start (the default), its center, or its end, read in the surface's direction.
    #[props(default = Align::Start)]
    pub align: Align,
    /// Lets a throw carry the slides past several positions, coming to rest near where it stops, and a slow drag leave them where it is let go of away from any.
    #[props(default)]
    pub free: bool,
    /// Keeps the first and the last slide within the view, so it never rests with empty room before the first or after the last. Off, each slide can come to rest where `align` puts it, the last one at the start of an empty view.
    #[props(default = true)]
    pub contain: bool,
    /// Goes round past either end: Next on the last moves to the first, Previous on the first to the last, and a drag carries on round as far as it goes.
    #[props(default)]
    pub loops: bool,
    /// Draws a dot for each position under the slides, the one it rests at drawn longer, each a button that moves there, heard as "Go to slide 3".
    #[props(default)]
    pub dots: bool,
    /// Where Previous and Next are drawn: beside the dots under the slides (the default), over the slides at their edges, or not at all, which needs the `dots`.
    #[props(default)]
    pub arrows: CarouselArrows,
    /// Moves on by itself every this long, back to the first after the last, with a button that stops and starts it. `None` (the default) stays where the person leaves it.
    #[props(some, default)]
    pub autoplay: Option<Duration>,
    /// Stacks the slides in one place and fades in the one that comes into view, in place of sliding them: one at a time, `per_view` and `step` left aside. A swipe across it moves on.
    #[props(default)]
    pub fade: bool,
    /// Draws the carousel as tall as the slide in view, following it over the theme's `motion_long` as it changes, rather than as tall as its tallest slide. A horizontal carousel's.
    #[props(default)]
    pub auto_height: bool,
    /// How large its controls are drawn, and the space between the slides and them.
    #[props(default)]
    pub size: ControlSize,
    /// What Previous is called. `None` (the default) uses the localized `telar_components.previous` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub previous_label: Option<Reactive<String>>,
    /// What Next is called. `None` (the default) uses the localized `telar_components.next` message.
    #[props(some, into, default)]
    pub next_label: Option<Reactive<String>>,
    /// What the button that starts it playing by itself is called. `None` (the default) uses the localized `telar_components.play` message.
    #[props(some, into, default)]
    pub play_label: Option<Reactive<String>>,
    /// What the button that stops it playing by itself is called. `None` (the default) uses the localized `telar_components.pause` message.
    #[props(some, into, default)]
    pub pause_label: Option<Reactive<String>>,
    /// What the dot of a position is called, given its number from 1. `None` (the default) is "Go to slide 3", the localized `telar_components.go_to_slide` message.
    #[props(some, default)]
    pub dot_label: Option<Handler<fn(usize) -> String>>,
}

/// The words of a control: the caller's, or the locale's under `key`.
fn words(own: &Option<Reactive<String>>, key: &'static str) -> Reactive<String> {
    match own {
        Some(own) => own.clone(),
        None => Reactive::of(move || strings::text(key)),
    }
}

/// How many positions `key` moves a carousel running along `axis`, read in `direction`: one toward its end or its start, and none for any other key.
fn walked_by(key: &Key, axis: Axis, direction: Direction) -> Option<isize> {
    let toward_end = match (key, axis) {
        (Key::Named(NamedKey::ArrowRight), Axis::Horizontal) => direction != Direction::Rtl,
        (Key::Named(NamedKey::ArrowLeft), Axis::Horizontal) => direction == Direction::Rtl,
        (Key::Named(NamedKey::ArrowDown), Axis::Vertical) => true,
        (Key::Named(NamedKey::ArrowUp), Axis::Vertical) => false,
        _ => return None,
    };
    Some(if toward_end { 1 } else { -1 })
}

/// The side of a dot at `size`, and its length while it stands for the position the carousel rests at.
fn dot(size: ControlSize, current: bool) -> (f32, f32) {
    let side = (DOT * size.scale()).round();
    (if current { side * 2.5 } else { side }, side)
}

/// A dot's side at the regular size.
const DOT: f32 = 8.0;

if props.arrows == CarouselArrows::Hidden && !props.dots {
    return Err(LayoutError::Engine(String::from(
        "carousel: its arrows are hidden and it draws no dots, so no control would be left to move it from the keyboard",
    )));
}
let size = props.size;
let orientation = props.orientation;
let value = props.value.clone().unwrap_or_else(|| signal(0).into());
let carousel = Carousel::new(
    Arrangement {
        per_view: props.per_view.max(1),
        narrow_per_view: props.narrow_per_view.map(|count| count.max(1)),
        step: props.step,
        gap: props.gap.max(0.0),
        axis: orientation,
        align: props.align,
        contain: props.contain,
        loops: props.loops,
        fade: props.fade,
        free: props.free,
        auto_height: props.auto_height,
    },
    value,
    Handlers {
        on_change: props.on_change.clone(),
        autoplay: props.autoplay,
    },
);
if let Some(out) = props.track_count {
    let carousel = Rc::clone(&carousel);
    effect(move || out.set(carousel.count()));
}
let engaged = carousel.engaged;
let playing = carousel.playing;
let plays = props.autoplay.is_some();
let controls: RwSignal<Option<NodeId>> = signal(None);
let edges: [RwSignal<Option<NodeId>>; 2] = [signal(None), signal(None)];
let walk_keys = {
    let carousel = Rc::clone(&carousel);
    move |key: &Key| {
        let Some(row) = std::iter::once(controls)
            .chain(edges)
            .filter_map(|held| held.peek())
            .find(|row| holds_focus_within(*row))
        else {
            return false;
        };
        match walked_by(key, orientation, use_direction_at(row)) {
            Some(by) => {
                carousel.walk(by);
                true
            }
            None => false,
        }
    }
};
let previous = words(&props.previous_label, strings::PREVIOUS);
let next = words(&props.next_label, strings::NEXT);
let play = words(&props.play_label, strings::PLAY);
let pause = words(&props.pause_label, strings::PAUSE);
let toggle_word = move || match playing.get() {
    true => pause.get(),
    false => play.get(),
};
let toggle_face = IconContent::drawn(Children::one(move || {
    shared::mark(
        shared::MarkProps::props()
            .name(Reactive::of(move || match playing.get() {
                true => Mark::Pause,
                false => Mark::Play,
            }))
            .size(size)
            .build(),
    )
}));
let toggle = move |_: Press| playing.update(|on| *on = !*on);
let dot_label = props.dot_label.clone();
let dot_name = move |position: usize| match &dot_label {
    Some(own) => own.run(position + 1),
    None => strings::text_with(
        strings::GO_TO_SLIDE,
        &[("position", &(position + 1).to_string())],
    ),
};
let (back, forward) = match orientation {
    Axis::Horizontal => (Mark::ChevronBack, Mark::ChevronForward),
    Axis::Vertical => (Mark::ChevronUp, Mark::ChevronDown),
};
let go_back = {
    let carousel = Rc::clone(&carousel);
    move |_: Press| carousel.walk(-1)
};
let go_on = {
    let carousel = Rc::clone(&carousel);
    move |_: Press| carousel.walk(1)
};
let go_to = {
    let carousel = Rc::clone(&carousel);
    move |position: usize| carousel.show(position)
};
let at_start = {
    let carousel = Rc::clone(&carousel);
    move || !carousel.has_previous()
};
let at_end = {
    let carousel = Rc::clone(&carousel);
    move || !carousel.has_next()
};
let resting = {
    let carousel = Rc::clone(&carousel);
    move || carousel.position()
};
let positions = {
    let carousel = Rc::clone(&carousel);
    move || carousel.count()
};
let said = {
    let carousel = Rc::clone(&carousel);
    move || carousel.said()
};
let dots: RwSignal<Option<NodeId>> = signal(None);
// An arrow that turns unavailable under the keyboard hands it to the dot of where the carousel rests, or to the other arrow with no dots, so the arrow keys go on walking it.
let hand_over = {
    let resting = resting.clone();
    move |from: RwSignal<Option<NodeId>>, to: RwSignal<Option<NodeId>>| {
        if !from.get().is_some_and(holds_focus_within) {
            return;
        }
        let dot = dots
            .peek()
            .and_then(|row| stops_in(row).get(resting()).copied());
        let other = || stops_in(to.peek()?).first().copied();
        if let Some(id) = dot.or_else(other) {
            pass_to(id);
        }
    }
};
for (is_gone, [from, to]) in [
    (Rc::new(at_start.clone()) as Rc<dyn Fn() -> bool>, edges),
    (Rc::new(at_end.clone()), [edges[1], edges[0]]),
] {
    let hand_over = hand_over.clone();
    effect(move || {
        if is_gone() {
            hand_over(from, to);
        }
    });
}
let vertical = orientation == Axis::Vertical;
let arrows = props.arrows;
let controls_row = plays || props.dots || arrows == CarouselArrows::Beside;
let [before, after] = edges;

[view]
col role:section a11y_label:$props.label role_description:(strings::text(strings::CAROUSEL)) track_engaged:engaged
        on_any_key:(move |key: &Key| walk_keys(key)) gap:(shared::gap_md(size)) width:100% min_width:0 grow:(if vertical { 1.0 } else { 0.0 })
    if arrows == CarouselArrows::Over
        col width:100% min_width:0 grow:(if vertical { 1.0 } else { 0.0 })
            carousel_track carousel:(Rc::clone(&carousel)) label:$props.label
                children props.children
            if vertical
                row track_node_id:before absolute inset_start:0 inset_end:0 inset_top:(shared::gap_sm(size)) justify:center
                    button icon:back label:(previous.clone()) variant:solid tone:Tone::Neutral size:size disabled:(at_start()) on_press:(go_back.clone())
                row track_node_id:after absolute inset_start:0 inset_end:0 inset_bottom:(shared::gap_sm(size)) justify:center
                    button icon:forward label:(next.clone()) variant:solid tone:Tone::Neutral size:size disabled:(at_end()) on_press:(go_on.clone())
            else
                row track_node_id:before absolute inset_top:0 inset_bottom:0 inset_start:(shared::gap_sm(size)) align:center
                    button icon:back label:(previous.clone()) variant:solid tone:Tone::Neutral size:size disabled:(at_start()) on_press:(go_back.clone())
                row track_node_id:after absolute inset_top:0 inset_bottom:0 inset_end:(shared::gap_sm(size)) align:center
                    button icon:forward label:(next.clone()) variant:solid tone:Tone::Neutral size:size disabled:(at_end()) on_press:(go_on.clone())
    else
        carousel_track carousel:(Rc::clone(&carousel)) label:$props.label
            children props.children
    if controls_row
        row track_node_id:controls align:center justify:between gap:(shared::gap_sm(size)) wrap
            row align:center gap:(shared::gap_sm(size))
                if plays
                    button icon:(toggle_face.clone()) label:(toggle_word()) variant:ghost tone:Tone::Ink size:size on_press:toggle
                if props.dots
                    row track_node_id:dots align:center
                        for position in 0..positions()
                            box role:button a11y_label:(dot_name(position)) current:(resting() == position)
                                    width:(shared::MIN_TARGET) height:(shared::MIN_TARGET) align:center justify:center
                                    radius:(BorderRadius::FULL) cursor:pointer on_press:(move |_| go_to(position))
                                box a11y:hidden radius:(BorderRadius::FULL) width:(dot(size, resting() == position).0) height:(dot(size, resting() == position).1)
                                        fill:(if resting() == position { shared::ink() } else { shared::ink().with_alpha(shared::ink().a * shared::QUIET_ALPHA) })
            if arrows == CarouselArrows::Beside
                row align:center gap:(shared::gap_xs(size))
                    row track_node_id:before
                        button icon:back label:(previous.clone()) variant:ghost tone:Tone::Ink size:size disabled:(at_start()) on_press:(go_back.clone())
                    row track_node_id:after
                        button icon:forward label:(next.clone()) variant:ghost tone:Tone::Ink size:size disabled:(at_end()) on_press:(go_on.clone())
    // Always present and never seen, so a reader already follows it when the first move is announced.
    box role:status absolute announces:(said())
