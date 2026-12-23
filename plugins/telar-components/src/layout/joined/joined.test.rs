use std::rc::Rc;

use crate::layout::joined::joined::{JoinedProps, joined};
use crate::test_support::{TokensTheme, fresh_layout_runtime, painted_at};
use crate::{
    ButtonProps, ButtonTokens, SeparatorProps, ToggleGroupProps, ToggleItemProps, button,
    separator, toggle_group, toggle_item,
};
use telar::focus::{self, Role};

use telar::testing::Scoped;
use telar::{
    AccessNode, AvailableSpace, Axis, BorderRadius, Children, ComponentList, Container, Direction,
    DrawCommand, LayoutError, LayoutItem, LayoutStyle, Rect, Variant, box_item, compute_layout,
    set_direction,
};

const R: f32 = 6.0;
const W: f32 = 2.0;

fn themed() {
    telar::set_theme(TokensTheme {
        role: R,
        tokens: Some(ButtonTokens {
            radius: Some(R),
            border_width: Some(W),
            ..ButtonTokens::default()
        }),
    });
}

fn outlined(label: &str) -> ButtonProps {
    ButtonProps::props()
        .label(label.to_string())
        .variant(Variant::Outline)
        .build()
}

fn buttons(labels: &'static [&'static str]) -> Vec<Box<dyn LayoutItem>> {
    labels
        .iter()
        .map(|label| button(outlined(label)).unwrap())
        .collect()
}

