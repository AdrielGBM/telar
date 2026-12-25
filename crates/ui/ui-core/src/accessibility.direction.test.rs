use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle};
use renderer_core::{RectStyle, TextStyle};

use super::*;
use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime, set_direction};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::text::Text;

/// The surface laid out right to left until dropped.
struct RightToLeft;

impl RightToLeft {
    fn new() -> Self {
        reset_layout_runtime();
        focus::clear();
        set_direction(Direction::Rtl);
        Self
    }
}

impl Drop for RightToLeft {
    fn drop(&mut self) {
        set_direction(Direction::Ltr);
        focus::clear();
    }
}

fn words(text: &'static str) -> Text {
    Text::new(
        move || text.to_string(),
        LayoutStyle::new().width(60.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap()
}

fn button(caption: &'static str) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().pad_x(8.0),
        |_| RectStyle::default(),
        vec![box_item(words(caption))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
}

fn row(items: Vec<Box<dyn LayoutItem>>) -> Container {
    Container::new(LayoutStyle::new().flex_row(), items).unwrap()
}

fn heard(page: Container) -> Vec<String> {
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(page)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    snapshot(&ui_tree::ComponentList::new(root).commands())
        .into_iter()
        .map(|node| node.name)
        .filter(|name| !name.is_empty())
        .collect()
}

/// A title with its action beside it, both lined up from the top: in right to left the title stands on the right, where reading starts.
#[test]
fn a_title_beside_its_action_is_read_first_on_a_right_to_left_surface() {
    let _rtl = RightToLeft::new();
    let page = row(vec![box_item(words("Title")), box_item(button("Open"))]);
    assert_eq!(heard(page), ["Title", "Open"]);
}

/// A box said to read left to right keeps that order inside it on a right-to-left surface, and is read as one piece where it stands among what is around it.
#[test]
fn a_left_to_right_box_reads_its_own_way_on_a_right_to_left_surface() {
    let _rtl = RightToLeft::new();
    let island = row(vec![box_item(words("Two")), box_item(words("Three"))]).dir(Direction::Ltr);
    let page = row(vec![box_item(words("One")), box_item(island)]);
    assert_eq!(heard(page), ["One", "Two", "Three"]);
}

/// A box said to read right to left on a left-to-right surface is read from its right edge.
#[test]
fn a_right_to_left_box_reads_from_its_right_on_a_left_to_right_surface() {
    reset_layout_runtime();
    focus::clear();
    let island = row(vec![box_item(words("Two")), box_item(words("Three"))]).dir(Direction::Rtl);
    let page = row(vec![box_item(words("One")), box_item(island)]);
    assert_eq!(heard(page), ["One", "Two", "Three"]);
}

/// A control in a right-to-left row is read after the words on its right, the row's start, and before those on its left.
#[test]
fn a_row_of_words_and_controls_is_read_from_its_right_on_a_right_to_left_surface() {
    let _rtl = RightToLeft::new();
    let page = row(vec![
        box_item(words("Name")),
        box_item(button("Edit")),
        box_item(words("Done")),
    ]);
    assert_eq!(heard(page), ["Name", "Edit", "Done"]);
}

fn placed(name: &str, x: f32, parent: Option<usize>, direction: Option<Direction>) -> AccessNode {
    AccessNode {
        parent,
        direction,
        ..unaddressed(
            AccessOrigin {
                surface: None,
                element: None,
                part: AccessPart::Whole,
                nth: 0,
            },
            Role::Label,
            name.to_string(),
            Rect::new(x, 0.0, 100.0, 20.0),
        )
    }
}

/// A grafted surface's top nodes join the siblings of the node it is drawn in along that node's direction.
#[test]
fn a_grafted_snapshot_joins_a_right_to_left_node_from_its_right() {
    let rtl = Some(Direction::Rtl);
    let frame = vec![
        AccessNode {
            rect: Rect::new(0.0, 0.0, 400.0, 20.0),
            ..placed("Row", 0.0, None, rtl)
        },
        placed("Start", 300.0, Some(0), rtl),
        placed("End", 0.0, Some(0), rtl),
    ];
    let canvas = vec![placed("Middle", 150.0, None, None)];
    let nodes = graft(frame, vec![(Some(0), canvas)], Direction::Ltr);
    let names: Vec<&str> = platform_core::accessibility::children_of(&nodes, Some(0))
        .map(|child| nodes[child].name.as_str())
        .collect();
    assert_eq!(names, ["Start", "Middle", "End"]);
}

/// Nodes read on a right-to-left surface, with no direction said on any of them, are joined from the right.
#[test]
fn a_grafted_snapshot_joins_the_top_of_a_right_to_left_surface_from_its_right() {
    let frame = vec![
        placed("Start", 300.0, None, None),
        placed("End", 0.0, None, None),
    ];
    let canvas = vec![placed("Middle", 150.0, None, None)];
    let nodes = graft(frame, vec![(None, canvas)], Direction::Rtl);
    let names: Vec<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names, ["Start", "Middle", "End"]);
}

#[test]
fn a_direction_that_reads_state_lays_the_box_out_the_way_it_reads_now() {
    reset_layout_runtime();
    focus::clear();
    let reversed = reactive_core::signal(false);
    let ((first, root), _built) = crate::OwnedBuild::run(|| {
        let first = words("one");
        let node = first.layout_node();
        let line = row(vec![box_item(first), box_item(words("two"))]).dir(
            reactive_core::Reactive::of(move || {
                Some(match reversed.get() {
                    true => Direction::Rtl,
                    false => Direction::Ltr,
                })
            }),
        );
        (node, box_item(line))
    });
    let space = AvailableSpace::Definite(400.0);
    compute_layout(root.layout_node(), space, space).unwrap();
    let left = || {
        crate::context::layout_signal(first)
            .expect("laid out")
            .get()
            .x
    };
    assert_eq!(left(), 0.0);

    reversed.set(true);
    crate::context::relayout_if_dirty();
    assert!(left() > 0.0, "the first word starts at the right");
}
