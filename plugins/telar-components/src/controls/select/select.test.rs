use std::cell::RefCell;
use std::rc::Rc;

use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::focus::{Exposed, Role};
use telar::testing::{Scoped, center, key_with, named, press, release, route};
use telar::{
    AccessNode, AvailableSpace, ComponentList, Container, ControlSize, Key, LayoutItem,
    LayoutStyle, ModifiersState, NamedKey, RwSignal, Toggled, compute_layout, inspect,
    layout_signal, relayout_if_dirty, signal,
};

use crate::test_support::{drawn, fresh_layout_runtime, options};
use crate::{GroupProps, OptionProps, SelectProps, SelectTokens, group, option, select};
use telar::ShapeStyle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Size {
    Small,
    Medium,
    Large,
}

fn sizes() -> crate::Rows<Size> {
    options([
        (Size::Small, "Small"),
        (Size::Medium, "Medium"),
        (Size::Large, "Large"),
    ])
}

/// Choices of very different lengths, so a select sized from what it shows would change width with the pick.
fn uneven() -> crate::Rows<usize> {
    options(
        ["S", "Medium", "An extraordinarily long choice"]
            .into_iter()
            .enumerate(),
    )
}

fn numbered(count: u32) -> crate::Rows<u32> {
    options((0..count).map(|n| (n, format!("Row {n}"))))
}

fn regular_width() -> f32 {
    SelectTokens::default().width(ControlSize::Regular)
}

fn settle(tree: &ComponentList) {
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// `select` built from `props` with a box under it to Tab to, laid out at the top of a 400 by 300 window.
fn mounted<T: crate::RowKey>(props: SelectProps<T>) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    let tree = telar::testing::scoped(|| {
        let field = select(props).unwrap();
        let after = crate::button(crate::ButtonProps::props().label("After").build()).unwrap();
        let root = Container::new(LayoutStyle::new().flex_column(), vec![field, after]).unwrap();
        telar::backend::set_surface_size(telar::Size::new(800.0, 300.0));
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(300.0),
        )
        .unwrap();
        ComponentList::new(root)
    });
    settle(&tree);
    tree
}

fn exposed(role: Role) -> Exposed {
    telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role)
        .unwrap_or_else(|| panic!("a {role:?} is exposed"))
}

fn combobox() -> Exposed {
    exposed(Role::ComboBox)
}

fn is_open() -> bool {
    telar::focus::controls_state(combobox().id).is_some()
}

fn said() -> Option<String> {
    combobox()
        .value
        .and_then(|value| value.text().map(str::to_string))
}

fn tap(tree: &mut ComponentList, rect: telar::Rect) {
    let (x, y) = center(rect);
    route(tree, &press(x, y));
    route(tree, &release(x, y));
    settle(tree);
}

fn key(tree: &mut ComponentList, key: NamedKey) {
    route(tree, &named(key));
    settle(tree);
}

fn alt(tree: &mut ComponentList, key: NamedKey) {
    let modifiers = ModifiersState {
        is_alt: true,
        ..ModifiersState::default()
    };
    route(tree, &key_with(Key::Named(key), modifiers));
    settle(tree);
}

/// The row the cursor is on in the open list, by its place among the options.
fn cursor() -> Option<usize> {
    let at = telar::focus::active_descendant_state(combobox().id)?;
    telar::focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Option)
        .position(|exposed| exposed.id == at)
}

#[test]
fn a_select_is_a_control_tall_and_its_regular_width() {
    let _tree = mounted(
        SelectProps::<Size>::props()
            .label("Size")
            .label_hidden(true)
            .children(sizes())
            .build(),
    );
    let frame = drawn(Role::ComboBox)[0];
    assert!(frame.height >= crate::shared::control_height(ControlSize::Regular) - 0.5);
    assert!(frame.width <= regular_width());
}

#[test]
fn picking_a_choice_keeps_its_value_says_it_and_closes() {
    let value = signal(Some(Size::Small));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(sizes())
            .on_change(move |size| sink.borrow_mut().push(size))
            .build(),
    );
    assert_eq!(said().as_deref(), Some("Small"));
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    assert!(is_open());
    tap(&mut tree, drawn(Role::Option)[2]);
    assert_eq!(value.get(), Some(Size::Large));
    assert_eq!(*seen.borrow(), [Size::Large]);
    assert_eq!(said().as_deref(), Some("Large"));
    assert!(!is_open());
}

#[test]
fn nothing_chosen_shows_the_placeholder_and_says_no_value() {
    let value = signal(None::<Size>);
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(sizes())
            .build(),
    );
    assert!(telar::testing::find_text(&tree, "Select"));
    assert_eq!(combobox().value, None);
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    tap(&mut tree, drawn(Role::Option)[0]);
    assert_eq!(value.get(), Some(Size::Small));
    assert!(telar::testing::find_text(&tree, "Small"));
}

