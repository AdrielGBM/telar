use std::cell::{Cell, RefCell};
use std::rc::Rc;

use layout_core::AvailableSpace;
use platform_core::{Delivery, PointerSource, ScrollDelta};

use super::*;
use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime, set_surface_size};
use crate::layout_item::box_item;

const BAR_START: f32 = 140.0;
const BAR: f32 = 6.0;
/// Further than the minimum target size alone grows a bar this thin, so the outset is what reaches there.
const REACH: f32 = 15.0;

/// Lays `root` out as the whole of a 300×100 surface, as the runner lays a window out.
fn lay_out(root: NodeId) {
    set_surface_size(geometry_core::Size::new(300.0, 100.0));
    compute_layout(
        root,
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
}

fn press(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn release(x: f64, y: f64) -> Event {
    Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

fn to(x: f64, y: f64) -> Event {
    Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    }
}

fn wheel(x: f64, y: f64) -> Event {
    Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -10.0 },
        x,
        y,
        delivery: Delivery::Direct,
    }
}

fn click(root: &mut Container, x: f64) {
    root.on_event(&press(x, 50.0));
    root.on_event(&release(x, 50.0));
}

#[derive(Default)]
struct Heard {
    presses: Cell<u32>,
    wheels: Cell<u32>,
    hovered: Cell<bool>,
}

impl Heard {
    fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }
}

/// Whether a pane takes a press, which makes it a box a person operates, or only watches the pointer.
#[derive(Clone, Copy)]
enum Pane {
    Pressed,
    Watching,
}

fn pane(layout: LayoutStyle, heard: &Rc<Heard>, kind: Pane) -> StyledContainer {
    let (pressed, wheeled, hovered) = (heard.clone(), heard.clone(), heard.clone());
    let pane = StyledContainer::new(layout, |_| RectStyle::default(), vec![])
        .unwrap()
        .on_scroll(move |_, _| wheeled.wheels.set(wheeled.wheels.get() + 1))
        .on_hover(move |inside| hovered.hovered.set(inside));
    match kind {
        Pane::Pressed => pane.on_press(move |_| pressed.presses.set(pressed.presses.get() + 1)),
        Pane::Watching => pane,
    }
}

struct Split {
    root: Container,
    start: Rc<Heard>,
    bar: Rc<Heard>,
    end: Rc<Heard>,
    dragged: Rc<RefCell<Vec<(f32, f32)>>>,
}

/// A 300×100 row: a 140 px pane, a 6 px bar, and a pane taking the rest, the bar declared between them so the pane after it is stacked over it.
fn split(outset: bool, panes: Pane) -> Split {
    reset_layout_runtime();
    let _ = platform_core::take_window_commands();
    let (start, bar_heard, end) = (Heard::new(), Heard::new(), Heard::new());
    let dragged = Rc::new(RefCell::new(Vec::new()));
    let first = pane(
        LayoutStyle::new().width(BAR_START).shrink(0.0),
        &start,
        panes,
    );
    let second = pane(LayoutStyle::new().grow(1.0), &end, panes);
    let sink = dragged.clone();
    let bar = pane(
        LayoutStyle::new().width(BAR).shrink(0.0),
        &bar_heard,
        Pane::Pressed,
    )
    .cursor(Cursor::ColResize)
    .on_drag(move |x, y| sink.borrow_mut().push((x, y)));
    let bar = if outset {
        bar.hit_outset(Insets::new(0.0, REACH, 0.0, REACH))
    } else {
        bar
    };
    let root = Container::new(
        LayoutStyle::new().flex_row().width(300.0).height(100.0),
        vec![box_item(first), box_item(bar), box_item(second)],
    )
    .unwrap();
    lay_out(root.layout_node());
    Split {
        root,
        start,
        bar: bar_heard,
        end,
        dragged,
    }
}

const PAST_END: f64 = (BAR_START + BAR + REACH - 1.0) as f64;
const BEFORE_START: f64 = (BAR_START - REACH + 1.0) as f64;

#[test]
fn a_press_in_the_outset_is_the_box_s_over_a_pane_that_only_watches_the_pointer() {
    let mut split = split(true, Pane::Watching);
    click(&mut split.root, PAST_END);
    assert_eq!(split.bar.presses.get(), 1, "over the later pane");

    click(&mut split.root, BEFORE_START);
    assert_eq!(split.bar.presses.get(), 2, "over the earlier pane");

    click(&mut split.root, PAST_END + 2.0);
    assert_eq!(split.bar.presses.get(), 2, "past the outset");
}

