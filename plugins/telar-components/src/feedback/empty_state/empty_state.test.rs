use telar::focus::Role;
use telar::testing::lay_out;
use telar::{AccessNode, Children, ComponentList, HeadingLevel};

use crate::{EmptyStateProps, ListProps, empty_state, list};

/// What a reader is told of `built`, laid out in a 360×240 box, in reading order.
fn read(built: Box<dyn telar::LayoutItem>) -> Vec<AccessNode> {
    lay_out(built.layout_node(), 360.0, 240.0);
    telar::inspect::snapshot(&ComponentList::new(built).commands())
}

fn named<'a>(nodes: &'a [AccessNode], name: &str) -> Vec<&'a AccessNode> {
    nodes.iter().filter(|node| node.name == name).collect()
}

fn words() -> EmptyStateProps {
    EmptyStateProps::props()
        .title("No layers yet")
        .description("Draw a shape to add one.")
        .heading_level(HeadingLevel::Two)
        .build()
}

/// One in the page is read in place, its title a heading of the level it is given, and nothing of it is live.
#[test]
fn a_note_is_read_in_place_with_its_title_a_heading() {
    crate::test_support::fresh_layout_runtime();
    let nodes = read(empty_state(words()).unwrap());
    let title = named(&nodes, "No layers yet");
    assert_eq!(title.len(), 1, "{nodes:?}");
    assert_eq!(title[0].role, Role::Heading(HeadingLevel::Two));
    assert!(
        nodes.iter().all(|node| node.role.live().is_none()),
        "{nodes:?}"
    );
}

/// Announced, its title is a status and nothing else, heard once, and what it describes is read after it, outside the region.
#[test]
fn an_announced_one_says_its_title_alone_as_a_status() {
    crate::test_support::fresh_layout_runtime();
    let mut props = words();
    props.announced = true;
    let nodes = read(empty_state(props).unwrap());
    let title = named(&nodes, "No layers yet");
    assert_eq!(title.len(), 1, "heard once: {nodes:?}");
    assert_eq!(title[0].role, Role::Status);
    let status = nodes
        .iter()
        .position(|node| node.role == Role::Status)
        .unwrap();
    let described = nodes
        .iter()
        .position(|node| node.name == "Draw a shape to add one.")
        .unwrap();
    assert!(described > status, "{nodes:?}");
    assert_ne!(nodes[described].parent, Some(status), "{nodes:?}");
}

/// Handed to a collection, it is the collection's status that says its title, once, and the empty state holds no region of its own.
#[test]
fn in_a_collection_its_title_is_said_by_the_collection_s_status_alone() {
    crate::test_support::fresh_layout_runtime();
    let built = list(
        ListProps::<&str>::props()
            .label("Layers")
            .empty(crate::EmptyContent::new(words))
            .build(),
    )
    .unwrap();
    let nodes = read(built);
    let title = named(&nodes, "No layers yet");
    assert_eq!(title.len(), 1, "heard once: {nodes:?}");
    assert_eq!(title[0].role, Role::Status);
    assert_eq!(
        nodes
            .iter()
            .filter(|node| node.role == Role::Status)
            .count(),
        1,
        "{nodes:?}"
    );
    assert!(
        !named(&nodes, "Draw a shape to add one.").is_empty(),
        "{nodes:?}"
    );
}

/// What its actions hold is no part of the collection it stands in: an empty state built there stands for itself, so the collection still says the title of its own.
#[test]
fn an_empty_state_inside_its_actions_does_not_take_the_collection_s_status() {
    crate::test_support::fresh_layout_runtime();
    let inner =
        Children::one(|| empty_state(EmptyStateProps::props().title("Nothing imported").build()));
    let built = list(
        ListProps::<&str>::props()
            .label("Layers")
            .empty(crate::EmptyContent::new(move || {
                EmptyStateProps::props()
                    .title("No layers yet")
                    .children(inner.clone())
                    .build()
            }))
            .build(),
    )
    .unwrap();
    let nodes = read(built);
    let statuses: Vec<&str> = nodes
        .iter()
        .filter(|node| node.role == Role::Status)
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(statuses, ["No layers yet"], "{nodes:?}");
}

/// The empty state written in a collection's `empty` slot is the one it shows while it has nothing.
#[test]
fn the_empty_state_written_in_a_collection_s_slot_is_the_one_it_shows() {
    crate::test_support::fresh_layout_runtime();
    let empty = telar::__markup::markup(|sink: &mut crate::markup::EmptySink| {
        telar::__markup::MarkupCall::call(sink, words(), empty_state)
    });
    let built = list(
        ListProps::<&str>::props()
            .label("Layers")
            .empty(empty)
            .build(),
    )
    .unwrap();
    let nodes = read(built);
    assert_eq!(named(&nodes, "No layers yet")[0].role, Role::Status);
    assert!(named(&nodes, "Nothing to show").is_empty(), "{nodes:?}");
}

/// What stands where a collection has nothing is one empty state, so a second written in its `empty` slot is refused.
#[test]
fn a_second_empty_state_in_a_collection_s_slot_is_refused() {
    crate::test_support::fresh_layout_runtime();
    let empty = telar::__markup::markup(|sink: &mut crate::markup::EmptySink| {
        telar::__markup::MarkupCall::call(sink, words(), empty_state)?;
        telar::__markup::MarkupCall::call(
            sink,
            EmptyStateProps::props().title("Nothing here").build(),
            empty_state,
        )
    });
    let built = list(
        ListProps::<&str>::props()
            .label("Layers")
            .empty(empty)
            .build(),
    );
    let refused = built.err().expect("a second empty state is refused");
    assert!(
        refused.to_string().contains("one `empty_state`"),
        "{refused}"
    );
}

/// A gradient its `style` fills it with is laid over the surface it is drawn in, as a box's own gradient is.
#[test]
fn a_gradient_its_style_fills_it_with_runs_across_the_surface_drawn() {
    use telar::{Color, DrawCommand, Gradient, GradientKind, Paint, Point, ShapeStyle};
    crate::test_support::fresh_layout_runtime();
    let down: telar::SurfaceAmendment =
        std::rc::Rc::new(|style: telar::RectStyle, r: telar::Rect| {
            style.with_fill(Paint::Gradient(Gradient::linear(
                Point::new(r.x, r.y),
                Point::new(r.x, r.y + r.height),
                &[
                    (0.0, Color::rgb(0.2, 0.3, 0.9)),
                    (1.0, Color::rgb(0.9, 0.9, 0.9)),
                ],
            )))
        });
    let built = empty_state(
        EmptyStateProps::props()
            .title("Start your first design")
            .style(down)
            .build(),
    )
    .unwrap();
    lay_out(built.layout_node(), 360.0, 240.0);
    let tree = ComponentList::new(built);
    let commands = tree.commands();
    let (rect, kind) = commands
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, style } => match &style.fill {
                Some(Paint::Gradient(gradient)) => Some((*rect, gradient.kind)),
                _ => None,
            },
            _ => None,
        })
        .expect("its surface is filled with the gradient");
    assert_eq!(
        kind,
        GradientKind::Linear {
            start: Point::new(rect.x, rect.y),
            end: Point::new(rect.x, rect.y + rect.height),
        }
    );
}