#[test]
fn a_value_no_choice_holds_shows_the_placeholder() {
    let _tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(7)))
            .children(uneven())
            .placeholder("Pick one")
            .build(),
    );
    assert!(telar::testing::find_text(&_tree, "Pick one"));
    assert_eq!(combobox().value, None);
}

#[test]
fn a_disabled_choice_is_passed_over_and_commits_nothing() {
    let value = signal(Some(Size::Small));
    let choices = markup(|rows| {
        let choice = |value, label| OptionProps::props().value(value).label(label);
        MarkupCall::call(rows, choice(Size::Small, "Small").build(), option)?;
        let medium = choice(Size::Medium, "Medium").disabled(true).build();
        MarkupCall::call(rows, medium, option)?;
        MarkupCall::call(rows, choice(Size::Large, "Large").build(), option)
    });
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(choices)
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    tap(&mut tree, drawn(Role::Option)[1]);
    assert_eq!(value.get(), Some(Size::Small), "a tap commits nothing");
    telar::focus::request(combobox().id);
    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(cursor(), Some(2), "the keyboard passes over it");
}

/// A group's heading stands among the rows of the list without being a choice: a reader hears it as the name of a group around the choices under it, counted among them alone.
#[test]
fn a_group_heading_is_no_choice_and_names_a_group_around_the_choices_under_it() {
    let value = signal(None::<Size>);
    let choices = markup(|rows| {
        let small = OptionProps::props().value(Size::Small).label("Small");
        MarkupCall::call(rows, small.build(), option)?;
        let bigger = GroupProps::props()
            .label("Bigger")
            .children(options([(Size::Medium, "Medium"), (Size::Large, "Large")]))
            .build();
        MarkupCall::call(rows, bigger, group)
    });
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(choices)
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    assert!(telar::testing::find_text(&tree, "Bigger"));
    let nodes: Vec<AccessNode> = inspect::snapshot(&tree.commands());
    let said: Vec<(&str, Option<&str>, Option<(u32, u32)>)> = nodes
        .iter()
        .filter(|node| node.role == Role::Option)
        .map(|node| {
            let group = node
                .parent
                .map(|parent| &nodes[parent])
                .filter(|parent| parent.role == Role::NamedGroup)
                .map(|group| group.name.as_str());
            let place = node
                .position
                .map(|place| (place.position.get(), place.size.unwrap().get()));
            (node.name.as_str(), group, place)
        })
        .collect();
    assert_eq!(
        said,
        [
            ("Small", None, Some((1, 1))),
            ("Medium", Some("Bigger"), Some((1, 2))),
            ("Large", Some("Bigger"), Some((2, 2)))
        ],
        "the heading is no option"
    );
    assert!(
        nodes
            .iter()
            .filter(|node| node.role == Role::Option)
            .all(|node| node.description.is_none()),
        "the heading describes no choice"
    );
    tap(&mut tree, drawn(Role::Option)[2]);
    assert_eq!(value.get(), Some(Size::Large));
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    let chosen: Vec<Option<Toggled>> = telar::focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Option)
        .map(|exposed| exposed.toggled)
        .collect();
    assert_eq!(
        chosen,
        [Some(Toggled::Off), Some(Toggled::Off), Some(Toggled::On)]
    );
}

#[test]
fn the_select_shows_the_options_written_now() {
    let written = signal(vec![(Size::Small, "Small")]);
    let choices = markup(move |rows| {
        MarkupEach::each(
            rows,
            move || written.get(),
            |(value, _): &(Size, &'static str)| *value,
            |rows, written| {
                let label = telar::Reactive::of(move || written.get().1.to_string());
                MarkupCall::call(
                    rows,
                    OptionProps::props()
                        .value(written.peek().0)
                        .label(label)
                        .build(),
                    option,
                )
            },
            0.0,
        )
    });
    let value = signal(Some(Size::Large));
    let tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(choices)
            .build(),
    );
    assert_eq!(said(), None, "no option stands for it yet");
    written.update(|written| written.push((Size::Large, "Large")));
    settle(&tree);
    assert_eq!(said().as_deref(), Some("Large"));
    written.update(|written| written.retain(|(size, _)| *size != Size::Large));
    settle(&tree);
    assert_eq!(said(), None);
    assert!(telar::testing::find_text(&tree, "Select"));
}

