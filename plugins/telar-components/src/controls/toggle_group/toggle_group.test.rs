use telar::testing::{Scoped, named, press, release};
use telar::{
    AccessNode, AvailableSpace, Color, ComponentList, Container, DrawCommand, NamedKey, RectStyle,
    ShapeStyle, StyledContainer, Toggled, compute_layout, focus, signal,
};

use std::cell::RefCell;
use std::rc::Rc;

use telar::{Children, LayoutItem, LayoutStyle, Role, box_item};

use crate::{ToggleGroupProps, ToggleItemProps, toggle_group, toggle_item};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Align {
    Start,
    Center,
    End,
}

fn item(value: Align, label: &'static str) -> ToggleItemProps<Align> {
    ToggleItemProps::props().value(value).label(label).build()
}

fn aligns(items: [ToggleItemProps<Align>; 3]) -> Children {
    let items = Rc::new(RefCell::new(Some(items)));
    Children::new(move || {
        let items = items.borrow_mut().take().expect("built once");
        items.into_iter().map(toggle_item).collect()
    })
}

fn three() -> Children {
    aligns([
        item(Align::Start, "Start"),
        item(Align::Center, "Center"),
        item(Align::End, "End"),
    ])
}

fn mounted(props: ToggleGroupProps<Align>) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    focus::clear();
    let tree = telar::testing::scoped(|| {
        let group = toggle_group(props).unwrap();
        let root = Container::new(
            LayoutStyle::new().flex_row().width(400.0).height(100.0),
            vec![group],
        )
        .unwrap();
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
        ComponentList::new(box_item(root))
    });
    let _ = tree.commands();
    tree
}

fn nodes(tree: &ComponentList) -> Vec<AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

fn option(tree: &ComponentList, name: &str) -> AccessNode {
    nodes(tree)
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == name)
        .unwrap_or_else(|| panic!("an item named {name}"))
}

fn pressed(tree: &ComponentList) -> Vec<String> {
    nodes(tree)
        .into_iter()
        .filter(|node| node.role == Role::Button && node.toggled == Some(Toggled::On))
        .map(|node| node.name)
        .collect()
}

fn tap(tree: &mut ComponentList, name: &str) {
    let rect = option(tree, name).rect;
    let (x, y) = (
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    );
    tree.on_event(&press(x, y));
    tree.on_event(&release(x, y));
}

fn key(tree: &mut ComponentList, key: NamedKey) {
    tree.on_event(&named(key));
}

/// The item a focused group points a reader at.
fn pointed(tree: &ComponentList) -> Option<String> {
    let nodes = nodes(tree);
    let group = nodes
        .iter()
        .find(|node| node.role == Role::Group && node.focused)?;
    let item = group.active_descendant?;
    nodes
        .iter()
        .find(|node| node.id == Some(item))
        .map(|node| node.name.clone())
}

#[test]
fn a_group_of_one_presses_what_is_tapped_releasing_the_one_before() {
    let value = signal(None::<Align>);
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(value)
            .children(three())
            .build(),
    );

    tap(&mut tree, "Center");
    assert_eq!(value.peek(), Some(Align::Center));
    tap(&mut tree, "End");
    assert_eq!(value.peek(), Some(Align::End));
    assert_eq!(pressed(&tree), vec!["End"]);
}

#[test]
fn pressing_the_pressed_item_of_a_group_of_one_leaves_none() {
    let value = signal(Some(Align::Start));
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(value)
            .children(three())
            .build(),
    );

    tap(&mut tree, "Start");
    assert_eq!(value.peek(), None);
    assert!(pressed(&tree).is_empty());
}

#[test]
fn a_group_of_several_keeps_what_is_pressed_in_the_order_it_was_pressed() {
    let value = signal(Vec::<Align>::new());
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(value)
            .children(three())
            .build(),
    );

    tap(&mut tree, "End");
    tap(&mut tree, "Start");
    assert_eq!(value.peek(), vec![Align::End, Align::Start]);
    tap(&mut tree, "End");
    assert_eq!(value.peek(), vec![Align::Start]);
}

