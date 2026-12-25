use std::time::Duration;

use motion_core::Easing;
use reactive_core::{RwSignal, live_signal_count, signal, thread_clock_now};
use renderer_core::{Color, DrawCommand, RectStyle, TextStyle};
use ui_tree::ComponentList;

use super::*;
use crate::context::reset_layout_runtime;
use crate::layout_item::box_item;
use crate::presence::Transition;
use crate::styled_container::StyledContainer;
use crate::test_support::{idle, tick_at};
use crate::text::Text;

const EXIT_MS: u64 = 200;

fn fresh() {
    reset_layout_runtime();
    motion_core::reset();
}

fn saying(text: String) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Text::new(
        move || text.clone(),
        LayoutStyle::new(),
        || TextStyle::new(12.0, Color::BLACK),
    )?))
}

/// A line whose box fades as it comes and goes.
fn fading(text: String) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let fade = Transition::fade(motion_core::tween(
        Duration::from_millis(EXIT_MS),
        Easing::Linear,
    ));
    Ok(box_item(
        StyledContainer::new(
            LayoutStyle::new(),
            |_| RectStyle::default(),
            vec![saying(text)?],
        )?
        .presence(fade),
    ))
}

fn shown(tree: &ComponentList) -> Vec<String> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

fn let_exits_end() {
    let start = thread_clock_now();
    tick_at(start);
    tick_at(start + Duration::from_millis(EXIT_MS * 2));
}

/// A region whose form says its shape and which build of it this is.
fn counting(shape: RwSignal<(u32, &'static str)>) -> ComponentList {
    let builds = Cell::new(0);
    ComponentList::new(
        Region::new(
            LayoutStyle::new(),
            move || shape.get(),
            move |(id, name)| {
                builds.set(builds.get() + 1);
                saying(format!("{id} {name}, build {}", builds.get()))
            },
        )
        .unwrap(),
    )
}

#[test]
fn a_shape_set_to_an_equal_value_builds_nothing() {
    fresh();
    let shape = signal((1, "canvas"));
    let tree = counting(shape);
    shape.set((1, "canvas"));
    assert_eq!(shown(&tree), ["1 canvas, build 1"]);
}

#[test]
fn a_shape_that_changes_in_any_part_builds_the_region_again() {
    fresh();
    let shape = signal((1, "canvas"));
    let tree = counting(shape);
    shape.set((1, "matrix"));
    assert_eq!(shown(&tree), ["1 matrix, build 2"]);
    shape.set((1, "canvas"));
    assert_eq!(shown(&tree), ["1 canvas, build 3"]);
}

#[test]
fn a_form_whose_shape_returns_while_it_leaves_is_the_one_that_stands() {
    fresh();
    let shape = signal("one");
    let builds = Rc::new(Cell::new(0));
    let counted = Rc::clone(&builds);
    let tree = ComponentList::new(
        Region::new(
            LayoutStyle::new(),
            move || shape.get(),
            move |name| {
                counted.set(counted.get() + 1);
                fading(name.to_string())
            },
        )
        .unwrap(),
    );
    shape.set("two");
    assert_eq!(shown(&tree), ["one", "two"]);
    shape.set("one");
    let_exits_end();
    assert_eq!(shown(&tree), ["one"]);
    assert_eq!(builds.get(), 2);
}

#[test]
fn a_region_with_no_shape_shows_nothing_and_leaves_nothing_behind() {
    fresh();
    let picked = signal(None::<&'static str>);
    let tree = ComponentList::new(
        Region::when(
            LayoutStyle::new(),
            move || picked.get(),
            |name| fading(name.to_string()),
        )
        .unwrap(),
    );
    assert!(shown(&tree).is_empty());
    let mut left = Vec::new();
    for _ in 0..3 {
        picked.set(Some("cell"));
        let_exits_end();
        assert_eq!(shown(&tree), ["cell"]);
        picked.set(None);
        assert_eq!(shown(&tree), ["cell"], "drawn until its exit ends");
        let_exits_end();
        assert!(shown(&tree).is_empty());
        left.push(live_signal_count());
    }
    assert_eq!(left, [left[0]; 3]);
}

#[test]
fn a_swapped_form_is_replaced_at_once_and_the_one_replacing_it_plays_its_entrance() {
    fresh();
    let form = signal("one");
    let tree = ComponentList::new(
        Region::swapping(
            LayoutStyle::new(),
            move || form.get(),
            |name| fading(name.to_string()),
        )
        .unwrap(),
    );
    form.set("two");
    assert_eq!(shown(&tree), ["two"]);
    assert_eq!(drawn_opacities(&tree), [0.0]);
    assert_eq!(crate::presence::exits_in_flight_signal().get(), 0);
    let_exits_end();
    assert!(drawn_opacities(&tree).is_empty(), "and it arrives");
}

#[test]
fn a_swapping_region_plays_the_exit_of_the_form_it_shows_as_what_holds_it_leaves() {
    fresh();
    let held = signal(Some(()));
    let form = signal("one");
    let tree = ComponentList::new(
        Region::when(
            LayoutStyle::new(),
            move || held.get(),
            move |()| {
                Ok(box_item(Region::swapping(
                    LayoutStyle::new(),
                    move || form.get(),
                    |name| fading(name.to_string()),
                )?))
            },
        )
        .unwrap(),
    );
    form.set("two");
    let_exits_end();

    held.set(None);
    assert_eq!(crate::presence::exits_in_flight_signal().get(), 1);
    let start = thread_clock_now();
    tick_at(start);
    tick_at(start + Duration::from_millis(EXIT_MS / 2));
    assert_eq!(shown(&tree), ["two"]);
    assert!(
        matches!(drawn_opacities(&tree).as_slice(), [faded] if *faded > 0.0 && *faded < 1.0),
        "fading out where it stands"
    );
    let_exits_end();
    assert!(shown(&tree).is_empty());
}

/// The opacities of the layers the tree draws, one per box drawn faded.
fn drawn_opacities(tree: &ComponentList) -> Vec<f32> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::PushLayer { opacity, .. } => Some(*opacity),
            _ => None,
        })
        .collect()
}

#[test]
fn a_region_takes_a_gap_only_where_two_forms_can_stand_beside_each_other() {
    fresh();
    let gapped = || LayoutStyle::row().gap(4.0);
    let form = |_: u8| saying("form".into());
    assert_eq!(idle(Region::new(gapped(), || 1u8, form)), None);
    assert_eq!(idle(Region::when(gapped(), || Some(1u8), form)), None);
    assert_eq!(idle(Region::swapping(gapped(), || 1u8, form)), Some("gap"));
}