#[test]
fn an_option_is_searched_by_its_keywords() {
    let choices = markup(|rows| {
        let small = OptionProps::props().value(Size::Small).label("Small");
        MarkupCall::call(rows, small.build(), option)?;
        let large = OptionProps::props()
            .value(Size::Large)
            .label("Large")
            .keywords(vec![String::from("big")])
            .leading(crate::test_support::text_body("L"))
            .build();
        MarkupCall::call(rows, large, option)
    });
    let value = signal(None::<Size>);
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .search(true)
            .children(choices)
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    assert!(
        telar::testing::find_text(&tree, "L"),
        "its leading is drawn"
    );
    for c in "big".chars() {
        route(
            &mut tree,
            &key_with(Key::Char(c), ModifiersState::default()),
        );
        settle(&tree);
    }
    assert_eq!(
        drawn(Role::Option).len(),
        1,
        "only the one its keyword finds"
    );
    key(&mut tree, NamedKey::Enter);
    assert_eq!(value.get(), Some(Size::Large));
}

/// Shut, the arrows, Enter and Space open the list on the choice held, Home and End on the first and last, and a character on the first choice it starts.
#[test]
fn the_keys_of_a_shut_select_open_it_where_they_say() {
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(Size::Medium)))
            .children(sizes())
            .build(),
    );
    telar::focus::focus_next();
    for (opening, lands) in [
        (NamedKey::ArrowDown, Some(1)),
        (NamedKey::ArrowUp, Some(1)),
        (NamedKey::Enter, Some(1)),
        (NamedKey::Space, Some(1)),
        (NamedKey::Home, Some(0)),
        (NamedKey::End, Some(2)),
    ] {
        key(&mut tree, opening.clone());
        assert!(is_open(), "{opening:?} opens it");
        assert_eq!(cursor(), lands, "{opening:?}");
        key(&mut tree, NamedKey::Escape);
        assert!(!is_open());
    }
    route(
        &mut tree,
        &key_with(Key::Char('l'), ModifiersState::default()),
    );
    settle(&tree);
    assert!(is_open());
    assert_eq!(cursor(), Some(2), "a character lands on what it starts");
}

/// Open, the arrows move the cursor and choose nothing; Escape shuts it leaving the value; Enter and Alt+Up choose.
#[test]
fn the_keys_of_an_open_select_move_the_cursor_and_choose_only_when_told() {
    let value = signal(Some(Size::Small));
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(sizes())
            .build(),
    );
    telar::focus::focus_next();
    key(&mut tree, NamedKey::ArrowDown);
    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(cursor(), Some(1));
    assert_eq!(value.get(), Some(Size::Small), "moving chooses nothing");
    key(&mut tree, NamedKey::Escape);
    assert_eq!(value.get(), Some(Size::Small), "Escape leaves it");

    key(&mut tree, NamedKey::ArrowDown);
    key(&mut tree, NamedKey::End);
    alt(&mut tree, NamedKey::ArrowUp);
    assert_eq!(value.get(), Some(Size::Large), "Alt+Up chooses");
    assert!(!is_open());
}

/// The arrows walk the open list from the control that keeps the keyboard, its search field where it has one and else the select itself: that control keeps its ring and points a reader at the row the cursor is on, and that row wears the cursor's highlight rather than a ring of its own.
#[test]
fn the_control_keeping_the_keyboard_keeps_the_ring_while_the_arrows_walk_the_rows() {
    for (searched, role) in [(true, Role::TextInput), (false, Role::ComboBox)] {
        let mut tree = mounted(
            SelectProps::props()
                .label("Size")
                .label_hidden(true)
                .value(signal(None::<Size>))
                .search(searched)
                .children(sizes())
                .build(),
        );
        telar::focus::focus_next();
        key(&mut tree, NamedKey::ArrowDown);
        key(&mut tree, NamedKey::ArrowDown);
        key(&mut tree, NamedKey::ArrowDown);
        crate::test_support::assert_walked_from_beside(&tree, role, Role::Option, "Medium");
    }
}

/// Opened by a press, a searched select rings none of its rows, the one the cursor starts on included.
#[test]
fn a_searched_select_opened_by_a_press_rings_no_row() {
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(Size::Small)))
            .search(true)
            .children(sizes())
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    assert!(is_open());
    assert_eq!(
        crate::test_support::ringed_rows(&tree, Role::Option),
        Vec::<String>::new()
    );
}

/// The keys the select keeps from a host now, as a document is told them.
fn kept(tree: &ComponentList) -> telar::ConsumedKeys {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::PushElement { element }
                if element.semantics.role == Role::ComboBox =>
            {
                element
                    .semantics
                    .focusable
                    .as_ref()
                    .map(|keys| keys.consumes)
            }
            _ => None,
        })
        .expect("the select is a control a document can focus")
}

