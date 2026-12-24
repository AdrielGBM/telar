use telar::{Axis, Children, ComponentList, DrawCommand, LayoutItem, Role, focus, signal};

use crate::{
    CheckboxProps, FieldGroupProps, ToggleGroupProps, ToggleItemProps, checkbox, field_group,
    toggle_group, toggle_item,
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
                .spacing(8.0)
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
