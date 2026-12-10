use std::rc::Rc;

use telar::testing::{Scoped, center, moved, press, route};
use telar::{
    AvailableSpace, BorderRadius, Children, ComponentList, Container, LayoutItem, LayoutStyle,
    NodeId, Rect, RectStyle, RwSignal, SurfaceAmendment, Tone, Variant, box_item, compute_layout,
    focus::Role, fragment, set_direction, signal,
};

use super::*;
use crate::test_support::{TokensTheme, fresh_layout_runtime, painted_at};
use crate::{ButtonProps, ButtonTokens, button};

const R: f32 = 6.0;
const W: f32 = 2.0;

fn rounded() -> BorderRadius {
    BorderRadius::all(R)
}

fn corners(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> BorderRadius {
    BorderRadius {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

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
        .tone(Tone::from(telar::Color::rgba(0.1, 0.3, 0.8, 1.0)))
        .build()
}

fn line(axis: Axis) -> LayoutStyle {
    match axis {
        Axis::Horizontal => LayoutStyle::row(),
        Axis::Vertical => LayoutStyle::column(),
    }
}

struct Group {
    tree: ComponentList,
    root: NodeId,
}

/// `members` built as the members of a group laid along `axis`, as a component joining controls builds its children.
fn grouped(axis: Axis, members: Children) -> Scoped<Group> {
    fresh_layout_runtime();
    telar::focus::clear();
    themed();
    telar::testing::scoped(|| {
        let node = signal(None);
        let built = members
            .build_with_membership(JoinedContext::new(axis, move || node.get()))
            .unwrap();
        let group = Container::new(line(axis), built).unwrap();
        node.set(Some(group.layout_node()));
        mounted(vec![box_item(group)])
    })
}

fn mounted(items: Vec<Box<dyn LayoutItem>>) -> Group {
    let root = Container::new(LayoutStyle::new().width(600.0).height(400.0), items).unwrap();
    let root_node = root.layout_node();
    let group = Group {
        tree: ComponentList::new(box_item(root)),
        root: root_node,
    };
    group.lay_out();
    group
}

impl Group {
    fn lay_out(&self) {
        compute_layout(
            self.root,
            AvailableSpace::Definite(600.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        telar::relayout_if_dirty();
        let _ = self.tree.commands();
    }

    /// The corners and frame widths of each button `names` names.
    fn shapes(&self, names: &[&str]) -> Vec<(BorderRadius, [f32; 4])> {
        names
            .iter()
            .map(|name| shape(painted_at(&self.tree, self.rect_of(name))))
            .collect()
    }

    fn rect_of(&self, name: &str) -> Rect {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Button && node.name == name)
            .map(|node| node.rect)
            .expect("a button of that name is drawn")
    }
}

fn buttons(props: Vec<ButtonProps>) -> Children {
    let props = Rc::new(props);
    Children::new(move || {
        props
            .iter()
            .map(|props| button(props.clone()))
            .collect::<Result<Vec<_>, _>>()
    })
}

fn three(axis: Axis) -> Scoped<Group> {
    grouped(
        axis,
        buttons(vec![
            outlined("Left"),
            outlined("Middle"),
            outlined("Right"),
        ]),
    )
}

/// Members whose labels `labels` holds, built again whenever it changes, as a `for` in the group's children builds them.
fn following(labels: RwSignal<Vec<&'static str>>) -> Scoped<Group> {
    grouped(
        Axis::Horizontal,
        Children::new(move || {
            let members = fragment(
                move || labels.get(),
                |label| *label,
                |label| button(outlined(label)),
                0.0,
            );
            Ok(vec![box_item(Container::from_slots(
                LayoutStyle::row(),
                vec![members],
            )?)])
        }),
    )
}

fn shape(style: RectStyle) -> (BorderRadius, [f32; 4]) {
    let widths = style.border.map_or([0.0; 4], |border| border.widths);
    (style.radius, widths)
}

fn first_shape() -> (BorderRadius, [f32; 4]) {
    (corners(R, 0.0, 0.0, R), [W; 4])
}

fn middle_shape() -> (BorderRadius, [f32; 4]) {
    (BorderRadius::zero(), [W, W, W, 0.0])
}

fn last_shape() -> (BorderRadius, [f32; 4]) {
    (corners(0.0, R, R, 0.0), [W, W, W, 0.0])
}

#[test]
fn a_horizontal_group_squares_the_joined_corners_and_keeps_one_line_between_members() {
    let tree = three(Axis::Horizontal);
    assert_eq!(
        tree.shapes(&["Left", "Middle", "Right"]),
        vec![first_shape(), middle_shape(), last_shape()]
    );
}

#[test]
fn right_to_left_text_flips_which_physical_side_is_joined() {
    set_direction(telar::Direction::Rtl);
    let tree = three(Axis::Horizontal);
    let joined = tree.shapes(&["Left", "Middle", "Right"]);
    set_direction(telar::Direction::Ltr);
    assert_eq!(joined, right_to_left_shapes());
}

#[test]
fn a_vertical_group_joins_top_and_bottom() {
    let tree = three(Axis::Vertical);
    assert_eq!(
        tree.shapes(&["Left", "Middle", "Right"]),
        vec![
            (corners(R, R, 0.0, 0.0), [W; 4]),
            (BorderRadius::zero(), [0.0, W, W, W]),
            (corners(0.0, 0.0, R, R), [0.0, W, W, W]),
        ]
    );
}

#[test]
fn a_lone_member_keeps_every_corner_and_its_whole_frame() {
    let tree = grouped(Axis::Horizontal, buttons(vec![outlined("Alone")]));
    assert_eq!(tree.shapes(&["Alone"]), vec![(rounded(), [W; 4])]);
}

#[test]
fn a_button_outside_any_group_is_drawn_as_it_always_is() {
    fresh_layout_runtime();
    themed();
    let built = buttons(vec![outlined("Left"), outlined("Right")])
        .build()
        .unwrap();
    let tree = mounted(vec![box_item(
        Container::new(LayoutStyle::row(), built).unwrap(),
    )]);
    assert_eq!(
        tree.shapes(&["Left", "Right"]),
        vec![(rounded(), [W; 4]); 2]
    );
}

#[test]
fn members_that_join_or_leave_move_the_ends_of_the_group() {
    let labels = signal(vec!["One", "Two"]);
    let tree = following(labels);
    assert_eq!(
        tree.shapes(&["One", "Two"]),
        vec![first_shape(), last_shape()]
    );

    labels.set(vec!["One", "Two", "Three"]);
    tree.lay_out();
    assert_eq!(
        tree.shapes(&["One", "Two", "Three"]),
        vec![first_shape(), middle_shape(), last_shape()],
        "the member that was last is joined to the one after it"
    );

    labels.set(vec!["Two", "Three"]);
    tree.lay_out();
    assert_eq!(
        tree.shapes(&["Two", "Three"]),
        vec![first_shape(), last_shape()],
        "the member after the one that left is first now"
    );

    labels.set(vec!["Two"]);
    tree.lay_out();
    assert_eq!(tree.shapes(&["Two"]), vec![(rounded(), [W; 4])]);
}

#[test]
fn a_member_built_again_in_the_middle_keeps_its_place() {
    let labels = signal(vec!["One", "Two", "Three"]);
    let tree = following(labels);

    labels.set(vec!["One", "Again", "Three"]);
    tree.lay_out();
    assert_eq!(
        tree.shapes(&["One", "Again", "Three"]),
        vec![first_shape(), middle_shape(), last_shape()],
        "built last, but drawn in the middle"
    );

    labels.set(vec!["One", "Three"]);
    tree.lay_out();
    labels.set(vec!["One", "Back", "Three"]);
    tree.lay_out();
    assert_eq!(
        tree.shapes(&["One", "Back", "Three"]),
        vec![first_shape(), middle_shape(), last_shape()],
        "a member added between two others joins both"
    );
}

#[test]
fn a_member_keeps_its_joined_shape_hovered_and_pressed() {
    let mut tree = three(Axis::Horizontal);
    let (x, y) = center(tree.rect_of("Left"));

    route(&mut tree.tree, &moved(x, y));
    let hovered = painted_at(&tree.tree, tree.rect_of("Left"));
    assert!(hovered.fill.is_some(), "the hover wash is drawn");
    assert_eq!(shape(hovered), first_shape());

    route(&mut tree.tree, &press(x, y));
    assert_eq!(
        shape(painted_at(&tree.tree, tree.rect_of("Left"))),
        first_shape(),
        "pressed"
    );
}

#[test]
fn a_disabled_member_keeps_its_joined_shape() {
    let tree = grouped(
        Axis::Horizontal,
        buttons(vec![
            outlined("Left"),
            ButtonProps {
                disabled: telar::Reactive::of(|| true),
                ..outlined("Off")
            },
            outlined("Right"),
        ]),
    );
    assert_eq!(
        tree.shapes(&["Left", "Off", "Right"]),
        vec![first_shape(), middle_shape(), last_shape()]
    );
}

#[test]
fn a_toggle_member_keeps_its_joined_shape_on_and_off() {
    let on = signal(true);
    let toggled = |label: &str| ButtonProps {
        selected: Some(on.into()),
        ..outlined(label)
    };
    let tree = grouped(
        Axis::Horizontal,
        buttons(vec![toggled("Bold"), toggled("Italic")]),
    );
    assert_eq!(
        tree.shapes(&["Bold", "Italic"]),
        vec![first_shape(), last_shape()],
        "on"
    );

    on.set(false);
    assert_eq!(
        tree.shapes(&["Bold", "Italic"]),
        vec![first_shape(), last_shape()],
        "off, in the neutral frame"
    );
}

#[test]
fn a_style_amendment_cannot_round_a_joined_corner() {
    let rounder: SurfaceAmendment =
        Rc::new(|style: RectStyle| style.with_radius(BorderRadius::all(12.0)));
    let tree = grouped(
        Axis::Horizontal,
        buttons(vec![
            ButtonProps {
                style: Some(rounder.clone()),
                ..outlined("Left")
            },
            ButtonProps {
                style: Some(rounder),
                ..outlined("Right")
            },
        ]),
    );
    assert_eq!(
        tree.shapes(&["Left", "Right"]),
        vec![
            (corners(12.0, 0.0, 0.0, 12.0), [W; 4]),
            (corners(0.0, 12.0, 12.0, 0.0), [W, W, W, 0.0]),
        ]
    );
}

/// The focus id of a control registered on `node`, as a member writes it.
fn standing_on(node: NodeId) -> RwSignal<Option<FocusId>> {
    let id = telar::focus::next_id();
    telar::focus::register_at(id, telar::focus::FocusKind::Widget, node);
    signal(Some(id))
}

#[test]
fn a_place_reads_its_sides_among_the_members_drawn_now_inside_its_group() {
    fresh_layout_runtime();
    let items: Vec<Box<dyn LayoutItem>> = (0..3)
        .map(|_| box_item(Container::new(LayoutStyle::new(), Vec::new()).unwrap()))
        .collect();
    let nodes: Vec<_> = items.iter().map(|item| item.layout_node()).collect();
    let row = Container::new(LayoutStyle::row(), items).unwrap();
    let row_node = row.layout_node();
    let group = JoinedContext::new(Axis::Horizontal, move || Some(row_node));
    let places: Vec<JoinedPlace> = [nodes[2], nodes[0], nodes[1]]
        .into_iter()
        .map(|node| group.claim(standing_on(node), || false))
        .collect();
    let unbuilt = group.claim(signal(None), || false);
    let unattached = Container::new(LayoutStyle::new(), Vec::new()).unwrap();
    let unattached_node = unattached.layout_node();
    let not_yet_hung = group.claim(standing_on(unattached_node), || false);
    let held_elsewhere = Container::new(LayoutStyle::new(), Vec::new()).unwrap();
    let elsewhere_node = held_elsewhere.layout_node();
    let _root = Container::new(
        LayoutStyle::row(),
        vec![box_item(row), box_item(held_elsewhere)],
    )
    .unwrap();
    let elsewhere = group.claim(standing_on(elsewhere_node), || false);

    assert_eq!(
        places.iter().map(JoinedPlace::sides).collect::<Vec<_>>(),
        vec![
            Some(JoinedSides {
                start: true,
                end: false
            }),
            Some(JoinedSides {
                start: false,
                end: true
            }),
            Some(JoinedSides {
                start: true,
                end: true
            }),
        ],
        "claimed out of order, joined in the order they are placed"
    );
    assert_eq!(
        unbuilt.sides(),
        None,
        "a member with no box built is not drawn"
    );
    assert_eq!(
        not_yet_hung.sides(),
        None,
        "a member whose box is not hung in the group's yet is not drawn in it"
    );
    assert_eq!(
        elsewhere.sides(),
        None,
        "nor one whose box is drawn after the group, outside it"
    );
}

fn right_to_left_shapes() -> Vec<(BorderRadius, [f32; 4])> {
    vec![
        (corners(0.0, R, R, 0.0), [W; 4]),
        (BorderRadius::zero(), [W, 0.0, W, W]),
        (corners(R, 0.0, 0.0, R), [W, 0.0, W, W]),
    ]
}

#[test]
fn flipping_the_writing_direction_of_a_built_group_swaps_its_squared_corners() {
    let tree = three(Axis::Horizontal);

    set_direction(telar::Direction::Rtl);
    tree.lay_out();
    let flipped = tree.shapes(&["Left", "Middle", "Right"]);
    set_direction(telar::Direction::Ltr);
    tree.lay_out();
    let back = tree.shapes(&["Left", "Middle", "Right"]);

    assert_eq!(flipped, right_to_left_shapes());
    assert_eq!(back, vec![first_shape(), middle_shape(), last_shape()]);
}

#[test]
fn a_keyed_reorder_that_moves_no_box_of_its_own_moves_the_joined_sides() {
    let labels = signal(vec!["One", "Two"]);
    let tree = following(labels);

    labels.set(vec!["Two", "One"]);
    tree.lay_out();
    assert_eq!(
        tree.shapes(&["Two", "One"]),
        vec![first_shape(), last_shape()]
    );
}

#[test]
fn a_hidden_member_gives_its_place_up_until_it_is_shown() {
    let shown = signal(true);
    let tree = grouped(
        Axis::Horizontal,
        Children::new(move || {
            let trailing = button(outlined("Two"))?;
            telar::place_item(trailing.layout_node(), move |style| {
                style.shown(shown.get())
            });
            Ok(vec![button(outlined("One"))?, trailing])
        }),
    );

    shown.set(false);
    tree.lay_out();
    assert_eq!(
        tree.shapes(&["One"]),
        vec![(rounded(), [W; 4])],
        "alone while the member after it is hidden"
    );

    shown.set(true);
    tree.lay_out();
    assert_eq!(
        tree.shapes(&["One", "Two"]),
        vec![first_shape(), last_shape()]
    );
}

#[test]
fn a_button_in_an_overlay_opened_from_a_member_does_not_join_the_group() {
    let tree = grouped(
        Axis::Horizontal,
        Children::new(|| {
            let opened = telar::Overlay::click_through(LayoutStyle::new(), || {
                Ok(vec![button(outlined("Inside"))?])
            })?;
            let trigger = Container::new(
                LayoutStyle::row(),
                vec![button(outlined("Open"))?, box_item(opened)],
            )?;
            Ok(vec![button(outlined("Left"))?, box_item(trigger)])
        }),
    );
    tree.lay_out();

    assert_eq!(
        tree.shapes(&["Left", "Open", "Inside"]),
        vec![first_shape(), last_shape(), (rounded(), [W; 4])]
    );
}

/// A member that is on fills or frames itself in its tone, so it takes both lines it stands between, and its neighbors drop theirs there: its fill or frame shows whole.
#[test]
fn a_member_that_is_on_takes_the_lines_on_both_its_sides() {
    for variant in [Variant::Outline, Variant::Solid, Variant::Soft] {
        let toggled = |label: &str, on: bool| ButtonProps {
            selected: Some(signal(on).into()),
            variant,
            ..outlined(label)
        };
        let tree = grouped(
            Axis::Horizontal,
            buttons(vec![
                toggled("Left", false),
                toggled("Middle", true),
                toggled("Right", false),
            ]),
        );
        assert_eq!(
            tree.shapes(&["Left", "Middle", "Right"]),
            vec![
                (corners(R, 0.0, 0.0, R), [W, 0.0, W, W]),
                (BorderRadius::zero(), [W; 4]),
                last_shape(),
            ],
            "{variant:?}"
        );
    }
}