/// Alt+Down opens a shut select, as the select-only combobox pattern has it, and the shut select keeps that chord from a host and not Alt+Up; Alt with Home, Ctrl with Down, and Alt+Down on an open list are not taken. Open, it keeps Alt+Up, the arrows, Escape and Tab, which it answers while its list holds the reach.
#[test]
fn alt_with_down_opens_a_shut_select_and_is_the_only_alt_chord_it_keeps_while_shut() {
    let document = telar::testing::on_a_document();
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(Size::Small)))
            .children(sizes())
            .build(),
    );
    telar::focus::focus_next();
    let (down, up, home) = (
        Key::Named(NamedKey::ArrowDown),
        Key::Named(NamedKey::ArrowUp),
        Key::Named(NamedKey::Home),
    );
    let held = |alt, ctrl| ModifiersState {
        is_alt: alt,
        is_ctrl: ctrl,
        ..ModifiersState::default()
    };

    let shut = kept(&tree);
    assert!(telar::consumes(
        shut,
        &telar::KeyPress::typed(down.clone()).with_modifiers(held(true, false)),
        telar::keyboard_convention()
    ));
    assert!(!telar::consumes(
        shut,
        &telar::KeyPress::typed(up.clone()).with_modifiers(held(true, false)),
        telar::keyboard_convention()
    ));
    assert!(!telar::consumes(
        shut,
        &telar::KeyPress::typed(home.clone()).with_modifiers(held(true, false)),
        telar::keyboard_convention()
    ));
    assert!(!telar::consumes(
        shut,
        &telar::KeyPress::typed(down.clone()).with_modifiers(held(false, true)),
        telar::keyboard_convention()
    ));
    for (key, modifiers) in [(&home, held(true, false)), (&down, held(false, true))] {
        route(&mut tree, &key_with(key.clone(), modifiers));
        settle(&tree);
        assert!(!is_open(), "{key:?} with {modifiers:?} leaves it shut");
    }

    alt(&mut tree, NamedKey::ArrowDown);
    assert!(is_open(), "Alt+Down opens it");
    assert_eq!(cursor(), Some(0), "on the choice held");
    let open = kept(&tree);
    assert!(
        telar::consumes(
            open,
            &telar::KeyPress::typed(up.clone()).with_modifiers(held(true, false)),
            telar::keyboard_convention()
        ),
        "the open select keeps from a host the Alt+Up that chooses the row, though its list holds the reach"
    );
    for key in [
        &down,
        &up,
        &home,
        &Key::Named(NamedKey::Escape),
        &Key::Named(NamedKey::Tab),
    ] {
        assert!(
            telar::consumes(
                open,
                &telar::KeyPress::typed(key.clone()),
                telar::keyboard_convention()
            ),
            "{key:?}"
        );
    }
    assert!(!telar::consumes(
        open,
        &telar::KeyPress::typed(down.clone()).with_modifiers(held(true, false)),
        telar::keyboard_convention()
    ));
    alt(&mut tree, NamedKey::ArrowDown);
    assert_eq!(cursor(), Some(0), "Alt+Down on an open list moves nothing");
    drop(document);
}

/// Tab on an open select chooses the row under the cursor and takes the keyboard on, as a field keeps what was typed when it is left.
#[test]
fn tab_chooses_the_row_under_the_cursor_and_moves_on() {
    let value = signal(Some(Size::Small));
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(sizes())
            .build(),
    );
    telar::focus::focus_next();
    let select = combobox().id;
    key(&mut tree, NamedKey::ArrowDown);
    key(&mut tree, NamedKey::ArrowDown);
    key(&mut tree, NamedKey::Tab);
    assert_eq!(value.get(), Some(Size::Medium));
    assert!(!is_open());
    assert_ne!(
        telar::focus::current(),
        Some(select),
        "the keyboard moved on"
    );
    assert!(telar::focus::current().is_some());
}

/// A tap anywhere on the frame opens the list, the caret beside the choice and the padding included.
#[test]
fn a_tap_on_the_frame_outside_the_choice_opens_the_list() {
    let mut tree = mounted(
        SelectProps::<Size>::props()
            .label("Size")
            .label_hidden(true)
            .children(sizes())
            .build(),
    );
    let frame = drawn(Role::ComboBox)[0];
    let rects = drawn_rects(&tree);
    let outer = rects
        .iter()
        .find(|rect| rect.width > frame.width && rect.contains(frame.x + 1.0, frame.y + 1.0))
        .copied()
        .expect("a frame is drawn round the choice");
    let (x, y) = (outer.x + outer.width - 4.0, outer.y + outer.height / 2.0);
    route(&mut tree, &press(x as f64, y as f64));
    route(&mut tree, &release(x as f64, y as f64));
    settle(&tree);
    assert!(is_open());
}

#[test]
fn a_disabled_select_says_so_and_does_not_open() {
    let mut tree = mounted(
        SelectProps::<Size>::props()
            .label("Size")
            .label_hidden(true)
            .children(sizes())
            .disabled(true)
            .build(),
    );
    assert!(!combobox().enabled);
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    assert!(!is_open());
}