#[test]
fn every_press_reports_its_item_and_whether_it_was_left_pressed() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(signal(None::<Align>))
            .on_toggle(move |value, on| sink.borrow_mut().push((value, on)))
            .children(three())
            .build(),
    );

    tap(&mut tree, "Center");
    tap(&mut tree, "Center");
    assert_eq!(
        *seen.borrow(),
        vec![(Align::Center, true), (Align::Center, false)]
    );
}

#[test]
fn the_group_is_one_tab_stop_named_by_its_label_holding_buttons_heard_pressed_or_not() {
    let tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(signal(Some(Align::Center)))
            .children(three())
            .build(),
    );

    focus::focus_next();
    let entered = focus::current().expect("Tab enters the group");
    focus::focus_next();
    assert_eq!(
        focus::current(),
        Some(entered),
        "and there is no second stop"
    );

    let nodes = nodes(&tree);
    let group = nodes
        .iter()
        .position(|node| node.role == Role::Group && node.name == "Align")
        .unwrap_or_else(|| panic!("a group named Align: {nodes:?}"));
    let items: Vec<_> = nodes
        .iter()
        .filter(|node| node.role == Role::Button)
        .map(|node| (node.parent == Some(group), node.toggled))
        .collect();
    assert_eq!(
        items,
        vec![
            (true, Some(Toggled::Off)),
            (true, Some(Toggled::On)),
            (true, Some(Toggled::Off)),
        ]
    );
}

#[test]
fn the_arrows_move_the_cursor_without_pressing_and_enter_or_space_press_where_it_rests() {
    for activation in [NamedKey::Enter, NamedKey::Space] {
        let value = signal(None::<Align>);
        let mut tree = mounted(
            ToggleGroupProps::props()
                .label("Align")
                .value(value)
                .children(three())
                .build(),
        );
        focus::focus_next();

        key(&mut tree, NamedKey::ArrowRight);
        key(&mut tree, NamedKey::ArrowRight);
        assert_eq!(pointed(&tree).as_deref(), Some("End"));
        assert_eq!(value.peek(), None, "moving presses nothing");
        key(&mut tree, NamedKey::ArrowRight);
        assert_eq!(
            pointed(&tree).as_deref(),
            Some("Start"),
            "past the last comes the first"
        );
        key(&mut tree, NamedKey::End);
        key(&mut tree, activation.clone());
        assert_eq!(value.peek(), Some(Align::End), "{activation:?}");
    }
}

#[test]
fn a_press_brings_the_keyboard_to_the_group_without_a_ring_which_tab_shows() {
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(signal(None::<Align>))
            .children(three())
            .build(),
    );

    tap(&mut tree, "Center");
    let held = focus::current().expect("the press brings the keyboard to the group");
    assert!(!focus::is_focus_visible(held), "a press shows no ring");

    focus::clear();
    focus::focus_next();
    let reached = focus::current().expect("Tab reaches the group");
    assert!(focus::is_focus_visible(reached), "Tab shows it");
}

#[test]
fn a_disabled_group_is_announced_disabled_and_keeps_what_it_holds() {
    let value = signal(Some(Align::Start));
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(value)
            .disabled(true)
            .children(three())
            .build(),
    );

    tap(&mut tree, "End");
    assert_eq!(value.peek(), Some(Align::Start));
    assert!(
        nodes(&tree)
            .iter()
            .filter(|node| node.role == Role::Button)
            .all(|node| !node.enabled)
    );
}

#[test]
fn a_disabled_item_is_passed_over_by_the_arrows() {
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(signal(None::<Align>))
            .children(aligns([
                item(Align::Start, "Start"),
                ToggleItemProps::props()
                    .value(Align::Center)
                    .label("Center")
                    .disabled(true)
                    .build(),
                item(Align::End, "End"),
            ]))
            .build(),
    );
    focus::focus_next();

    key(&mut tree, NamedKey::ArrowRight);
    assert_eq!(pointed(&tree).as_deref(), Some("End"));
}

#[test]
fn an_item_whose_value_is_not_the_group_s_type_is_no_member_of_it() {
    let value = signal(None::<Align>);
    let mut tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(value)
            .children(Children::new(|| {
                Ok(vec![toggle_item(
                    ToggleItemProps::props()
                        .value(1u8)
                        .label("Stranger")
                        .build(),
                )?])
            }))
            .build(),
    );

    tap(&mut tree, "Stranger");
    assert_eq!(value.peek(), None);
    assert_eq!(pressed(&tree), vec!["Stranger"], "it keeps its own state");
}

