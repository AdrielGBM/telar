use std::cell::Cell;
use std::time::Duration;

use crate::test_support::tick_at;
use layout_core::{AvailableSpace, LayoutError, LayoutStyle};
use motion_core::{Easing, set_scale, tween};
use platform_core::{Delivery, PointerButton, PointerSource};
use renderer_core::RectStyle;

use super::*;
use crate::container::Container;
use crate::context::{
    compute_layout, new_container, relayout_if_dirty, reset_layout_runtime, set_layout_style,
};
use crate::layout_item::box_item;
use crate::styled_container::StyledContainer;
use geometry_core::Transform;

const SLIDE_MS: u64 = 200;

fn fresh() {
    reset_layout_runtime();
    motion_core::reset();
    set_scale(1.0);
}

fn button(presses: Rc<Cell<u32>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(
        StyledContainer::new(
            LayoutStyle::new().width(10.0).height(10.0),
            |_| RectStyle::default(),
            vec![],
        )?
        .on_press(move |_| presses.set(presses.get() + 1)),
    ))
}

fn press(target: &mut dyn LayoutItem, x: f64, y: f64) -> EventResult {
    let (button, source) = (PointerButton::Primary, PointerSource::Mouse);
    let result = target.on_event(&Event::PointerPressed {
        x,
        y,
        button,
        source: source.clone(),
        count: None,
    });
    target.on_event(&Event::PointerReleased {
        x,
        y,
        button,
        source,
        delivery: Delivery::Direct,
    });
    result
}

fn drawn_y(transition: &LayoutTransition) -> f32 {
    layout_signal(transition.layout_node()).unwrap().peek().y + transition.child.matrix_now().f
}

#[test]
fn a_node_pushed_down_by_a_growing_sibling_slides_there_and_takes_the_pointer_on_the_way() {
    fresh();
    let presses = Rc::new(Cell::new(0));
    let spacer = Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap();
    let mut moving = animate_layout(
        button(Rc::clone(&presses)).unwrap(),
        tween(Duration::from_millis(SLIDE_MS), Easing::Linear),
    );
    let column = new_container(
        LayoutStyle::new().flex_column(),
        &[spacer.layout_node(), moving.layout_node()],
    )
    .unwrap();
    compute_layout(
        column,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    assert_eq!(moving.child.matrix_now(), Transform::IDENTITY);
    assert_eq!(drawn_y(&moving), 10.0);

    set_layout_style(
        spacer.layout_node(),
        LayoutStyle::new().width(10.0).height(30.0),
    )
    .unwrap();
    relayout_if_dirty();
    assert_eq!(
        layout_signal(moving.layout_node()).unwrap().peek().y,
        30.0,
        "laid out below the grown sibling"
    );
    assert_eq!(drawn_y(&moving), 10.0, "still drawn where it was");
    assert_eq!(press(&mut moving, 5.0, 15.0), EventResult::Handled);
    assert_eq!(presses.get(), 1, "pressed where it is drawn");

    let start = reactive_core::thread_clock_now();
    tick_at(start);
    tick_at(start + Duration::from_millis(SLIDE_MS / 2));
    assert!(
        (drawn_y(&moving) - 20.0).abs() < 1e-3,
        "{}",
        drawn_y(&moving)
    );
    assert_eq!(press(&mut moving, 5.0, 25.0), EventResult::Handled);
    assert_eq!(presses.get(), 2);

    tick_at(start + Duration::from_millis(SLIDE_MS));
    assert_eq!(drawn_y(&moving), 30.0);
    assert_eq!(press(&mut moving, 5.0, 15.0), EventResult::Ignored);
    assert_eq!(press(&mut moving, 5.0, 35.0), EventResult::Handled);
    assert_eq!(presses.get(), 3);
}

#[test]
fn a_node_moved_only_by_its_parent_is_left_to_the_parent() {
    fresh();
    let spacer = Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap();
    let inner = animate_layout(
        Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap(),
        tween(Duration::from_millis(SLIDE_MS), Easing::Linear),
    );
    let holder = new_container(LayoutStyle::new().flex_column(), &[inner.layout_node()]).unwrap();
    let column = new_container(
        LayoutStyle::new().flex_column(),
        &[spacer.layout_node(), holder],
    )
    .unwrap();
    compute_layout(
        column,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    set_layout_style(
        spacer.layout_node(),
        LayoutStyle::new().width(10.0).height(30.0),
    )
    .unwrap();
    relayout_if_dirty();
    assert_eq!(layout_signal(inner.layout_node()).unwrap().peek().y, 30.0);
    assert_eq!(
        inner.child.matrix_now(),
        Transform::IDENTITY,
        "its place inside its parent did not change"
    );
}

#[test]
fn a_node_rejoining_a_parent_that_moved_while_it_was_out_slides_from_where_it_was_drawn() {
    fresh();
    let spacer = Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap();
    let moving = animate_layout(
        Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap(),
        tween(Duration::from_millis(SLIDE_MS), Easing::Linear),
    );
    let node = moving.layout_node();
    let holder = new_container(LayoutStyle::new().flex_column(), &[node]).unwrap();
    let column = new_container(
        LayoutStyle::new().flex_column(),
        &[spacer.layout_node(), holder],
    )
    .unwrap();
    compute_layout(
        column,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    assert_eq!(drawn_y(&moving), 10.0);

    moving.child.set_out_of_flow(true);
    crate::context::set_children(holder, &[]).unwrap();
    set_layout_style(
        spacer.layout_node(),
        LayoutStyle::new().width(10.0).height(30.0),
    )
    .unwrap();
    relayout_if_dirty();
    assert_eq!(drawn_y(&moving), 10.0, "frozen where it was while out");

    moving.child.set_out_of_flow(false);
    crate::context::set_children(holder, &[node]).unwrap();
    relayout_if_dirty();
    assert_eq!(layout_signal(node).unwrap().peek().y, 30.0);
    assert_eq!(drawn_y(&moving), 10.0, "rejoined, still drawn where it was");

    let start = reactive_core::thread_clock_now();
    tick_at(start);
    tick_at(start + Duration::from_millis(SLIDE_MS));
    assert_eq!(drawn_y(&moving), 30.0, "and slid to its place");
}

#[test]
fn a_clip_around_a_sliding_item_cuts_along_the_corner_it_paints() {
    fresh();
    let item = StyledContainer::new(
        LayoutStyle::new().width(40.0).height(20.0),
        |_| RectStyle::default().with_radius(geometry_core::BorderRadius::all(7.0)),
        vec![],
    )
    .unwrap();
    let clipped = crate::layout_item::ClippedItem::new(
        box_item(animate_layout(
            item,
            tween(Duration::from_millis(SLIDE_MS), Easing::Linear),
        )),
        crate::layout_item::Clip::both(),
    );
    compute_layout(
        clipped.layout_node(),
        AvailableSpace::Definite(40.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();

    let tree = ui_tree::ComponentList::new(clipped);
    let cut = tree.commands().iter().find_map(|command| match command {
        renderer_core::DrawCommand::PushClip { radius, .. } => Some(*radius),
        _ => None,
    });
    assert_eq!(cut, Some(geometry_core::BorderRadius::all(7.0)));
}