/// The rects drawn, in draw order.
fn drawn_rects(tree: &ComponentList) -> Vec<telar::Rect> {
    tree.commands()
        .iter()
        .filter_map(|c| match c {
            telar::DrawCommand::Rect { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect()
}

/// `item` as a call placing it with `place` leaves it.
fn placed(
    item: Box<dyn LayoutItem>,
    place: impl Fn(LayoutStyle) -> LayoutStyle + 'static,
) -> Box<dyn LayoutItem> {
    telar::place_item(item.layout_node(), place).unwrap();
    item
}

/// A select in a row narrower than its width narrows to the row, and stays the row's width whatever it shows.
#[test]
fn a_select_narrowed_by_its_row_keeps_the_row_s_width_after_a_longer_pick() {
    fresh_layout_runtime();
    assert!(regular_width() > 136.0);
    let value = signal(Some(0usize));
    let item = select(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(uneven())
            .build(),
    )
    .unwrap();
    let field_rect = layout_signal(item.layout_node()).unwrap();
    let row = telar::new_container(
        LayoutStyle::new()
            .flex_row()
            .align(telar::AlignItems::START)
            .width(136.0),
        &[item.layout_node()],
    )
    .unwrap();
    let mut tree = ComponentList::new(item);
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        row,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    settle(&tree);
    assert_eq!(field_rect.get().width, 136.0, "before the pick");

    tap(&mut tree, drawn(Role::ComboBox)[0]);
    tap(&mut tree, drawn(Role::Option)[2]);
    assert_eq!(value.get(), Some(2), "the long choice was picked");
    assert_eq!(field_rect.get().width, 136.0, "after the pick");
}

/// What a select placed to grow shows plays no part in its share of the row, so two of them split it evenly.
#[test]
fn selects_placed_to_grow_share_a_row_evenly_whatever_they_show() {
    fresh_layout_runtime();
    let grown = |held: usize| {
        placed(
            select(
                SelectProps::props()
                    .label("Size")
                    .label_hidden(true)
                    .value(signal(Some(held)))
                    .children(uneven())
                    .build(),
            )
            .unwrap(),
            |style| style.grow(1.0),
        )
    };
    let (short, long) = (grown(0), grown(2));
    let (short_rect, long_rect) = (
        layout_signal(short.layout_node()).unwrap(),
        layout_signal(long.layout_node()).unwrap(),
    );
    telar::new_container(
        LayoutStyle::new().flex_row().width(400.0),
        &[short.layout_node(), long.layout_node()],
    )
    .and_then(|row| {
        compute_layout(
            row,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
    })
    .unwrap();

    assert_eq!(short_rect.get().width, 200.0);
    assert_eq!(long_rect.get().width, 200.0);
}

/// A call placing a select wider than its width widens its frame with it.
#[test]
fn a_select_placed_across_a_row_widens_its_frame() {
    fresh_layout_runtime();
    assert!(regular_width() < 300.0);
    let item = placed(
        select(
            SelectProps::<Size>::props()
                .label("Size")
                .label_hidden(true)
                .children(sizes())
                .build(),
        )
        .unwrap(),
        |style| style.width(telar::SizeDimension::Percent(1.0)),
    );
    let field_rect = layout_signal(item.layout_node()).unwrap();
    let row = telar::new_container(
        LayoutStyle::new().flex_row().width(300.0),
        &[item.layout_node()],
    )
    .unwrap();
    let tree = ComponentList::new(item);
    telar::backend::set_surface_size(telar::Size::new(300.0, 120.0));
    compute_layout(
        row,
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(120.0),
    )
    .unwrap();
    settle(&tree);

    assert_eq!(field_rect.get().width, 300.0);
}

/// A row that sizes to its content has no width to offer, so there a select takes the width its tokens name, whatever it shows.
#[test]
fn a_select_in_a_content_sized_row_takes_its_width_whatever_it_shows() {
    fresh_layout_runtime();
    let item = select(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(2usize)))
            .children(uneven())
            .build(),
    )
    .unwrap();
    let field_rect = layout_signal(item.layout_node()).unwrap();
    let hugging =
        telar::new_container(LayoutStyle::new().flex_row(), &[item.layout_node()]).unwrap();
    let row = telar::new_container(
        LayoutStyle::new()
            .flex_row()
            .align(telar::AlignItems::CENTER)
            .width(600.0),
        &[hugging],
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        row,
        AvailableSpace::Definite(600.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();

    assert_eq!(field_rect.get().width, regular_width());
}

/// A list longer than the window is cut to the room it has and scrolls, with the keyboard's cursor kept in view.
#[test]
fn a_tall_list_is_capped_to_the_window_and_follows_the_keyboard() {
    let value = signal(Some(0u32));
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(numbered(25))
            .build(),
    );
    telar::focus::focus_next();
    key(&mut tree, NamedKey::ArrowDown);

    let list = drawn(Role::ListBox)[0];
    assert!(
        list.y + list.height <= 300.0,
        "the list stays inside the window: {list:?}"
    );
    key(&mut tree, NamedKey::End);
    let rows = drawn(Role::Option);
    let last = *rows.last().expect("rows are drawn");
    assert!(
        last.y + last.height <= list.y + list.height + 0.5,
        "the last row was scrolled into view: {last:?} in {list:?}"
    );
    key(&mut tree, NamedKey::Enter);
    assert_eq!(value.get(), Some(24));
}

#[derive(Clone)]
struct Themed {
    inputs: Option<crate::TextInputTokens>,
    lists: Option<crate::ListTokens>,
}

impl telar::ThemeTokens for Themed {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(inputs) = self.inputs.clone() {
            extensions.insert(inputs);
        }
        if let Some(lists) = self.lists {
            extensions.insert(lists);
        }
    }
}

/// A select's frame is a text input's: shaped by the text input tokens, and amended by its caller.
#[test]
fn the_frame_is_a_text_input_s_and_amended_by_its_caller() {
    use telar::{BorderRadius, Color, Paint};

    fresh_layout_runtime();
    telar::set_theme(Themed {
        inputs: Some(crate::TextInputTokens {
            radius: Some(3.0),
            border_width: Some(2.5),
            ..crate::TextInputTokens::default()
        }),
        lists: None,
    });
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let item = select(
        SelectProps::<Size>::props()
            .label("Size")
            .label_hidden(true)
            .children(sizes())
            .style(move |s: telar::RectStyle, _: telar::Rect| s.with_fill(red))
            .build(),
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        item.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let tree = ComponentList::new(item);
    let frame = crate::test_support::first_painted(&tree);
    assert_eq!(frame.radius, BorderRadius::all(3.0));
    assert_eq!(frame.border.map(|border| border.widths), Some([2.5; 4]));
    assert_eq!(
        frame.fill,
        Some(Paint::Solid(red)),
        "the caller's fill wins"
    );
}

/// Every list's rows stand at one height, which the theme's list tokens move for all of them, and the chosen one wears the theme's own selection wash, as a menu's would.
#[test]
fn the_rows_take_the_list_tokens_height_and_the_chosen_one_the_themes_selection_wash() {
    use telar::Paint;

    fresh_layout_runtime();
    telar::set_theme(Themed {
        inputs: None,
        lists: Some(crate::ListTokens {
            row_height: Some(40.0),
            ..crate::ListTokens::default()
        }),
    });
    let item = select(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(Size::Medium)))
            .children(sizes())
            .build(),
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        item.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(item);
    settle(&tree);
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    let options = drawn(Role::Option);
    assert_eq!(options.len(), 3);
    assert!(options.iter().all(|row| row.height == 40.0), "{options:?}");
    let chosen = crate::test_support::drawn_at(&tree, options[1]);
    assert_eq!(
        chosen.and_then(|row| row.fill),
        Some(Paint::Solid(crate::shared::held_wash()))
    );
    assert_eq!(
        crate::test_support::drawn_at(&tree, options[2]),
        None,
        "a row neither chosen nor under the cursor paints nothing"
    );
}

/// The rows of the open list drawn with a wash, by their place among those on screen.
fn washed(tree: &ComponentList) -> Vec<usize> {
    drawn(Role::Option)
        .into_iter()
        .enumerate()
        .filter(|(_, row)| {
            crate::test_support::drawn_at(tree, *row).is_some_and(|drawn| drawn.fill.is_some())
        })
        .map(|(place, _)| place)
        .collect()
}

/// The list marks the row Enter would pick and no other: the mouse takes the mark with it, an arrow takes it on from there though the mouse still rests on the row it left, and a finger, which points at nothing, leaves it.
#[test]
fn one_row_of_the_open_list_is_marked_whichever_moved_last() {
    let value: RwSignal<Option<Size>> = signal(None);
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(value)
            .children(sizes())
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    let rows = drawn(Role::Option);
    let (x, y) = center(rows[2]);
    route(&mut tree, &telar::testing::moved(x, y));
    settle(&tree);
    assert_eq!((cursor(), washed(&tree)), (Some(2), vec![2]));

    key(&mut tree, NamedKey::ArrowUp);
    assert_eq!((cursor(), washed(&tree)), (Some(1), vec![1]));

    route(&mut tree, &telar::testing::moved(x + 1.0, y));
    settle(&tree);
    assert_eq!(
        (cursor(), washed(&tree)),
        (Some(2), vec![2]),
        "the mouse moving within the row it rests on takes it back"
    );

    let (x, y) = center(rows[0]);
    route(&mut tree, &telar::testing::finger_press(x, y));
    route(&mut tree, &telar::testing::finger_moved(x + 2.0, y));
    settle(&tree);
    assert_eq!(cursor(), Some(2), "a finger points at nothing");
}

/// A list scrolled under a mouse that stays still, which a browser reports as a move to where it already was, keeps its cursor.
#[test]
fn a_list_scrolled_under_a_still_mouse_keeps_its_cursor() {
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(None::<u32>))
            .children(numbered(25))
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    let (x, y) = center(drawn(Role::Option)[2]);
    route(&mut tree, &telar::testing::moved(x, y));
    settle(&tree);
    let pointed = telar::focus::active_descendant_state(combobox().id);
    assert!(pointed.is_some());
    route(
        &mut tree,
        &telar::Event::Scrolled {
            x,
            y,
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: -40.0 },
            delivery: telar::Delivery::Direct,
        },
    );
    settle(&tree);
    route(&mut tree, &telar::testing::moved(x, y));
    settle(&tree);
    assert_eq!(
        telar::focus::active_descendant_state(combobox().id),
        pointed
    );
}

