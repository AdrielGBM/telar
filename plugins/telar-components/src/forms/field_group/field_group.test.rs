use telar::{
    Axis, Children, ComponentList, Direction, DrawCommand, LayoutItem, Reactive, Role, focus,
    relayout_if_dirty, signal,
};

use crate::{
    ButtonProps, CheckboxProps, FieldGroupProps, LabelColumn, LabelPlacement, RadioGroupProps,
    RadioProps, SwitchProps, ToggleGroupProps, ToggleItemProps, button, checkbox, field_group,
    radio, radio_group, switch, toggle_group, toggle_item,
};

fn group_of(props: FieldGroupProps, labels: &'static [&'static str]) -> ComponentList {
    let members = Children::new(move || {
        labels
            .iter()
            .map(|label| checkbox(CheckboxProps::props().label(*label).build()))
            .collect()
    });
    let item: Box<dyn LayoutItem> = field_group(FieldGroupProps {
        children: members,
        ..props
    })
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    ComponentList::new(item)
}

fn enabled(role: Role) -> Vec<bool> {
    focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == role)
        .map(|exposed| exposed.enabled)
        .collect()
}

fn ink_of(tree: &ComponentList, words: &str) -> telar::Color {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, style, .. } if &**text == words => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{words:?} is drawn"))
}

/// Every member is disabled while the group is and enabled again once it is not, and draws muted meanwhile, as its own `disabled` makes it.
#[test]
fn a_disabled_group_disables_and_mutes_every_member_while_it_holds() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let disabled = signal(true);
    let tree = group_of(
        FieldGroupProps::props()
            .label("Show on canvas")
            .disabled(telar::Reactive::of(move || disabled.get()))
            .build(),
        &["Rulers", "Guides"],
    );
    assert_eq!(enabled(Role::CheckBox), [false, false]);
    assert_eq!(ink_of(&tree, "Rulers"), telar::use_theme_tokens().muted());
    disabled.set(false);
    assert_eq!(enabled(Role::CheckBox), [true, true]);
    assert_ne!(ink_of(&tree, "Rulers"), telar::use_theme_tokens().muted());
}

#[test]
fn a_disabled_group_disables_its_buttons_and_leaves_its_links() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let disabled = signal(true);
    let members = Children::new(|| {
        [
            ButtonProps::props().label("Reset").build(),
            ButtonProps::props()
                .label("Read more")
                .to(crate::test_support::docs())
                .build(),
        ]
        .into_iter()
        .map(button)
        .collect()
    });
    let item = field_group(
        FieldGroupProps::props()
            .label("Export")
            .disabled(Reactive::of(move || disabled.get()))
            .children(members)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    let tree = ComponentList::new(item);
    assert_eq!(enabled(Role::Button), [false]);
    let link = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.name == "Read more")
        .and_then(|node| node.id)
        .expect("the link is a control");
    assert!(!focus::is_disabled(link.id));
    disabled.set(false);
    assert_eq!(enabled(Role::Button), [true]);
}

/// A group inside a member of a disabled group is disabled with it.
#[test]
fn a_group_inside_a_disabled_group_disables_its_members_too() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let inner = Children::one(|| {
        field_group(
            FieldGroupProps::props()
                .label("Guides")
                .children(Children::one(|| {
                    checkbox(CheckboxProps::props().label("Snap to guides").build())
                }))
                .build(),
        )
    });
    let item = field_group(
        FieldGroupProps::props()
            .label("Snapping")
            .disabled(true)
            .children(inner)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    assert_eq!(enabled(Role::CheckBox), [false]);
}

/// The legend is drawn and is the group's name, which a reader hears once, on the group: the drawn words are not read again inside it.
#[test]
fn the_legend_names_the_group_and_is_not_read_twice() {
    crate::test_support::fresh_layout_runtime();
    let tree = group_of(
        FieldGroupProps::props().label("Show on canvas").build(),
        &["Rulers", "Guides"],
    );
    let nodes = telar::inspect::snapshot(&tree.commands());
    let named: Vec<&Role> = nodes
        .iter()
        .filter(|node| node.name == "Show on canvas")
        .map(|node| &node.role)
        .collect();
    assert_eq!(named, [&Role::NamedGroup]);
    ink_of(&tree, "Show on canvas");
}

fn legend_style(tree: &ComponentList, words: &str) -> (f32, u16) {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, style, .. } if &**text == words => {
                Some((style.font_size, style.font_weight))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{words:?} is drawn"))
}

