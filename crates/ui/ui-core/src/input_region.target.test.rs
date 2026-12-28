use std::cell::Cell;
use std::rc::Rc;

use layout_core::{AlignItems, AvailableSpace, LayoutStyle};
use platform_core::{Delivery, PointerButton, PointerSource};
use renderer_core::RectStyle;
use ui_tree::Component;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::focus;
use crate::layout_item::{Clip, ClippedItem, LayoutItem, box_item};
use crate::styled_container::StyledContainer;

const SMALL: f32 = 10.0;
const ROW: f32 = 100.0;
/// How far below the surface's top edge, which no pointer reaches past, the controls stand: far enough that the edge cuts none of what the pointer finds them across.
const TOP: f32 = 20.0;

fn press_at(x: f32, y: f32) -> Event {
    Event::PointerPressed {
        x: f64::from(x),
        y: f64::from(y),
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn release_at(x: f32, y: f32) -> Event {
    Event::PointerReleased {
        x: f64::from(x),
        y: f64::from(y),
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

fn counter() -> Rc<Cell<u32>> {
    Rc::new(Cell::new(0))
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle::new().width(width).height(height).shrink(0.0)
}

fn button(width: f32, height: f32, presses: &Rc<Cell<u32>>) -> StyledContainer {
    let presses = presses.clone();
    StyledContainer::new(sized(width, height), |_| RectStyle::default(), vec![])
        .unwrap()
        .stop(focus::Role::Button)
        .on_press(move |_| presses.set(presses.get() + 1))
}

fn space(width: f32) -> Box<dyn LayoutItem> {
    box_item(Container::new(sized(width, SMALL), vec![]).unwrap())
}

/// A 300 px row filling a surface that size, whose children, built by `children` in a fresh layout, stand [`TOP`] below its top one after another.
fn row(children: impl FnOnce() -> Vec<Box<dyn LayoutItem>>) -> Container {
    reset_layout_runtime();
    focus::clear();
    crate::context::set_surface_size(geometry_core::Size::new(300.0, ROW));
    let root = Container::new(
        LayoutStyle::new()
            .flex_row()
            .align(AlignItems::FLEX_START)
            .pad_top(TOP)
            .width(300.0)
            .height(ROW),
        children(),
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(ROW),
    )
    .unwrap();
    root
}

fn click(root: &mut Container, x: f32, y: f32) {
    root.on_event(&press_at(x, y));
    root.on_event(&release_at(x, y));
}

/// How far past each edge of a [`SMALL`] box the pointer still finds it.
const REACH: f32 = (MIN_TARGET - SMALL) / 2.0;

#[test]
fn a_small_control_is_pressed_anywhere_in_the_minimum_target_centered_on_it() {
    let presses = counter();
    let mut root = row(|| vec![space(50.0), box_item(button(SMALL, SMALL, &presses))]);
    click(&mut root, 50.0 - REACH + 0.5, TOP + SMALL / 2.0);
    click(
        &mut root,
        50.0 + SMALL + REACH - 0.5,
        TOP + SMALL + REACH - 0.5,
    );
    assert_eq!(presses.get(), 2);
    click(&mut root, 50.0 - REACH - 0.5, TOP + SMALL / 2.0);
    click(&mut root, 55.0, TOP + SMALL + REACH + 0.5);
    assert_eq!(presses.get(), 2, "past the minimum target");
}

#[test]
fn a_reader_is_told_the_minimum_target_and_what_is_beneath_the_surface_keeps_what_it_adds() {
    let presses = counter();
    let root = row(|| vec![space(50.0), box_item(button(SMALL, SMALL, &presses))]);
    let target = Rect::new(50.0 - REACH, TOP - REACH, MIN_TARGET, MIN_TARGET);
    let nodes = crate::accessibility::snapshot(&[]);
    let control = nodes
        .iter()
        .find(|node| node.role == focus::Role::Button)
        .expect("the button is exposed");
    assert_eq!(control.rect, target);
    assert_eq!(
        interactive_rects(),
        vec![Rect::new(50.0, TOP, SMALL, SMALL)]
    );
    drop(root);
}

#[test]
fn a_control_laid_out_at_least_the_minimum_keeps_its_own_rect() {
    let presses = counter();
    let _root = row(|| vec![space(50.0), box_item(button(40.0, 30.0, &presses))]);
    assert_eq!(interactive_rects(), vec![Rect::new(50.0, TOP, 40.0, 30.0)]);
}

#[test]
fn a_box_that_only_watches_the_pointer_grows_nothing() {
    let _root = row(|| {
        let watcher = StyledContainer::new(sized(SMALL, SMALL), |_| RectStyle::default(), vec![])
            .unwrap()
            .on_hover(|_| {});
        vec![space(50.0), box_item(watcher)]
    });
    assert_eq!(
        interactive_rects(),
        vec![Rect::new(50.0, TOP, SMALL, SMALL)]
    );
}

#[test]
fn a_neighbor_s_own_rect_wins_over_the_grown_area_lying_on_it() {
    let (small, large) = (counter(), counter());
    let mut root = row(|| {
        vec![
            space(50.0),
            box_item(button(SMALL, SMALL, &small)),
            box_item(button(40.0, 40.0, &large)),
        ]
    });
    click(&mut root, 50.0 + SMALL + 2.0, TOP + SMALL / 2.0);
    assert_eq!(large.get(), 1);
    assert_eq!(small.get(), 0);
}

/// Two small controls 4 px apart, each one's grown area reaching over the other's.
fn neighbors(first: &Rc<Cell<u32>>, second: &Rc<Cell<u32>>) -> Container {
    row(|| {
        vec![
            space(50.0),
            box_item(button(SMALL, SMALL, first)),
            space(4.0),
            box_item(button(SMALL, SMALL, second)),
        ]
    })
}

#[test]
fn where_two_grown_areas_meet_the_control_drawn_nearest_wins() {
    let (first, second) = (counter(), counter());
    let mut root = neighbors(&first, &second);
    click(&mut root, 50.0 + SMALL + 1.0, TOP + SMALL / 2.0);
    assert_eq!((first.get(), second.get()), (1, 0));
    click(&mut root, 50.0 + SMALL + 3.0, TOP + SMALL / 2.0);
    assert_eq!((first.get(), second.get()), (1, 1));
}

#[test]
fn two_controls_drawn_as_near_go_to_the_one_stacked_on_top() {
    let (first, second) = (counter(), counter());
    let mut root = neighbors(&first, &second);
    click(&mut root, 50.0 + SMALL + 2.0, TOP + SMALL / 2.0);
    assert_eq!((first.get(), second.get()), (0, 1));
}

#[test]
fn a_mark_is_pressed_around_itself_inside_the_row_it_is_drawn_in() {
    let (row_presses, mark_presses) = (counter(), counter());
    let mut root = row(|| {
        let row_presses = row_presses.clone();
        let pressed_row = StyledContainer::new(
            sized(200.0, 40.0)
                .flex_row()
                .align(AlignItems::CENTER)
                .pad_start(20.0),
            |_| RectStyle::default(),
            vec![box_item(button(SMALL, SMALL, &mark_presses))],
        )
        .unwrap()
        .stop(focus::Role::Button)
        .on_press(move |_| row_presses.set(row_presses.get() + 1));
        vec![box_item(pressed_row)]
    });
    click(&mut root, 20.0 - REACH + 1.0, TOP + 20.0);
    assert_eq!((row_presses.get(), mark_presses.get()), (0, 1));
    click(&mut root, 100.0, TOP + 20.0);
    assert_eq!((row_presses.get(), mark_presses.get()), (1, 1));
}

#[test]
fn an_opaque_box_keeps_its_own_rect_from_a_grown_area() {
    let presses = counter();
    let mut root = row(|| {
        let panel = StyledContainer::new(sized(40.0, 40.0), |_| RectStyle::default(), vec![])
            .unwrap()
            .input_opaque();
        vec![
            space(50.0),
            box_item(button(SMALL, SMALL, &presses)),
            box_item(panel),
        ]
    });
    click(&mut root, 50.0 + SMALL + 2.0, TOP + SMALL / 2.0);
    assert_eq!(presses.get(), 0);
}

#[test]
fn a_clip_around_the_control_cuts_its_grown_area() {
    let presses = counter();
    let mut root = row(|| {
        let strip = Container::new(
            sized(30.0, SMALL),
            vec![box_item(button(SMALL, SMALL, &presses))],
        )
        .unwrap();
        vec![
            space(50.0),
            box_item(ClippedItem::new(box_item(strip), Clip::both())),
        ]
    });
    let told = crate::accessibility::snapshot(&[])
        .into_iter()
        .find(|node| node.role == focus::Role::Button)
        .expect("the button is exposed")
        .rect;
    assert_eq!(
        told,
        Rect::new(50.0, TOP, SMALL + REACH, SMALL),
        "a reader is told what the clip leaves"
    );
    click(&mut root, 55.0, TOP + SMALL + 2.0);
    assert_eq!(presses.get(), 0, "below the clip");
    click(&mut root, 50.0 + SMALL + 2.0, TOP + SMALL / 2.0);
    assert_eq!(presses.get(), 1, "beside the control, inside the clip");
}

#[test]
fn an_inert_control_grows_nothing() {
    let presses = counter();
    let mut root = row(|| {
        vec![
            space(50.0),
            box_item(button(SMALL, SMALL, &presses).inert(|| true)),
        ]
    });
    click(&mut root, 50.0 - 2.0, TOP + SMALL / 2.0);
    assert_eq!(presses.get(), 0);
    assert!(interactive_rects().is_empty());
}

/// Where a reader is told each button stands, left to right.
fn told_buttons() -> Vec<Rect> {
    let mut told: Vec<Rect> = crate::accessibility::snapshot(&[])
        .into_iter()
        .filter(|node| node.role == focus::Role::Button)
        .map(|node| node.rect)
        .collect();
    told.sort_by(|a, b| a.x.total_cmp(&b.x));
    told
}

#[test]
fn a_reader_is_told_only_the_part_of_its_grown_area_a_crowded_control_wins() {
    let (first, second) = (counter(), counter());
    let mut root = neighbors(&first, &second);
    let meet = 50.0 + SMALL + 2.0;
    assert_eq!(
        told_buttons(),
        vec![
            Rect::new(50.0 - REACH, TOP - REACH, meet - (50.0 - REACH), MIN_TARGET),
            Rect::new(meet, TOP - REACH, 2.0 + SMALL + REACH, MIN_TARGET),
        ],
        "each is told the side of the gap the pointer finds it on"
    );
    click(&mut root, meet - 0.5, TOP + SMALL / 2.0);
    assert_eq!((first.get(), second.get()), (1, 0));
    click(&mut root, meet + 0.5, TOP + SMALL / 2.0);
    assert_eq!((first.get(), second.get()), (1, 1));
}

#[test]
fn a_neighbor_s_own_rect_leaves_a_reader_told_only_the_control_s_side_of_it() {
    let (small, large) = (counter(), counter());
    let _root = row(|| {
        vec![
            space(50.0),
            box_item(button(SMALL, SMALL, &small)),
            box_item(button(40.0, 40.0, &large)),
        ]
    });
    assert_eq!(
        told_buttons(),
        vec![
            Rect::new(50.0 - REACH, TOP - REACH, SMALL + REACH, MIN_TARGET),
            Rect::new(50.0 + SMALL, TOP, 40.0, 40.0),
        ]
    );
}

#[test]
fn a_neighbor_reaching_only_a_corner_of_the_grown_area_leaves_the_control_its_full_size() {
    let (first, second) = (counter(), counter());
    let _root = row(|| {
        let below = Container::new(
            LayoutStyle::new()
                .flex_column()
                .shrink(0.0)
                .pad_top(SMALL + 2.0),
            vec![box_item(button(SMALL, SMALL, &second))],
        )
        .unwrap();
        vec![
            space(50.0),
            box_item(button(SMALL, SMALL, &first)),
            space(2.0),
            box_item(below),
        ]
    });
    assert_eq!(
        told_buttons()[0],
        Rect::new(50.0 - REACH, TOP - REACH, MIN_TARGET, MIN_TARGET),
        "the line through its center on each axis meets no neighbor"
    );
}

/// A small button in the page at 50 px, and a layer fixed over the page holding a 40 px button whose left edge lies `over` px inside the small one's right edge.
fn covered(small: &Rc<Cell<u32>>, layered: &Rc<Cell<u32>>, over: f32) -> Container {
    let root = row(|| {
        let layered = layered.clone();
        let layer = crate::fixed_layer::FixedLayer::new(
            LayoutStyle::new()
                .flex_row()
                .align(AlignItems::FLEX_START)
                .pad_top(TOP)
                .pad_left(50.0 + SMALL - over),
            move || Ok(vec![box_item(button(40.0, 40.0, &layered))]),
        )
        .unwrap();
        vec![
            space(50.0),
            box_item(button(SMALL, SMALL, small)),
            box_item(layer),
        ]
    });
    crate::context::relayout_if_dirty();
    root
}

/// A press goes to a layer fixed over the page before the page is asked, as the runner dispatches it.
fn click_through_layers(root: &mut Container, x: f32, y: f32) {
    for event in [press_at(x, y), release_at(x, y)] {
        if crate::dispatch_overlays(&event) == EventResult::Ignored {
            root.on_event(&event);
        }
    }
}

#[test]
fn a_layer_drawn_over_a_control_covers_its_grown_area_rather_than_crowding_it() {
    let (small, layered) = (counter(), counter());
    let mut root = covered(&small, &layered, 2.0);
    let told = told_buttons();
    assert!(
        told.contains(&Rect::new(
            50.0 - REACH,
            TOP - REACH,
            MIN_TARGET,
            MIN_TARGET
        )),
        "the page's control is told its whole minimum target: {told:?}"
    );
    click_through_layers(&mut root, 50.0 + SMALL + 2.0, TOP + SMALL / 2.0);
    assert_eq!(
        (small.get(), layered.get()),
        (0, 1),
        "the layer's button takes the press where it is drawn over the grown area"
    );
    click_through_layers(&mut root, 50.0 - 2.0, TOP + SMALL / 2.0);
    assert_eq!(
        (small.get(), layered.get()),
        (1, 1),
        "the page's control keeps the rest"
    );
}

/// Where two small neighbors meet, a point on either side of the gap goes to the one drawn nearer it.
fn alternate_across_the_gap(root: &mut Container, first: &Rc<Cell<u32>>, second: &Rc<Cell<u32>>) {
    let y = TOP + SMALL / 2.0;
    let before = (first.get(), second.get());
    click(root, 50.0 + SMALL + 1.0, y);
    assert_eq!((first.get(), second.get()), (before.0 + 1, before.1));
    click(root, 50.0 + SMALL + 3.0, y);
    assert_eq!((first.get(), second.get()), (before.0 + 1, before.1 + 1));
    click(root, 50.0 + SMALL + 1.0, y);
    assert_eq!((first.get(), second.get()), (before.0 + 2, before.1 + 1));
}

#[test]
fn each_event_is_answered_for_its_own_point_inside_a_dispatch_already_running() {
    let (first, second) = (counter(), counter());
    let mut root = neighbors(&first, &second);
    alternate_across_the_gap(&mut root, &first, &second);
    let running = dispatching();
    alternate_across_the_gap(&mut root, &first, &second);
    drop(running);
}

#[test]
fn events_delivered_straight_to_a_control_are_each_answered_for_their_own_point() {
    let presses = counter();
    reset_layout_runtime();
    focus::clear();
    crate::context::set_surface_size(geometry_core::Size::new(ROW, ROW));
    let mut lone = button(SMALL, SMALL, &presses);
    compute_layout(
        lone.layout_node(),
        AvailableSpace::Definite(SMALL),
        AvailableSpace::Definite(SMALL),
    )
    .unwrap();
    let mut press = |x: f32, y: f32| {
        lone.on_event(&press_at(x, y));
        lone.on_event(&release_at(x, y));
        presses.get()
    };
    assert_eq!(
        press(SMALL + REACH - 1.0, SMALL / 2.0),
        1,
        "in its grown area"
    );
    assert_eq!(press(SMALL + REACH + 1.0, SMALL / 2.0), 1, "past it");
    assert_eq!(
        press(SMALL / 2.0, SMALL + REACH - 1.0),
        2,
        "in it again, below"
    );
}