/// A select given a tone tints the washes of its rows with it.
#[test]
fn a_tone_tints_the_chosen_rows_wash() {
    use telar::Paint;

    fresh_layout_runtime();
    let item = select(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(Size::Medium)))
            .children(sizes())
            .tone(telar::Tone::Accent)
            .build(),
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        item.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(item);
    settle(&tree);
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    let chosen = crate::test_support::drawn_at(&tree, drawn(Role::Option)[1]);
    assert_eq!(
        chosen.and_then(|row| row.fill),
        Some(Paint::Solid(
            crate::shared::accent().with_alpha(crate::shared::held_wash().a)
        ))
    );
}

/// The pointer resting on the end of a list too long for its panel scrolls it that way, a chevron there saying there is more, until it reaches the end; moving off stops it.
#[test]
fn the_pointer_resting_on_the_end_of_a_long_list_scrolls_it() {
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(0u32)))
            .children(numbered(25))
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    let list = drawn(Role::ListBox)[0];
    let first = drawn(Role::Option)[0];
    let (x, bottom) = (list.x + list.width / 2.0, list.y + list.height - 2.0);
    route(&mut tree, &telar::testing::moved(x, bottom));
    for _ in 0..10 {
        telar::testing::advance_clock(std::time::Duration::from_millis(20));
        telar::backend::fire_timers();
    }
    settle(&tree);
    let scrolled = drawn(Role::Option)[0];
    assert!(
        scrolled.y < first.y,
        "it scrolled down: {first:?} to {scrolled:?}"
    );

    route(
        &mut tree,
        &telar::testing::moved(x, list.y + list.height / 2.0),
    );
    let resting = drawn(Role::Option)[0];
    for _ in 0..10 {
        telar::testing::advance_clock(std::time::Duration::from_millis(20));
        telar::backend::fire_timers();
    }
    settle(&tree);
    assert_eq!(drawn(Role::Option)[0], resting, "moving off stopped it");
}

