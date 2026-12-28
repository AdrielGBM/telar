use std::time::Duration;

use telar::focus::Role;
use telar::preview::{Play, PreviewContext, PreviewEntry, Query, by_role};
use telar::{
    Binding, Children, Direction, Key, LayoutError, LayoutItem, NamedKey, Reactive, RwSignal,
    place_item, signal,
};

use crate::test_support::fresh_layout_runtime;
use crate::{
    ButtonProps, CarouselArrows, CarouselItemProps, CarouselProps, button, carousel, carousel_item,
};

const PLACES: [&str; 5] = ["Harbor", "Orchard", "Quarry", "Meadow", "Lighthouse"];

type Build = fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>;

fn played(build: Build) -> Play {
    played_with(build, |entry| entry)
}

fn played_with(build: Build, set: fn(PreviewEntry) -> PreviewEntry) -> Play {
    fresh_layout_runtime();
    let entry = set(
        PreviewEntry::new("test--carousel--behavior", "carousel", "behavior", build)
            .locale(const { &telar::locale_tag!("en") })
            .viewport(800.0, 600.0),
    );
    Play::mount(&entry).unwrap_or_else(|error| panic!("the carousel mounts: {error}"))
}

fn slide(name: &str) -> Query {
    by_role(Role::NamedGroup).named(name)
}

fn action(label: &str) -> Query {
    by_role(Role::Button).named(label)
}

fn said(words: &str) -> Query {
    by_role(Role::Status).named(words)
}

/// The first `count` places, a slide each holding a button that opens it.
fn places(count: usize) -> Children {
    Children::new(move || {
        PLACES[..count]
            .iter()
            .map(|place| {
                let place = *place;
                carousel_item(
                    CarouselItemProps::props()
                        .children(Children::one(move || {
                            button(ButtonProps::props().label(format!("Open {place}")).build())
                        }))
                        .build(),
                )
            })
            .collect()
    })
}

/// The carousel `props` make, 360 wide.
fn shown(props: CarouselProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let item = carousel(props)?;
    place_item(item.layout_node(), |style| style.width(360.0))?;
    Ok(item)
}

#[test]
fn a_reader_hears_a_carousel_and_only_the_slides_in_view() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .build(),
        )
    });
    let region = play.find(&by_role(Role::Section).named("Places")).unwrap();
    assert_eq!(region.role_description.as_deref(), Some("carousel"));
    let first = play.find(&slide("1 of 3")).unwrap();
    assert_eq!(first.role_description.as_deref(), Some("slide"));
    play.expect_absent(slide("2 of 3")).unwrap();
    play.expect(action("Open Harbor")).unwrap();
    play.expect_absent(action("Open Orchard")).unwrap();

    play.tab().unwrap();
    play.expect_focused(action("Open Harbor")).unwrap();
    play.tab().unwrap();
    play.expect_focused(action("Next")).unwrap();
}

#[test]
fn next_and_previous_move_a_slide_and_stop_at_either_end() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .build(),
        )
    });
    play.expect_disabled(action("Previous"), true).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(slide("2 of 3")).unwrap();
    play.expect_absent(slide("1 of 3")).unwrap();
    play.expect(action("Open Orchard")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(slide("3 of 3")).unwrap();
    play.expect_disabled(action("Next"), true).unwrap();
    play.click(action("Previous")).unwrap();
    play.expect(slide("2 of 3")).unwrap();
}

#[test]
fn each_move_the_person_makes_is_announced() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .build(),
        )
    });
    play.expect_absent(said("Slide 1 of 3")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(said("Slide 2 of 3")).unwrap();
}

#[test]
fn several_in_view_are_announced_together_and_a_move_steps_a_page() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .per_view(2)
                .build(),
        )
    });
    play.expect(slide("1 of 5")).unwrap();
    play.expect(slide("2 of 5")).unwrap();
    play.expect_absent(slide("3 of 5")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(slide("3 of 5")).unwrap();
    play.expect(slide("4 of 5")).unwrap();
    play.expect(said("Slides 3 to 4 of 5")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(slide("4 of 5")).unwrap();
    play.expect(slide("5 of 5")).unwrap();
    play.expect_disabled(action("Next"), true).unwrap();
}

#[test]
fn a_step_of_one_moves_a_slide_at_a_time_with_several_in_view() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .per_view(3)
                .step(1)
                .build(),
        )
    });
    play.click(action("Next")).unwrap();
    play.expect(slide("2 of 5")).unwrap();
    play.expect(slide("4 of 5")).unwrap();
    play.expect_absent(slide("1 of 5")).unwrap();
}

