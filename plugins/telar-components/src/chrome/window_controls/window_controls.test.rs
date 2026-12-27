use std::cell::Cell;
use std::rc::Rc;

use telar::backend::{set_surface_maximized, take_window_commands};
use telar::testing::{center, moved, press, release, route};
use telar::{
    AvailableSpace, ComponentList, ControlSize, DrawCommand, LayoutItem, LayoutStyle, PathData,
    RectStyle, Role, StyledContainer, WindowCommand, box_item, compute_layout, relayout_if_dirty,
};

use crate::chrome::window_controls::window_controls::{WindowControlsProps, window_controls};
use crate::shared;

const BAR: (f32, f32) = (400.0, 40.0);

fn laid_out(item: Box<dyn LayoutItem>) -> ComponentList {
    compute_layout(
        item.layout_node(),
        AvailableSpace::Definite(BAR.0),
        AvailableSpace::Definite(BAR.1),
    )
    .unwrap();
    relayout_if_dirty();
    ComponentList::new(item)
}

fn fresh() {
    crate::test_support::fresh_layout_runtime();
    set_surface_maximized(false);
    take_window_commands();
}

fn controls(props: WindowControlsProps) -> telar::testing::Scoped<ComponentList> {
    fresh();
    telar::testing::scoped(|| laid_out(window_controls(props).unwrap()))
}

fn nodes(tree: &ComponentList) -> Vec<telar::AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

/// What a reader hears each button called and where it is drawn, in order.
fn buttons(tree: &ComponentList) -> Vec<(String, telar::Rect)> {
    nodes(tree)
        .into_iter()
        .filter(|node| node.role == Role::Button)
        .map(|node| (node.name, node.rect))
        .collect()
}

fn names(tree: &ComponentList) -> Vec<String> {
    buttons(tree).into_iter().map(|(name, _)| name).collect()
}

fn button(tree: &ComponentList, name: &str) -> telar::Rect {
    buttons(tree)
        .into_iter()
        .find(|(named, _)| named == name)
        .map(|(_, rect)| rect)
        .unwrap_or_else(|| panic!("no button named {name}"))
}

fn click(tree: &mut ComponentList, name: &str) {
    let (x, y) = center(button(tree, name));
    route(tree, &press(x, y));
    route(tree, &release(x, y));
}

fn asked() -> Vec<WindowCommand> {
    take_window_commands()
        .into_iter()
        .filter(|command| !matches!(command, WindowCommand::SetCursor(_)))
        .collect()
}

/// The paths of each mark `tree` draws, in order.
fn marks(tree: &ComponentList) -> Vec<Vec<PathData>> {
    let mut marks: Vec<Vec<PathData>> = Vec::new();
    for command in tree.commands().iter() {
        match command {
            DrawCommand::PushElement { element } if element.semantics.role == Role::Drawing => {
                marks.push(Vec::new());
            }
            DrawCommand::Path { data, .. } => {
                marks
                    .last_mut()
                    .expect("a path is a mark's")
                    .push((**data).clone());
            }
            _ => {}
        }
    }
    marks
}

#[test]
fn the_controls_are_minimize_maximize_and_close_in_a_group_named_window() {
    let tree = controls(WindowControlsProps::props().build());
    assert_eq!(names(&tree), ["Minimize", "Maximize", "Close"]);
    let reading = telar::inspect::FrameReading::of(&tree.commands());
    assert!(
        reading
            .boxes()
            .any(|(_, read)| read.name.as_deref() == Some("Window")),
        "the buttons are not grouped as the window's"
    );
}

#[test]
fn minimize_and_maximize_can_be_left_out_and_close_cannot() {
    let tree = controls(
        WindowControlsProps::props()
            .minimize_button(false)
            .maximize_button(false)
            .build(),
    );
    assert_eq!(names(&tree), ["Close"]);
}

#[test]
fn a_maximized_window_is_offered_restore_drawn_as_two_squares() {
    let tree = controls(WindowControlsProps::props().build());
    let at_rest = marks(&tree);
    set_surface_maximized(true);
    relayout_if_dirty();
    assert_eq!(names(&tree), ["Minimize", "Restore", "Close"]);
    let maximized = marks(&tree);
    assert_eq!(maximized[0], at_rest[0], "minimize keeps its mark");
    assert_ne!(maximized[1], at_rest[1], "maximize keeps its square");
    assert_eq!(maximized[2], at_rest[2], "close keeps its mark");

    set_surface_maximized(false);
    relayout_if_dirty();
    assert_eq!(names(&tree), ["Minimize", "Maximize", "Close"]);
    assert_eq!(marks(&tree), at_rest);
}

#[test]
fn maximizing_leaves_the_pressed_button_focused() {
    let mut tree = controls(WindowControlsProps::props().build());
    click(&mut tree, "Maximize");
    let pressed = telar::focus::current();
    assert!(pressed.is_some());
    set_surface_maximized(true);
    relayout_if_dirty();
    assert_eq!(names(&tree), ["Minimize", "Restore", "Close"]);
    assert_eq!(telar::focus::current(), pressed);
}

#[test]
fn minimize_and_maximize_ask_the_platform() {
    let mut tree = controls(WindowControlsProps::props().build());
    click(&mut tree, "Minimize");
    assert_eq!(asked(), [WindowCommand::Minimize]);
    click(&mut tree, "Maximize");
    assert_eq!(asked(), [WindowCommand::ToggleMaximize]);
}

#[test]
fn close_closes_the_window_unless_told_otherwise() {
    let mut tree = controls(WindowControlsProps::props().build());
    click(&mut tree, "Close");
    assert_eq!(asked(), [WindowCommand::Close]);
    drop(tree);

    let closed = Rc::new(Cell::new(0));
    let count = closed.clone();
    let mut tree = controls(
        WindowControlsProps::props()
            .on_close(move || count.set(count.get() + 1))
            .build(),
    );
    click(&mut tree, "Close");
    assert_eq!(closed.get(), 1);
    assert!(
        asked().is_empty(),
        "a close of the caller's own closes nothing else"
    );
}

/// Each button is a square as tall as any other control of its size, so the controls stand level with the rest of a bar.
#[test]
fn every_button_is_a_control_s_square() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let tree = controls(WindowControlsProps::props().size(size).build());
        let side = shared::control_height(size);
        for (name, rect) in buttons(&tree) {
            assert_eq!((rect.width, rect.height), (side, side), "{size:?}: {name}");
            assert!(rect.width >= shared::MIN_TARGET, "{size:?}: {name}");
        }
    }
}

#[test]
fn a_drag_from_a_window_control_in_a_bar_that_moves_the_window_does_not_move_it() {
    fresh();
    let mut tree = telar::testing::scoped(|| {
        let controls = window_controls(WindowControlsProps::props().build()).unwrap();
        let bar = StyledContainer::new(
            LayoutStyle::row().width(BAR.0).height(BAR.1),
            |_| RectStyle::default(),
            vec![controls],
        )
        .unwrap()
        .moves_window(true);
        laid_out(box_item(bar))
    });
    let (x, y) = center(button(&tree, "Minimize"));
    route(&mut tree, &press(x, y));
    route(&mut tree, &moved(x + 20.0, y));
    route(&mut tree, &release(x + 20.0, y));
    assert!(!asked().contains(&WindowCommand::Drag));

    let (x, y) = (BAR.0 as f64 - 10.0, BAR.1 as f64 / 2.0);
    route(&mut tree, &press(x, y));
    route(&mut tree, &moved(x - 20.0, y));
    assert_eq!(
        asked(),
        [WindowCommand::Drag],
        "the bar's empty space still moves it"
    );
}