/// A list put away while the pointer rests on its end leaves nothing scrolling it behind.
#[test]
fn a_list_closed_with_the_pointer_on_its_end_scrolls_no_further() {
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(0u32)))
            .children(numbered(200))
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    let list = drawn(Role::ListBox)[0];
    let (x, bottom) = (list.x + list.width / 2.0, list.y + list.height - 2.0);
    route(&mut tree, &telar::testing::moved(x, bottom));
    telar::testing::advance_time(std::time::Duration::from_millis(20));
    settle(&tree);
    assert!(telar::backend::next_timer_due().is_some(), "it scrolls");

    key(&mut tree, NamedKey::Escape);
    telar::testing::settle_motion();
    settle(&tree);
    assert!(!is_open());
    assert_eq!(telar::backend::next_timer_due(), None);
}

/// A press away closes the list as the button goes down, as a menu's does, without waiting for the release.
#[test]
fn a_press_away_closes_the_list_as_it_goes_down() {
    let mut tree = mounted(
        SelectProps::<Size>::props()
            .label("Size")
            .label_hidden(true)
            .children(sizes())
            .build(),
    );
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    assert!(is_open());
    route(&mut tree, &press(390.0, 290.0));
    settle(&tree);
    assert!(!is_open(), "shut before the release");
    route(&mut tree, &release(390.0, 290.0));
}

/// A hidden caption is not drawn and is still the name a reader calls the select by.
#[test]
fn a_hidden_caption_is_heard_and_not_drawn() {
    fresh_layout_runtime();
    let widget = select(
        SelectProps::<i32>::props()
            .children(options([(0, "Fill")]))
            .label("Blend mode")
            .label_hidden(true)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(widget.layout_node(), 300.0, 100.0);
    let tree = ComponentList::new(widget);
    assert!(!crate::test_support::find_text(
        &tree.commands(),
        "Blend mode"
    ));
    let heard = telar::inspect::snapshot(&tree.commands());
    assert!(
        heard
            .iter()
            .any(|node| node.role == telar::Role::ComboBox && node.name == "Blend mode"),
        "{heard:?}"
    );
}

/// What a reader calls each select laid out in a column, in order.
fn names_of_selects(build: impl FnOnce() -> Vec<Box<dyn LayoutItem>>) -> Vec<String> {
    fresh_layout_runtime();
    let root = Container::new(LayoutStyle::new().flex_column(), build()).unwrap();
    telar::testing::lay_out(root.layout_node(), 400.0, 300.0);
    let tree = ComponentList::new(root);
    settle(&tree);
    inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::ComboBox)
        .map(|node| node.name)
        .collect()
}