fn mounted(
    build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    focus::clear();
    themed();
    let tree = telar::testing::scoped(move || {
        let root = Container::new(
            LayoutStyle::new().flex_row().width(600.0).height(400.0),
            vec![build().unwrap()],
        )
        .unwrap();
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(600.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        telar::relayout_if_dirty();
        ComponentList::new(box_item(root))
    });
    let _ = tree.commands();
    tree
}

fn group(
    label: &'static str,
    orientation: Axis,
    children: impl Fn() -> Vec<Box<dyn LayoutItem>> + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let children = Rc::new(children);
    joined(
        JoinedProps::props()
            .label(label)
            .orientation(orientation)
            .children(Children::new(move || Ok(children())))
            .build(),
    )
}

fn nodes(tree: &ComponentList) -> Vec<AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

fn found(tree: &ComponentList, role: Role, name: &str) -> AccessNode {
    nodes(tree)
        .into_iter()
        .find(|node| node.role == role && node.name == name)
        .expect("a node of that role and name is there")
}

fn corners_of(tree: &ComponentList, names: &[&str]) -> Vec<BorderRadius> {
    names
        .iter()
        .map(|name| painted_at(tree, found(tree, Role::Button, name).rect).radius)
        .collect()
}

fn corners(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> BorderRadius {
    BorderRadius {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

fn right(rect: Rect) -> f32 {
    rect.x + rect.width
}

fn export() -> Result<Box<dyn LayoutItem>, LayoutError> {
    group("Export", Axis::Horizontal, || {
        buttons(&["Save", "Save as", "Share"])
    })
}

#[test]
fn a_document_hears_a_group_named_by_its_label() {
    let was = telar::testing::set_element_capture(true);
    let tree = mounted(export);
    let heard = tree.commands().iter().find_map(|command| match command {
        DrawCommand::PushElement { element }
            if element.semantics.label.as_deref() == Some("Export") =>
        {
            Some(element.semantics.role.clone())
        }
        _ => None,
    });
    telar::testing::set_element_capture(was);
    assert_eq!(heard, Some(Role::Group));
}

#[test]
fn tab_visits_each_control_in_the_group() {
    let tree = mounted(export);
    let mut visited = Vec::new();
    for _ in 0..3 {
        focus::focus_next();
        let _ = tree.commands();
        visited.push(
            nodes(&tree)
                .into_iter()
                .find(|node| node.focused)
                .map(|node| node.name)
                .expect("a control holds focus"),
        );
    }
    assert_eq!(visited, ["Save", "Save as", "Share"]);
}

#[test]
fn buttons_side_by_side_are_square_where_they_meet_and_round_at_the_ends() {
    let tree = mounted(|| {
        group("Align", Axis::Horizontal, || {
            buttons(&["Left", "Middle", "Right"])
        })
    });
    assert_eq!(
        corners_of(&tree, &["Left", "Middle", "Right"]),
        vec![
            corners(R, 0.0, 0.0, R),
            BorderRadius::zero(),
            corners(0.0, R, R, 0.0)
        ]
    );
}

#[test]
fn neighbors_share_one_frame_line() {
    let tree = mounted(|| group("Align", Axis::Horizontal, || buttons(&["Left", "Right"])));
    let (left, right_one) = (
        found(&tree, Role::Button, "Left").rect,
        found(&tree, Role::Button, "Right").rect,
    );
    assert_eq!(right(left) - right_one.x, W);
}

#[test]
fn right_to_left_text_rounds_the_ends_the_row_starts_and_finishes_at() {
    set_direction(Direction::Rtl);
    let tree = mounted(|| group("Align", Axis::Horizontal, || buttons(&["Left", "Right"])));
    let drawn = corners_of(&tree, &["Left", "Right"]);
    set_direction(Direction::Ltr);
    assert_eq!(
        drawn,
        vec![corners(0.0, R, R, 0.0), corners(R, 0.0, 0.0, R)]
    );
}

#[test]
fn controls_down_a_column_are_square_where_they_meet_and_stretched_to_one_width() {
    let tree = mounted(|| group("Layers", Axis::Vertical, || buttons(&["Up", "Move down"])));
    assert_eq!(
        corners_of(&tree, &["Up", "Move down"]),
        vec![corners(R, R, 0.0, 0.0), corners(0.0, 0.0, R, R)]
    );
    assert_eq!(
        found(&tree, Role::Button, "Up").rect.width,
        found(&tree, Role::Button, "Move down").rect.width
    );
}

#[test]
fn a_separator_among_them_runs_across_the_way_they_run() {
    let tree = mounted(|| {
        group("Edit", Axis::Horizontal, || {
            let mut built = buttons(&["Cut"]);
            built.push(separator(SeparatorProps::props().build()).unwrap());
            built.extend(buttons(&["Paste"]));
            built
        })
    });
    let rule = nodes(&tree)
        .into_iter()
        .find(|node| node.role == Role::Separator)
        .expect("the rule is told to a reader");
    assert_eq!(rule.orientation, Some(Axis::Vertical));
}

#[test]
fn a_separator_among_them_stands_as_clear_of_the_control_before_it_as_of_the_one_after() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        set_direction(direction);
        let tree = mounted(|| {
            group("Edit", Axis::Horizontal, || {
                let mut built = buttons(&["Cut"]);
                built.push(separator(SeparatorProps::props().build()).unwrap());
                built.extend(buttons(&["Paste"]));
                built
            })
        });
        let rule = nodes(&tree)
            .into_iter()
            .find(|node| node.role == Role::Separator)
            .expect("the rule is told to a reader")
            .rect;
        let (cut, paste) = (
            found(&tree, Role::Button, "Cut").rect,
            found(&tree, Role::Button, "Paste").rect,
        );
        set_direction(Direction::Ltr);
        let (before, after) = match direction {
            Direction::Ltr => (cut, paste),
            Direction::Rtl => (paste, cut),
        };
        let clear_before = rule.x - right(before);
        assert!(clear_before > 0.0, "{direction:?}: {clear_before}");
        assert_eq!(after.x - right(rule), clear_before, "{direction:?}");
    }
}

#[test]
fn a_toggle_group_with_no_spacing_joins_its_items_into_one_shape() {
    let tree = mounted(|| {
        let items = Children::new(|| {
            ["Left", "Center", "Right"]
                .into_iter()
                .map(|label| {
                    toggle_item(ToggleItemProps::props().value(label).label(label).build())
                })
                .collect()
        });
        toggle_group(
            ToggleGroupProps::<&str>::props()
                .label("Align")
                .children(items)
                .build(),
        )
    });
    assert_eq!(
        corners_of(&tree, &["Left", "Center", "Right"]),
        vec![
            corners(R, 0.0, 0.0, R),
            BorderRadius::zero(),
            corners(0.0, R, R, 0.0)
        ]
    );
}