/// What an item holds is drawn in place of its words, as an icon is, the label its name: a swatch is an item holding a disc of its color.
#[test]
fn an_item_draws_what_it_holds_in_place_of_its_words() {
    let yellow = Color::rgba(1.0, 0.9, 0.2, 1.0);
    let disc = move || {
        let disc = StyledContainer::new(
            LayoutStyle::new().width(16.0).height(16.0),
            move |_| RectStyle::default().with_fill(yellow),
            vec![],
        )?;
        Ok(box_item(disc))
    };
    let tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .value(signal(None::<Align>))
            .children(aligns([
                ToggleItemProps::props()
                    .value(Align::Start)
                    .label("Yellow")
                    .children(Children::one(disc))
                    .build(),
                item(Align::Center, "Center"),
                item(Align::End, "End"),
            ]))
            .build(),
    );

    let button = option(&tree, "Yellow").rect;
    let drawn = tree.commands().iter().any(|command| {
        matches!(command, DrawCommand::Rect { rect, style }
            if style.fill.map(|fill| fill.solid_color()) == Some(yellow)
                && rect.x >= button.x && rect.x + rect.width <= button.x + button.width)
    });
    assert!(drawn, "the disc is drawn inside the Yellow item");
    assert!(
        !telar::testing::find_text(&tree, "Yellow"),
        "its words are not drawn"
    );
}

/// Set apart and distributed, a few items share the whole width rather than gathering at its start.
#[test]
fn distributed_items_spread_over_the_width() {
    let tree = mounted(
        ToggleGroupProps::props()
            .label("Align")
            .label_hidden(true)
            .value(signal(None::<Align>))
            .gap(4.0)
            .distribute(true)
            .children(aligns([
                disc_item(Align::Start, "Start"),
                disc_item(Align::Center, "Center"),
                disc_item(Align::End, "End"),
            ]))
            .build(),
    );
    let (start, end) = (option(&tree, "Start").rect, option(&tree, "End").rect);
    assert!(start.x < 60.0, "the first stands near the start: {start:?}");
    assert!(end.x + end.width > 340.0, "the last near the end: {end:?}");
}

/// An item holding a disc, drawn square as an icon is: what a row of swatches is made of.
fn disc_item(value: Align, label: &'static str) -> ToggleItemProps<Align> {
    let disc = Children::one(|| {
        let disc = StyledContainer::new(
            LayoutStyle::new().width(16.0).height(16.0),
            |_| RectStyle::default().with_fill(Color::rgba(0.2, 0.4, 0.8, 1.0)),
            vec![],
        )?;
        Ok(box_item(disc))
    });
    ToggleItemProps::props()
        .value(value)
        .label(label)
        .children(disc)
        .build()
}

fn danger_frames(tree: &ComponentList) -> usize {
    tree.commands()
        .iter()
        .filter(|command| {
            matches!(command, DrawCommand::Rect { style, .. }
                if style.border.is_some_and(|border| border.paint.solid_color() == crate::shared::error_ink()))
        })
        .count()
}

/// Inside a field with an error, every item not pressed is framed in the danger tone, as a radio not chosen is ringed in it, and the pressed one keeps its tone.
#[test]
fn an_invalid_group_frames_its_items_not_pressed_in_the_danger_tone() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let align = signal(Some(Align::Center));
    let wrong = signal(true);
    let tree = telar::testing::scoped(move || {
        let control = Children::one(move || {
            toggle_group(
                ToggleGroupProps::props()
                    .label("Align")
                    .value(align)
                    .children(three())
                    .build(),
            )
        });
        let mut props = crate::FieldProps::props().build();
        props.error = telar::Reactive::of(move || match wrong.get() {
            true => vec![String::from("Pick another alignment")],
            false => Vec::new(),
        });
        let item = crate::field(crate::FieldProps {
            children: control,
            ..props
        })
        .unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 300.0);
        ComponentList::new(item)
    });
    assert_eq!(
        danger_frames(&tree),
        2,
        "Start and End, not the pressed Center"
    );
    wrong.set(false);
    telar::relayout_if_dirty();
    assert_eq!(danger_frames(&tree), 0);
}