#[test]
fn a_pane_that_takes_a_press_keeps_it_inside_its_own_rect() {
    let mut split = split(true, Pane::Pressed);
    click(&mut split.root, PAST_END);
    assert_eq!(split.end.presses.get(), 1, "the later pane");
    click(&mut split.root, BEFORE_START);
    assert_eq!(split.start.presses.get(), 1, "the earlier pane");
    assert_eq!(split.bar.presses.get(), 0);
}

#[test]
fn without_an_outset_the_bar_reaches_only_as_far_as_the_minimum_target() {
    let mut split = split(false, Pane::Watching);
    click(&mut split.root, PAST_END);
    assert_eq!(split.bar.presses.get(), 0);
    let within_minimum = f64::from(BAR_START + BAR + (crate::MIN_TARGET - BAR) / 2.0 - 1.0);
    click(&mut split.root, within_minimum);
    assert_eq!(split.bar.presses.get(), 1);
}

#[test]
fn the_wheel_in_the_outset_scrolls_the_pane_beneath() {
    let mut split = split(true, Pane::Watching);
    split.root.on_event(&wheel(PAST_END, 50.0));
    assert_eq!(split.end.wheels.get(), 1, "the later pane");
    split.root.on_event(&wheel(BEFORE_START, 50.0));
    assert_eq!(split.start.wheels.get(), 1, "the earlier pane");
    assert_eq!(
        split.bar.wheels.get(),
        0,
        "the outset never takes the wheel"
    );
}

#[test]
fn the_outset_takes_the_hover_and_the_cursor_from_the_pane_it_lies_over() {
    let mut split = split(true, Pane::Watching);
    split.root.on_event(&to(PAST_END, 50.0));
    assert!(split.bar.hovered.get());
    assert!(
        !split.end.hovered.get(),
        "the pane under the outset is covered"
    );
    assert_eq!(crate::cursor::requested_cursor(), Cursor::ColResize);

    split.root.on_event(&to(PAST_END + 20.0, 50.0));
    assert!(!split.bar.hovered.get());
    assert!(split.end.hovered.get());
    assert_eq!(crate::cursor::requested_cursor(), Cursor::Default);
}

#[test]
fn a_drag_from_the_outset_reports_points_local_to_the_laid_out_box() {
    let mut split = split(true, Pane::Watching);
    split.root.on_event(&press(PAST_END, 50.0));
    split.root.on_event(&to(PAST_END + 10.0, 50.0));
    split.root.on_event(&release(PAST_END + 10.0, 50.0));
    let local = (PAST_END as f32) - BAR_START;
    assert_eq!(
        *split.dragged.borrow(),
        vec![(local, 50.0), (local + 10.0, 50.0)]
    );
}

#[test]
fn an_inert_box_gives_its_outset_back() {
    reset_layout_runtime();
    let (bar_heard, end) = (Heard::new(), Heard::new());
    let bar = pane(
        LayoutStyle::new().width(BAR).shrink(0.0),
        &bar_heard,
        Pane::Pressed,
    )
    .hit_outset(Insets::new(0.0, REACH, 0.0, REACH))
    .inert(|| true);
    let second = pane(LayoutStyle::new().grow(1.0), &end, Pane::Pressed);
    let mut root = Container::new(
        LayoutStyle::new().flex_row().width(300.0).height(100.0),
        vec![box_item(bar), box_item(second)],
    )
    .unwrap();
    lay_out(root.layout_node());
    click(&mut root, (BAR + 2.0) as f64);
    assert_eq!(end.presses.get(), 1);
    assert_eq!(bar_heard.presses.get(), 0);
}