#[test]
fn the_arrow_keys_walk_it_from_its_controls_mirrored_right_to_left() {
    fn build(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .build(),
        )
    }
    let mut play = played(build);
    play.click(action("Next")).unwrap();
    play.press(Key::Named(NamedKey::ArrowRight)).unwrap();
    play.expect(slide("3 of 3")).unwrap();
    play.press(Key::Named(NamedKey::ArrowLeft)).unwrap();
    play.expect(slide("2 of 3")).unwrap();

    let mut play = played_with(build, |entry| {
        let env = entry.env.direction(Direction::Rtl);
        entry.env(env)
    });
    play.click(action("Next")).unwrap();
    play.press(Key::Named(NamedKey::ArrowLeft)).unwrap();
    play.expect(slide("3 of 3")).unwrap();
    play.press(Key::Named(NamedKey::ArrowRight)).unwrap();
    play.expect(slide("2 of 3")).unwrap();
}

#[test]
fn an_arrow_with_nowhere_left_to_go_hands_the_keyboard_to_the_other() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(2))
                .build(),
        )
    });
    play.click(action("Next")).unwrap();
    play.expect_disabled(action("Next"), true).unwrap();
    play.expect_focused(action("Previous")).unwrap();
}

#[test]
fn an_arrow_with_nowhere_left_to_go_hands_the_keyboard_to_the_dot_in_view() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .dots(true)
                .children(places(2))
                .build(),
        )
    });
    play.click(action("Next")).unwrap();
    play.expect_focused(action("Go to slide 2")).unwrap();
}

#[test]
fn the_arrow_keys_inside_a_slide_are_the_slide_s_own() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .build(),
        )
    });
    play.tab().unwrap();
    play.expect_focused(action("Open Harbor")).unwrap();
    play.press(Key::Named(NamedKey::ArrowRight)).unwrap();
    play.expect(slide("1 of 3")).unwrap();
    play.expect_absent(slide("2 of 3")).unwrap();
}

#[test]
fn a_carousel_that_wraps_goes_round_past_either_end() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .loops(true)
                .build(),
        )
    });
    play.expect_disabled(action("Previous"), false).unwrap();
    play.click(action("Previous")).unwrap();
    play.expect(slide("5 of 5")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(slide("1 of 5")).unwrap();
    for _ in 0..4 {
        play.click(action("Next")).unwrap();
    }
    play.expect(slide("5 of 5")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(slide("1 of 5")).unwrap();
}

#[test]
fn a_carousel_that_wraps_is_dragged_round_past_its_first_slide() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .loops(true)
                .build(),
        )
    });
    play.fling(slide("1 of 5"), 120.0, 0.0).unwrap();
    play.expect(slide("5 of 5")).unwrap();
    play.fling(slide("5 of 5"), -120.0, 0.0).unwrap();
    play.expect(slide("1 of 5")).unwrap();
    play.fling(slide("1 of 5"), -120.0, 0.0).unwrap();
    play.expect(slide("2 of 5")).unwrap();
}

#[test]
fn a_mouse_drags_the_slides_along() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .build(),
        )
    });
    play.drag(slide("1 of 3"), -240.0, 0.0).unwrap();
    play.expect(slide("2 of 3")).unwrap();
    play.expect_absent(slide("1 of 3")).unwrap();
    play.fling(slide("2 of 3"), 60.0, 0.0).unwrap();
    play.expect(slide("1 of 3")).unwrap();
}

#[test]
fn the_indicator_has_a_dot_for_each_position_that_goes_there() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .dots(true)
                .build(),
        )
    });
    play.expect_current(action("Go to slide 1"), true).unwrap();
    play.click(action("Go to slide 4")).unwrap();
    play.expect(slide("4 of 5")).unwrap();
    play.expect_current(action("Go to slide 4"), true).unwrap();
    play.expect_current(action("Go to slide 1"), false).unwrap();
    play.expect_absent(action("Go to slide 6")).unwrap();
}