/// A select is called by its label, drawn or hidden, and never by its placeholder or by a box the application named around it.
#[test]
fn a_select_is_called_by_its_label_whatever_box_is_around_it() {
    use telar::Accessible;
    let wrapped = |select: Box<dyn LayoutItem>| -> Box<dyn LayoutItem> {
        Box::new(
            Container::new(LayoutStyle::new(), vec![select])
                .unwrap()
                .a11y_label(|| "Options"),
        )
    };
    let labeled = |hidden: bool| {
        select(
            SelectProps::props()
                .label("Kind")
                .label_hidden(hidden)
                .children(sizes())
                .build(),
        )
        .unwrap()
    };
    assert_eq!(
        names_of_selects(|| vec![labeled(false), wrapped(labeled(true))]),
        ["Kind", "Kind"]
    );
}

/// The size `text` is drawn at, wherever it is first drawn.
fn font_size_of(tree: &ComponentList, text: &str) -> Option<f32> {
    tree.commands().iter().find_map(|command| match command {
        telar::DrawCommand::Text {
            text: drawn, style, ..
        } if drawn.as_ref() == text => Some(style.font_size),
        _ => None,
    })
}

/// The list a select opens is drawn apart from it yet inherits from where it is declared, so a small select's choices are drawn at the select's size once, as its own text is, and not at that size twice.
#[test]
fn a_small_select_s_choices_are_drawn_at_its_size_once() {
    let mut tree = mounted(
        SelectProps::props()
            .label("Size")
            .label_hidden(true)
            .value(signal(Some(Size::Small)))
            .size(ControlSize::Small)
            .children(sizes())
            .build(),
    );
    let shown = font_size_of(&tree, "Small").expect("the select shows its choice");
    tap(&mut tree, drawn(Role::ComboBox)[0]);
    assert!(is_open());
    let listed = font_size_of(&tree, "Large").expect("the list shows every choice");
    assert_eq!(listed, shown);
    assert_eq!(
        listed,
        telar::Inherited::initial().text_style().font_size * ControlSize::Small.text_scale()
    );
}

/// What stands where a search finds nothing has no place on a select that is not searched, so it is refused there.
#[test]
fn an_empty_state_on_a_select_without_search_is_refused() {
    fresh_layout_runtime();
    let refused = telar::testing::scoped(|| {
        select(
            SelectProps::<Size>::props()
                .label("Size")
                .children(sizes())
                .empty(crate::EmptyContent::new(|| {
                    crate::EmptyStateProps::props()
                        .title("No size by that name")
                        .build()
                }))
                .build(),
        )
        .err()
        .map(|refused| refused.to_string())
    });
    let refused = refused
        .clone()
        .expect("an empty state without search is refused");
    assert!(refused.contains("goes with `search`"), "{refused}");
}

#[test]
fn a_mouse_held_down_on_a_select_chooses_the_option_it_is_let_go_over() {
    let value = signal(Some(Size::Small));
    let mut tree = mounted(
        SelectProps::<Size>::props()
            .label("Size")
            .value(value)
            .children(sizes())
            .build(),
    );
    let (x, y) = center(telar::visible_rect(combobox().node).unwrap());
    route(&mut tree, &press(x, y));
    settle(&tree);
    assert!(is_open(), "it opens as the button goes down");
    let (x, y) = telar::focus::exposed()
        .into_iter()
        .rfind(|exposed| exposed.role == Role::Option)
        .and_then(|last| telar::visible_rect(last.node))
        .map(center)
        .expect("the list shows its options");
    telar::testing::advance_time(std::time::Duration::from_millis(400));
    route(&mut tree, &telar::testing::moved(x, y));
    route(&mut tree, &release(x, y));
    settle(&tree);
    assert_eq!(value.get(), Some(Size::Large));
    assert!(!is_open());
}

#[test]
fn a_choice_wider_than_the_control_ends_in_an_ellipsis() {
    const LONG: &str = "A choice that says far more than a control of the regular width can draw";
    let tree = mounted(
        SelectProps::props()
            .value(signal(Some(1)))
            .label("Size")
            .label_hidden(true)
            .children(options([(1, LONG.to_string())]))
            .build(),
    );
    assert!(crate::test_support::cut_with_an_ellipsis(
        &tree.commands(),
        LONG,
        regular_width()
    ));
}