#[test]
fn a_reader_and_the_input_region_are_told_the_grown_area() {
    reset_layout_runtime();
    focus::clear();
    let bar = StyledContainer::new(
        LayoutStyle::new().width(BAR).shrink(0.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(focus::Role::Splitter)
    .on_drag(|_, _| {})
    .hit_outset(Insets::new(0.0, REACH, 0.0, REACH));
    let root = Container::new(
        LayoutStyle::new().flex_row().width(300.0).height(100.0),
        vec![
            box_item(Container::new(LayoutStyle::new().width(BAR_START), vec![]).unwrap()),
            box_item(bar),
        ],
    )
    .unwrap();
    lay_out(root.layout_node());
    let grown = Rect::new(BAR_START - REACH, 0.0, BAR + 2.0 * REACH, 100.0);

    let nodes = crate::accessibility::snapshot(&[]);
    let splitter = nodes
        .iter()
        .find(|node| node.role == focus::Role::Splitter)
        .expect("the splitter is exposed");
    assert_eq!(splitter.rect, grown);
    assert_eq!(input_region::interactive_rects(), vec![grown]);
}
/// The grown area starts above its taller-standing sibling's top, and a reader still meets the two in the order they are drawn along the line. The plain one keeps its own rect, so the grown one is told only the side of its outset that reaches away from it.
/// The grown area starts above its taller-standing sibling's top, and a reader still meets the two in the order they are drawn along the line.
#[test]
fn a_reader_meets_a_grown_control_where_it_is_drawn() {
    reset_layout_runtime();
    focus::clear();
    let button = |outset: f32| {
        StyledContainer::new(
            LayoutStyle::new().width(40.0).height(18.0),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .stop(focus::Role::Button)
        .on_press(|_| {})
        .hit_outset(Insets::all(outset))
    };
    let root = Container::new(
        LayoutStyle::new().flex_row().width(300.0).height(100.0),
        vec![box_item(button(0.0)), box_item(button(4.0))],
    )
    .unwrap();
    lay_out(root.layout_node());
    let widths: Vec<f32> = crate::accessibility::snapshot(&[])
        .into_iter()
        .filter(|node| node.role == focus::Role::Button)
        .map(|node| node.rect.width)
        .collect();
    assert_eq!(
        widths,
        [40.0, 44.0],
        "the plain one first, then the grown one"
    );
}

/// Presses taken by a box with an outset on its start side alone, one press left of its laid-out rect and one right of it, in a box that reads `direction`.
fn presses_either_side_of_a_start_outset(direction: i18n_core::Direction) -> [u32; 2] {
    reset_layout_runtime();
    let heard = Heard::new();
    let bar = pane(
        LayoutStyle::new()
            .width(crate::MIN_TARGET)
            .height(crate::MIN_TARGET),
        &heard,
        Pane::Pressed,
    )
    .hit_outset(Reactive::of(|| {
        crate::logical_insets(0.0, 0.0, 0.0, 0.0, Some(REACH), None)
    }));
    let mut root = Container::new(
        LayoutStyle::new()
            .flex_row()
            .justify(layout_core::JustifyContent::CENTER)
            .width(300.0)
            .height(100.0),
        vec![box_item(bar)],
    )
    .unwrap()
    .dir(direction);
    lay_out(root.layout_node());
    let reached = f64::from(crate::MIN_TARGET / 2.0 + REACH - 1.0);
    [-reached, reached].map(|from_middle| {
        let before = heard.presses.get();
        root.on_event(&press(150.0 + from_middle, 10.0));
        root.on_event(&release(150.0 + from_middle, 10.0));
        heard.presses.get() - before
    })
}

#[test]
fn an_outset_on_the_start_side_reaches_left_of_a_box_read_left_to_right() {
    assert_eq!(
        presses_either_side_of_a_start_outset(i18n_core::Direction::Ltr),
        [1, 0]
    );
}

#[test]
fn an_outset_on_the_start_side_reaches_right_of_a_box_read_right_to_left() {
    assert_eq!(
        presses_either_side_of_a_start_outset(i18n_core::Direction::Rtl),
        [0, 1]
    );
}

/// What a document is told `target` does with the pointer over it.
fn told_of_the_pointer(target: StyledContainer) -> renderer_core::PointerReach {
    let id = renderer_core::ElementId(target.layout_node().into());
    lay_out(target.layout_node());
    ui_tree::ComponentList::new(target)
        .commands()
        .iter()
        .find_map(|command| match command {
            renderer_core::DrawCommand::PushElement { element } if element.id == id => {
                Some(element.semantics.pointer)
            }
            _ => None,
        })
        .expect("the box is an element")
}

#[test]
fn a_document_is_told_which_boxes_take_a_press_and_which_let_it_through() {
    use renderer_core::PointerReach;

    crate::set_surface_conventions(platform_core::SurfaceConventions {
        reads_elements: true,
        ..Default::default()
    });
    let plain = || {
        StyledContainer::new(
            LayoutStyle::new().width(40.0).height(20.0),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap()
    };
    assert_eq!(told_of_the_pointer(plain()), PointerReach::Inherited);
    assert_eq!(
        told_of_the_pointer(plain().on_hover(|_| {})),
        PointerReach::Inherited,
        "a box that only watches the pointer takes no press"
    );
    assert_eq!(
        told_of_the_pointer(plain().on_press(|_| {})),
        PointerReach::Taken
    );
    assert_eq!(
        told_of_the_pointer(plain().input_opaque()),
        PointerReach::Taken
    );
    assert_eq!(
        told_of_the_pointer(plain().holds_stroke()),
        PointerReach::Taken
    );
    assert_eq!(
        told_of_the_pointer(plain().input_transparent()),
        PointerReach::Passed
    );
    assert_eq!(
        told_of_the_pointer(plain().on_press(|_| {}).inert(|| true)),
        PointerReach::Closed
    );
}