/// Previous and Next over the slides stand inside the slide in view, Previous at its start and Next at its end, mirrored right to left, and move it, the arrow keys walking it from them.
#[test]
fn arrows_over_the_slides_stand_at_their_edges_and_move_them() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut play = played_with(
            |_| {
                shown(
                    CarouselProps::props()
                        .label("Places")
                        .children(places(3))
                        .arrows(CarouselArrows::Over)
                        .build(),
                )
            },
            match direction {
                Direction::Ltr => |entry| entry,
                Direction::Rtl => |entry| {
                    let env = entry.env.direction(Direction::Rtl);
                    entry.env(env)
                },
            },
        );
        let shown = play.find(&slide("1 of 3")).unwrap().rect;
        let previous = play.find(&action("Previous")).unwrap().rect;
        let next = play.find(&action("Next")).unwrap().rect;
        for (name, rect) in [("Previous", previous), ("Next", next)] {
            assert!(
                rect.x >= shown.x
                    && rect.x + rect.width <= shown.x + shown.width
                    && rect.y >= shown.y
                    && rect.y + rect.height <= shown.y + shown.height,
                "{name} stands over the slide in view, {direction:?}: {rect:?} in {shown:?}"
            );
        }
        assert_eq!(
            previous.x < next.x,
            direction == Direction::Ltr,
            "{direction:?}"
        );
        play.click(action("Next")).unwrap();
        play.expect(slide("2 of 3")).unwrap();
        let forward = match direction {
            Direction::Ltr => NamedKey::ArrowRight,
            Direction::Rtl => NamedKey::ArrowLeft,
        };
        play.press(Key::Named(forward)).unwrap();
        play.expect(slide("3 of 3")).unwrap();
    }
}

/// A carousel moved by its dots draws no Previous or Next, and the arrow keys walk it from the dots; with neither, no control would be left to move it from the keyboard, so it is refused when it is built.
#[test]
fn arrows_are_hidden_only_where_the_dots_are_drawn() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .arrows(CarouselArrows::Hidden)
                .dots(true)
                .build(),
        )
    });
    play.expect_absent(action("Previous")).unwrap();
    play.expect_absent(action("Next")).unwrap();
    play.tab().unwrap();
    play.tab().unwrap();
    play.expect_focused(action("Go to slide 1")).unwrap();
    play.press(Key::Named(NamedKey::ArrowRight)).unwrap();
    play.expect(slide("2 of 5")).unwrap();
    play.click(action("Go to slide 4")).unwrap();
    play.expect(slide("4 of 5")).unwrap();

    fresh_layout_runtime();
    let refused = telar::testing::scoped(|| {
        carousel(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .arrows(CarouselArrows::Hidden)
                .build(),
        )
        .map(|_| ())
    });
    assert!(refused.is_err());
}

thread_local! {
    static AT: RwSignal<usize> = signal(2);
    static COUNT: RwSignal<usize> = signal(0);
    static CHANGES: RwSignal<Vec<usize>> = signal(Vec::new());
}

#[test]
fn the_position_is_held_from_outside_and_the_count_read() {
    let mut play = played(|_| {
        let (at, count, changes) = (
            AT.with(|at| *at),
            COUNT.with(|count| *count),
            CHANGES.with(|changes| *changes),
        );
        at.set(2);
        changes.set(Vec::new());
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .value(Binding::from(at))
                .track_count(count)
                .on_change(move |position: usize| changes.update(|seen| seen.push(position)))
                .build(),
        )
    });
    let (at, count, changes) = (
        AT.with(|at| *at),
        COUNT.with(|count| *count),
        CHANGES.with(|changes| *changes),
    );
    play.expect(slide("3 of 5")).unwrap();
    assert_eq!(count.get(), 5);

    at.set(0);
    play.settle().unwrap();
    play.expect(slide("1 of 5")).unwrap();
    assert!(
        changes.get().is_empty(),
        "a move written from outside is not reported back"
    );

    play.click(action("Next")).unwrap();
    assert_eq!(at.get(), 1);
    assert_eq!(changes.get(), vec![1]);
}

#[test]
fn autoplay_moves_on_by_itself_without_announcing_and_holds_while_someone_is_at_it() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .autoplay(Duration::from_secs(4))
                .build(),
        )
    });
    play.expect(action("Pause")).unwrap();
    play.advance(Duration::from_secs(4)).unwrap();
    play.expect(slide("2 of 3")).unwrap();
    play.expect_absent(said("Slide 2 of 3")).unwrap();
    play.advance(Duration::from_secs(4)).unwrap();
    play.expect(slide("3 of 3")).unwrap();
    play.advance(Duration::from_secs(4)).unwrap();
    play.expect(slide("1 of 3")).unwrap();

    play.hover(slide("1 of 3")).unwrap();
    play.advance(Duration::from_secs(8)).unwrap();
    play.expect(slide("1 of 3")).unwrap();
    play.let_go();
    play.advance(Duration::from_secs(4)).unwrap();
    play.expect(slide("2 of 3")).unwrap();
}