/// Twelve toggles set apart, wider together than the 400 px the group is given, in a group running along `orientation`: how far along the furthest of them ends.
fn furthest_toggle(orientation: Axis) -> f32 {
    crate::test_support::fresh_layout_runtime();
    let toggles = Children::one(|| {
        toggle_group(
            ToggleGroupProps::<usize>::props()
                .label("Theme")
                .gap(8.0)
                .children(Children::new(|| {
                    (0..12_usize)
                        .map(|at| {
                            toggle_item(
                                ToggleItemProps::props()
                                    .value(at)
                                    .label(format!("Palette number {at}"))
                                    .build(),
                            )
                        })
                        .collect()
                }))
                .build(),
        )
    });
    let tree = telar::testing::scoped(|| {
        let item = field_group(
            FieldGroupProps::props()
                .label("Appearance")
                .orientation(orientation)
                .children(toggles)
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 600.0);
        ComponentList::new(item)
    });
    let _drawn = tree.commands();
    let ends: Vec<f32> = crate::test_support::drawn(Role::Button)
        .into_iter()
        .map(|toggle| toggle.x + toggle.width)
        .collect();
    assert_eq!(ends.len(), 12);
    ends.into_iter().fold(0.0, f32::max)
}

#[test]
fn a_member_that_wraps_does_so_inside_a_group_either_way_it_runs() {
    for orientation in [Axis::Vertical, Axis::Horizontal] {
        let end = furthest_toggle(orientation);
        assert!(end <= 400.0, "{orientation:?}: {end}");
    }
}

#[test]
fn a_column_of_members_taller_than_its_room_stays_one_column() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let item = field_group(
        FieldGroupProps::props()
            .label("Layers")
            .children(Children::new(|| {
                (0..20)
                    .map(|at| checkbox(CheckboxProps::props().label(format!("Layer {at}")).build()))
                    .collect()
            }))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 100.0);
    let _tree = ComponentList::new(item);
    let starts: Vec<f32> = crate::test_support::drawn(Role::CheckBox)
        .into_iter()
        .map(|drawn| drawn.x)
        .collect();
    assert_eq!(starts.len(), 20);
    assert!(starts.iter().all(|start| *start == starts[0]), "{starts:?}");
}

/// A group inside no other draws its legend as a title, at the outline's third step in the strong weight; a group nested in its members draws its legend at the size its members' labels are, in the same weight, knowing it is nested from the group around it.
#[test]
fn a_nested_group_draws_its_legend_at_the_label_size() {
    crate::test_support::fresh_layout_runtime();
    let formats = Children::one(|| {
        field_group(
            FieldGroupProps::props()
                .label("Formats")
                .children(Children::one(|| {
                    checkbox(CheckboxProps::props().label("PNG").build())
                }))
                .build(),
        )
    });
    let item = field_group(
        FieldGroupProps::props()
            .label("Export")
            .children(formats)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    let tree = ComponentList::new(item);
    let base = telar::Inherited::initial().text.font_size;
    let strong = telar::use_theme_tokens().font_weight_strong();
    let label = legend_style(&tree, "PNG").0;
    assert_eq!(label, base);
    assert_eq!(legend_style(&tree, "Export"), (base * 1.25, strong));
    assert_eq!(legend_style(&tree, "Formats"), (label, strong));
}

/// A group of a radio group, a switch and a checkbox, each with its label beside it and no two labels as wide, and the switch and the checkbox bound to `on`.
fn labels_beside(on: telar::RwSignal<(bool, bool)>) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    telar::testing::scoped(|| {
        let members = Children::new(move || {
            [
                radio_group(
                    RadioGroupProps::<u8>::props()
                        .label("Format")
                        .label_placement(LabelPlacement::Beside)
                        .children(Children::one(|| {
                            radio(RadioProps::props().value(0_u8).label("PNG").build())
                        }))
                        .build(),
                ),
                switch(
                    SwitchProps::props()
                        .label("Embed the color profile")
                        .label_placement(LabelPlacement::Beside)
                        .selected(on.bind(|on| on.0, |on, now| on.0 = now))
                        .build(),
                ),
                checkbox(
                    CheckboxProps::props()
                        .label("Hidden layers")
                        .label_placement(LabelPlacement::Beside)
                        .description("Drawn as if they were shown")
                        .selected(on.bind(|on| on.1, |on, now| on.1 = now))
                        .build(),
                ),
            ]
            .into_iter()
            .collect()
        });
        let item = field_group(
            FieldGroupProps::props()
                .label("Export")
                .children(members)
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 300.0);
        relayout_if_dirty();
        ComponentList::new(item)
    })
}

