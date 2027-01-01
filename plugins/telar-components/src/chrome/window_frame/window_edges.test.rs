use super::*;
use telar::backend::take_window_commands;
use telar::testing::press;
use telar::{AvailableSpace, WindowCommand, compute_layout};

const WIDTH: f32 = 400.0;
const HEIGHT: f32 = 300.0;

fn window() -> Box<dyn LayoutItem> {
    let content = StyledContainer::new(
        LayoutStyle::new().grow(1.0),
        |_| RectStyle::default(),
        Vec::new(),
    )
    .unwrap();
    let root = box_item(
        StyledContainer::new(
            LayoutStyle::new().flex_column().width(WIDTH).height(HEIGHT),
            |_| RectStyle::default(),
            vec![
                box_item(content),
                window_edges(WindowEdgesProps::props().build()).unwrap(),
            ],
        )
        .unwrap(),
    );
    telar::backend::set_surface_size(telar::Size::new(WIDTH, HEIGHT));
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(WIDTH),
        AvailableSpace::Definite(HEIGHT),
    )
    .unwrap();
    root
}

fn resized_by(x: f32, y: f32) -> Vec<WindowEdge> {
    crate::test_support::fresh_layout_runtime();
    let mut window = telar::testing::scoped(window);
    take_window_commands();
    window.on_event(&press(x, y));
    take_window_commands()
        .into_iter()
        .filter_map(|command| match command {
            WindowCommand::DragResize(edge) => Some(edge),
            _ => None,
        })
        .collect()
}

#[test]
fn a_press_on_each_border_pulls_that_edge_of_the_window() {
    let (right, bottom) = (WIDTH - 1.0, HEIGHT - 1.0);
    let (middle_x, middle_y) = (WIDTH / 2.0, HEIGHT / 2.0);
    for (x, y, edge) in [
        (middle_x, 1.0, WindowEdge::North),
        (middle_x, bottom, WindowEdge::South),
        (1.0, middle_y, WindowEdge::West),
        (right, middle_y, WindowEdge::East),
        (1.0, 1.0, WindowEdge::NorthWest),
        (right, 1.0, WindowEdge::NorthEast),
        (1.0, bottom, WindowEdge::SouthWest),
        (right, bottom, WindowEdge::SouthEast),
        (CORNER_REACH - 1.0, 1.0, WindowEdge::NorthWest),
    ] {
        assert_eq!(resized_by(x, y), vec![edge], "a press at ({x}, {y})");
    }
}

#[test]
fn a_press_inside_the_border_resizes_nothing() {
    assert!(resized_by(WIDTH / 2.0, HEIGHT / 2.0).is_empty());
    let past_the_handle = REACH + (telar::MIN_TARGET - REACH) / 2.0 + 1.0;
    assert!(resized_by(past_the_handle, HEIGHT / 2.0).is_empty());
    assert_eq!(
        resized_by(past_the_handle - 2.0, HEIGHT / 2.0),
        vec![WindowEdge::West],
        "a handle is found across the minimum target"
    );
}

#[test]
fn a_right_to_left_line_puts_the_start_handles_on_the_east_edge() {
    assert_eq!(as_drawn(WindowEdge::West, Direction::Rtl), WindowEdge::East);
    assert_eq!(
        as_drawn(WindowEdge::SouthEast, Direction::Rtl),
        WindowEdge::SouthWest
    );
    assert_eq!(
        as_drawn(WindowEdge::North, Direction::Rtl),
        WindowEdge::North
    );
    for edge in WindowEdge::ALL {
        assert_eq!(as_drawn(edge, Direction::Ltr), edge);
    }
}