#[test]
fn pause_stops_it_until_play_is_pressed() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .autoplay(Duration::from_secs(4))
                .build(),
        )
    });
    play.click(action("Pause")).unwrap();
    play.expect(action("Play")).unwrap();
    play.let_go();
    play.tab_back().unwrap();
    play.advance(Duration::from_secs(12)).unwrap();
    play.expect(slide("1 of 3")).unwrap();
    play.click(action("Play")).unwrap();
    play.expect(action("Pause")).unwrap();
}

#[test]
fn under_reduced_motion_autoplay_starts_stopped() {
    telar::set_reduced_motion_override(Some(true));
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .autoplay(Duration::from_secs(4))
                .build(),
        )
    });
    play.expect(action("Play")).unwrap();
    play.advance(Duration::from_secs(8)).unwrap();
    play.expect(slide("1 of 3")).unwrap();
    telar::set_reduced_motion_override(None);
}

#[test]
fn a_fading_carousel_shows_one_slide_and_a_swipe_moves_on() {
    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .fade(true)
                .build(),
        )
    });
    play.expect(slide("1 of 3")).unwrap();
    play.expect_absent(slide("2 of 3")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect(slide("2 of 3")).unwrap();
    play.expect_absent(slide("1 of 3")).unwrap();
    play.drag(slide("2 of 3"), -200.0, 0.0).unwrap();
    play.expect(slide("3 of 3")).unwrap();
    play.drag(slide("3 of 3"), 200.0, 0.0).unwrap();
    play.expect(slide("2 of 3")).unwrap();
}

#[test]
fn a_narrow_surface_shows_as_many_as_it_says() {
    fn build(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(5))
                .per_view(3)
                .narrow_per_view(1)
                .build(),
        )
    }
    let mut play = played(build);
    play.expect(slide("3 of 5")).unwrap();

    let mut play = played_with(build, |entry| entry.viewport(320.0, 480.0));
    play.expect(slide("1 of 5")).unwrap();
    play.expect_absent(slide("2 of 5")).unwrap();
}

#[test]
fn its_words_follow_the_locale_and_the_caller() {
    let mut play = played_with(
        |_| {
            shown(
                CarouselProps::props()
                    .label("Places")
                    .children(places(3))
                    .dots(true)
                    .build(),
            )
        },
        |entry| entry.locale(const { &telar::locale_tag!("es") }),
    );
    let region = play.find(&by_role(Role::Section).named("Places")).unwrap();
    assert_eq!(region.role_description.as_deref(), Some("carrusel"));
    play.expect(slide("1 de 3")).unwrap();
    play.click(action("Siguiente")).unwrap();
    play.expect(said("Diapositiva 2 de 3")).unwrap();
    play.expect(action("Ir a la diapositiva 3")).unwrap();

    let mut play = played_with(
        |_| {
            shown(
                CarouselProps::props()
                    .label("أماكن")
                    .children(places(3))
                    .build(),
            )
        },
        |entry| entry.locale(const { &telar::locale_tag!("ar") }),
    );
    let region = play.find(&by_role(Role::Section).named("أماكن")).unwrap();
    assert_eq!(region.role_description.as_deref(), Some("عرض شرائح"));
    play.expect(slide("1 من 3")).unwrap();
    play.click(action("التالي")).unwrap();
    play.expect(said("الشريحة 2 من 3")).unwrap();

    let mut play = played(|_| {
        shown(
            CarouselProps::props()
                .label("Places")
                .children(places(3))
                .dots(true)
                .previous_label("Back")
                .next_label(Reactive::constant(String::from("On")))
                .dot_label(|number| format!("Place {number}"))
                .build(),
        )
    });
    play.expect(action("Back")).unwrap();
    play.expect(action("On")).unwrap();
    play.expect(action("Place 2")).unwrap();
}

#[test]
fn a_swipe_of_a_fading_carousel_given_up_stays_on_its_slide() {
    fresh_layout_runtime();
    let mut tree = telar::testing::mount(
        || {
            shown(
                CarouselProps::props()
                    .label("Places")
                    .children(places(3))
                    .fade(true)
                    .build(),
            )
            .unwrap()
        },
        800,
        600,
    );
    let in_view = |tree: &telar::ComponentList| {
        telar::relayout_if_dirty();
        telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.role == Role::NamedGroup && node.name.ends_with(" of 3"))
            .expect("a slide in view")
    };
    let first = in_view(&tree);
    let (x, y) = telar::testing::center(first.rect);
    for event in [
        telar::testing::press(x, y),
        telar::testing::moved(x - 200.0, y),
        telar::testing::named(NamedKey::Escape),
        telar::testing::release(x - 200.0, y),
    ] {
        telar::testing::route(&mut tree, &event);
    }
    assert_eq!(in_view(&tree).name, first.name);
}