#[test]
fn a_switch_and_a_checkbox_with_their_labels_beside_stand_in_the_column_of_the_groups_controls() {
    let tree = labels_beside(signal((false, false)));
    let start = |role| crate::test_support::drawn(role)[0].x;
    let column = start(Role::Radio);
    assert_eq!(start(Role::Switch), column);
    assert_eq!(start(Role::CheckBox), column);
    for label in ["Embed the color profile", "Hidden layers"] {
        let label = telar::testing::drawn_text(&tree, label).unwrap().rect;
        assert!(label.x + label.width <= column, "{label:?} before {column}");
    }
    let description = telar::testing::drawn_text(&tree, "Drawn as if").unwrap();
    assert_eq!(description.rect.x, column);
}

#[test]
fn a_press_on_the_label_beside_a_switch_or_a_checkbox_flips_it() {
    let on = signal((false, false));
    let mut tree = labels_beside(on);
    for (label, flipped) in [
        ("Embed the color profile", (true, false)),
        ("Hidden layers", (true, true)),
    ] {
        let label = telar::testing::drawn_text(&tree, label).unwrap().rect;
        let (x, y) = telar::testing::center(label);
        telar::testing::route(&mut tree, &telar::testing::press(x, y));
        telar::testing::route(&mut tree, &telar::testing::release(x, y));
        assert_eq!(on.get(), flipped);
    }
}

#[test]
fn a_switch_and_a_checkbox_are_named_and_described_by_texts_drawn_apart_from_them() {
    let tree = labels_beside(signal((false, false)));
    let nodes = telar::inspect::snapshot(&tree.commands());
    let named = |role: Role| {
        let nodes: Vec<_> = nodes.iter().filter(|node| node.role == role).collect();
        assert_eq!(nodes.len(), 1);
        nodes[0]
    };
    assert_eq!(named(Role::Switch).name, "Embed the color profile");
    let checkbox = named(Role::CheckBox);
    assert_eq!(checkbox.name, "Hidden layers");
    assert_eq!(
        checkbox.description.as_deref(),
        Some("Drawn as if they were shown")
    );
}

/// Two groups one under the other, the first of a checkbox under a short label and the second of a switch under a long one, both handed `column`.
fn two_groups(
    column: Option<LabelColumn>,
    direction: Direction,
    wide: telar::RwSignal<bool>,
) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::set_direction(direction);
    telar::testing::scoped(|| {
        let short = Children::one(|| {
            checkbox(
                CheckboxProps::props()
                    .label("Grid")
                    .label_placement(LabelPlacement::Beside)
                    .build(),
            )
        });
        let long = Children::one(move || {
            switch(
                SwitchProps::props()
                    .label(Reactive::of(move || match wide.get() {
                        true => "Embed the color profile in every file".to_string(),
                        false => "Embed the color profile".to_string(),
                    }))
                    .label_placement(LabelPlacement::Beside)
                    .build(),
            )
        });
        let group = |label: &'static str, members| FieldGroupProps {
            label_column: column,
            ..FieldGroupProps::props()
                .label(label)
                .children(members)
                .build()
        };
        let page = telar::StyledContainer::new(
            telar::LayoutStyle::column(),
            |_| telar::RectStyle::default(),
            vec![
                field_group(group("Canvas", short)).unwrap(),
                field_group(group("Export", long)).unwrap(),
            ],
        )
        .unwrap();
        telar::testing::lay_out(page.layout_node(), 400.0, 300.0);
        relayout_if_dirty();
        ComponentList::new(page)
    })
}

/// How far in from the start edge the control of `role` stands.
fn from_the_start(role: Role, direction: Direction) -> f32 {
    let drawn = crate::test_support::drawn(role)[0];
    match direction {
        Direction::Ltr => drawn.x,
        Direction::Rtl => 400.0 - drawn.x - drawn.width,
    }
}

#[test]
fn groups_handed_the_same_label_column_start_their_controls_at_one_place_in_either_direction() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let wide = signal(false);
        let tree = two_groups(Some(LabelColumn::new()), direction, wide);
        let shared = from_the_start(Role::Switch, direction);
        assert_eq!(from_the_start(Role::CheckBox, direction), shared);
        wide.set(true);
        relayout_if_dirty();
        relayout_if_dirty();
        let widened = from_the_start(Role::Switch, direction);
        assert!(widened > shared, "{widened} against {shared}");
        assert_eq!(from_the_start(Role::CheckBox, direction), widened);
        drop(tree);
    }
    telar::set_direction(Direction::Ltr);
}

#[test]
fn groups_handed_no_label_column_line_up_their_own_labels_alone() {
    let ltr = Direction::Ltr;
    let _tree = two_groups(None, ltr, signal(false));
    assert!(from_the_start(Role::CheckBox, ltr) < from_the_start(Role::Switch, ltr));
}
