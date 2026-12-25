use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{center, named, press, release};
use telar::{
    AccessNode, BorderRadius, Children, ComponentList, ConsumedKeys, ControlSize, LayoutItem,
    NamedKey, Reactive, RectStyle, Role, RwSignal, Toggled, signal,
};

use crate::{RadioGroupProps, RadioProps, RadioTokens, radio, radio_group};

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

/// A radio for each of the three sizes, standing for its place among them, the one at `disabled` unavailable.
fn sizes(disabled: Option<usize>) -> Children {
    Children::new(move || {
        SIZES
            .iter()
            .enumerate()
            .map(|(at, name)| {
                radio(
                    RadioProps::props()
                        .value(at)
                        .label(*name)
                        .disabled(disabled == Some(at))
                        .build(),
                )
            })
            .collect()
    })
}

/// The three sizes choosing into `selected` and reporting each choice to `seen`, laid out.
fn group(selected: RwSignal<Option<usize>>, seen: &Rc<RefCell<Vec<usize>>>) -> ComponentList {
    group_with(selected, seen, None)
}

fn group_with(
    selected: RwSignal<Option<usize>>,
    seen: &Rc<RefCell<Vec<usize>>>,
    disabled: Option<usize>,
) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let sink = seen.clone();
    let item = radio_group(
        RadioGroupProps::props()
            .label("Size")
            .value(selected)
            .on_change(move |at| sink.borrow_mut().push(at))
            .children(sizes(disabled))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 300.0, 200.0);
    ComponentList::new(item)
}

fn read(tree: &ComponentList) -> Vec<AccessNode> {
    telar::relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
}

fn radio_named<'a>(nodes: &'a [AccessNode], name: &str) -> &'a AccessNode {
    nodes
        .iter()
        .find(|node| node.role == Role::Radio && node.name == name)
        .unwrap_or_else(|| panic!("a radio named {name}: {nodes:?}"))
}

fn the_group(nodes: &[AccessNode]) -> &AccessNode {
    nodes
        .iter()
        .find(|node| node.role == Role::RadioGroup)
        .unwrap_or_else(|| panic!("a radio group: {nodes:?}"))
}

/// The name of the radio holding focus.
fn focused(tree: &ComponentList) -> Option<String> {
    read(tree)
        .into_iter()
        .find(|node| node.role == Role::Radio && node.focused)
        .map(|node| node.name)
}

fn key(tree: &mut ComponentList, key: NamedKey) {
    tree.on_event(&named(key));
}

fn tap(tree: &mut ComponentList, name: &str) {
    let (x, y) = center(radio_named(&read(tree), name).rect);
    tree.on_event(&press(x, y));
    tree.on_event(&release(x, y));
}

#[test]
fn the_group_is_a_named_radio_group_holding_its_radios() {
    let tree = group(signal(Some(1)), &Rc::default());
    let nodes = read(&tree);
    let set = nodes
        .iter()
        .position(|node| node.role == Role::RadioGroup && node.name == "Size")
        .unwrap_or_else(|| panic!("a radio group named Size: {nodes:?}"));
    for name in SIZES {
        assert_eq!(radio_named(&nodes, name).parent, Some(set), "{name}");
    }
    assert_eq!(radio_named(&nodes, "Medium").toggled, Some(Toggled::On));
    assert_eq!(radio_named(&nodes, "Small").toggled, Some(Toggled::Off));
}

#[test]
fn a_tap_chooses_the_radio_and_reports_it() {
    let selected = signal(None);
    let seen = Rc::default();
    let mut tree = group(selected, &seen);
    tap(&mut tree, "Large");
    assert_eq!(selected.get(), Some(2));
    assert_eq!(*seen.borrow(), vec![2]);
}

#[test]
fn a_tap_on_the_chosen_radio_keeps_it_chosen_and_reports_nothing() {
    let selected = signal(Some(2));
    let seen = Rc::default();
    let mut tree = group(selected, &seen);
    tap(&mut tree, "Large");
    assert_eq!(selected.get(), Some(2));
    assert!(seen.borrow().is_empty());
}

#[test]
fn tab_enters_the_group_once_on_the_chosen_radio_and_leaves_it_on_the_next_press() {
    let tree = group(signal(Some(1)), &Rc::default());
    telar::focus::focus_next();
    assert_eq!(focused(&tree).as_deref(), Some("Medium"));
    let stops = telar::focus::tab_order()
        .into_iter()
        .filter(|stop| stop.role == Role::Radio)
        .count();
    assert_eq!(stops, 1, "the other radios are no stops");
    telar::focus::clear();
}

#[test]
fn with_nothing_chosen_tab_lands_on_the_first_radio() {
    let tree = group(signal(None), &Rc::default());
    telar::focus::focus_next();
    assert_eq!(focused(&tree).as_deref(), Some("Small"));
    telar::focus::clear();
}

#[test]
fn the_arrows_check_and_focus_the_next_radio() {
    let selected = signal(Some(0));
    let seen = Rc::default();
    let mut tree = group(selected, &seen);
    telar::focus::focus_next();

    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(selected.get(), Some(1));
    assert_eq!(focused(&tree).as_deref(), Some("Medium"));
    key(&mut tree, NamedKey::ArrowRight);
    assert_eq!(focused(&tree).as_deref(), Some("Large"));
    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(
        (selected.get(), focused(&tree).as_deref()),
        (Some(0), Some("Small")),
        "past the last radio comes the first"
    );
    key(&mut tree, NamedKey::ArrowUp);
    assert_eq!(focused(&tree).as_deref(), Some("Large"));
    key(&mut tree, NamedKey::Home);
    assert_eq!(focused(&tree).as_deref(), Some("Small"));
    assert_eq!(*seen.borrow(), vec![1, 2, 0, 2, 0]);
    telar::focus::clear();
}

#[test]
fn the_arrows_pass_over_a_disabled_radio() {
    let selected = signal(Some(0));
    let mut tree = group_with(selected, &Rc::default(), Some(1));
    telar::focus::focus_next();
    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(
        (selected.get(), focused(&tree).as_deref()),
        (Some(2), Some("Large"))
    );
    assert!(!radio_named(&read(&tree), "Medium").enabled);
    telar::focus::clear();
}

/// In a right-to-left surface the arrow pointing the way the text runs, Left, moves on to the next radio.
#[test]
fn left_moves_on_in_a_right_to_left_surface() {
    let selected = signal(Some(0));
    let mut tree = group(selected, &Rc::default());
    telar::set_direction(telar::Direction::Rtl);
    telar::focus::focus_next();
    key(&mut tree, NamedKey::ArrowLeft);
    telar::set_direction(telar::Direction::Ltr);
    assert_eq!(selected.get(), Some(1));
    telar::focus::clear();
}

#[test]
fn every_radio_keeps_both_arrows_the_edges_and_its_activation_keys() {
    let keys =
        crate::test_support::declared_keys(Role::Radio, || group(signal(None), &Rc::default()));
    assert_eq!(
        keys,
        vec![ConsumedKeys::ARROWS | ConsumedKeys::EDGES | ConsumedKeys::ACTIVATION; 3],
    );
}

/// A radio outside any group keeps its own state: chosen once pressed, and still chosen when pressed again.
#[test]
fn a_radio_standing_alone_is_chosen_once_pressed() {
    crate::test_support::fresh_layout_runtime();
    let item = radio(RadioProps::props().value(()).label("Remember me").build()).unwrap();
    telar::testing::lay_out(item.layout_node(), 300.0, 100.0);
    let mut tree = ComponentList::new(item);
    assert_eq!(
        radio_named(&read(&tree), "Remember me").toggled,
        Some(Toggled::Off)
    );
    tap(&mut tree, "Remember me");
    tap(&mut tree, "Remember me");
    assert_eq!(
        radio_named(&read(&tree), "Remember me").toggled,
        Some(Toggled::On)
    );
}

fn in_field(field_props: crate::FieldProps, selected: RwSignal<Option<usize>>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let control = Children::one(move || {
        radio_group(
            RadioGroupProps::props()
                .label("Size")
                .value(selected)
                .children(sizes(None))
                .build(),
        )
    });
    let item = crate::field(crate::FieldProps {
        children: control,
        ..field_props
    })
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 300.0);
    ComponentList::new(item)
}

/// Inside a field, the group is described by its description and error after saying it is required, announced invalid, and each radio not chosen is ringed in the danger tone.
#[test]
fn a_group_in_a_field_is_described_invalid_required_and_ringed_in_danger() {
    let mut props = crate::FieldProps::props()
        .description("Pick the size to print")
        .required(true)
        .build();
    props.error = Reactive::constant(vec![String::from("Choose a size")]);
    let tree = in_field(props, signal(None));
    let nodes = read(&tree);
    let heard = the_group(&nodes);
    assert!(heard.invalid);
    let description = heard.description.clone().unwrap_or_default();
    assert!(description.starts_with("Required"), "{description}");
    assert!(
        description.contains("Pick the size to print"),
        "{description}"
    );
    assert!(description.contains("Choose a size"), "{description}");
    let danger = tree
        .commands()
        .iter()
        .filter(|command| {
            matches!(command, telar::DrawCommand::Rect { style, .. }
                if style.border.is_some_and(|border| border.paint.solid_color() == crate::shared::error_ink()))
        })
        .count();
    assert_eq!(danger, 3, "every ring is drawn in the danger tone");
}

/// Inside a field whose error asks for a choice, choosing a radio leaves the group valid, described by the field's description alone, and no ring in the danger tone.
#[test]
fn choosing_a_radio_settles_a_field_that_asks_for_a_choice() {
    let selected = signal(None);
    let mut props = crate::FieldProps::props()
        .description("Pick the size to print")
        .build();
    props.error = Reactive::of(move || match selected.get() {
        Some(_) => Vec::new(),
        None => vec![String::from("Choose a size")],
    });
    let mut tree = in_field(props, selected);
    assert!(the_group(&read(&tree)).invalid);

    tap(&mut tree, "Medium");
    let nodes = read(&tree);
    let heard = the_group(&nodes);
    assert!(!heard.invalid);
    assert_eq!(heard.description.as_deref(), Some("Pick the size to print"));
    let danger = tree.commands().iter().any(|command| {
        matches!(command, telar::DrawCommand::Rect { style, .. }
            if style.border.is_some_and(|border| border.paint.solid_color() == crate::shared::error_ink()))
    });
    assert!(!danger, "no ring is drawn in the danger tone");
}

/// A radio's own description is drawn under its label and heard first, then what the card around it says.
#[test]
fn a_radio_is_described_by_its_own_description_then_its_card_s() {
    crate::test_support::fresh_layout_runtime();
    let control = Children::one(|| {
        radio(
            RadioProps::props()
                .value(())
                .label("PDF")
                .description("Fonts embedded")
                .build(),
        )
    });
    let item = crate::control_card(
        crate::ControlCardProps::props()
            .description("Pages, ready to print")
            .children(control)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    let tree = ComponentList::new(item);
    assert!(crate::test_support::find_text(
        &tree.commands(),
        "Fonts embedded"
    ));
    assert_eq!(
        radio_named(&read(&tree), "PDF").description.as_deref(),
        Some("Fonts embedded Pages, ready to print")
    );
}

#[test]
fn a_group_in_a_disabled_field_group_disables_every_radio() {
    crate::test_support::fresh_layout_runtime();
    let control = Children::one(move || {
        radio_group(
            RadioGroupProps::<usize>::props()
                .label("Size")
                .children(sizes(None))
                .build(),
        )
    });
    let item = crate::field_group(
        crate::FieldGroupProps::props()
            .label("Print")
            .disabled(true)
            .children(control)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 300.0);
    let tree = ComponentList::new(item);
    for name in SIZES {
        assert!(!radio_named(&read(&tree), name).enabled, "{name}");
    }
}

#[derive(Clone, Default)]
struct Plain {
    radios: Option<RadioTokens>,
}

impl telar::ThemeTokens for Plain {
    fn border_width_strong(&self) -> f32 {
        2.5
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(radios) = &self.radios {
            extensions.insert(radios.clone());
        }
    }
}

/// The ring and the dot of one radio [`chosen`] at `size`, in paint order.
fn ring_and_dot(
    size: ControlSize,
    style: Option<telar::Handler<fn(telar::RectStyle, telar::Rect) -> telar::RectStyle>>,
) -> Vec<(telar::Rect, RectStyle)> {
    telar::testing::scoped(|| {
        let item = chosen(size, style);
        telar::testing::lay_out(item.layout_node(), 200.0, 100.0);
        telar::ComponentList::new(item)
    })
    .commands()
    .iter()
    .filter_map(|command| match command {
        telar::DrawCommand::Rect { rect, style } if style.fill.is_some() => Some((*rect, **style)),
        _ => None,
    })
    .collect()
}

/// One radio, chosen, at `size`.
fn chosen(
    size: ControlSize,
    style: Option<telar::Handler<fn(telar::RectStyle, telar::Rect) -> telar::RectStyle>>,
) -> Box<dyn LayoutItem> {
    let ring = Children::one(move || {
        let mut props = RadioProps::props().value(0usize).label("Small").build();
        props.style = style;
        radio(props)
    });
    radio_group(
        RadioGroupProps::props()
            .label("Size")
            .value(signal(Some(0usize)))
            .size(size)
            .children(ring)
            .build(),
    )
    .unwrap()
}

#[test]
fn the_ring_and_its_dot_are_round_and_framed_at_the_strong_width() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Plain::default());
    let [(ring, ring_style), (dot, dot_style)] = ring_and_dot(ControlSize::Regular, None)[..]
    else {
        panic!("a chosen radio paints its ring and its dot");
    };
    let side = crate::metrics::icon_size(ControlSize::Regular);
    assert_eq!((ring.width, ring.height), (side, side));
    assert_eq!(ring_style.radius, BorderRadius::all(side / 2.0));
    assert_eq!(ring_style.border.map(|b| b.widths[0]), Some(2.5));
    assert_eq!(
        dot.width,
        side - crate::metrics::gap_sm(ControlSize::Regular) * 2.0
    );
    assert_eq!(dot_style.radius, BorderRadius::all(dot.width / 2.0));
}

#[test]
fn the_radio_tokens_win_over_the_roles() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Plain {
        radios: Some(RadioTokens {
            size: Some(24.0),
            border_width: Some(1.0),
        }),
    });
    let (ring, style) = ring_and_dot(ControlSize::Regular, None)[0];
    assert_eq!((ring.width, ring.height), (24.0, 24.0));
    assert_eq!(style.radius, BorderRadius::all(12.0));
    assert_eq!(style.border.map(|b| b.widths[0]), Some(1.0));
}

/// The ring is the icon size of the group's own size, and the dot stands inside it by that size's step.
#[test]
fn the_ring_and_its_dot_scale_with_the_group_s_size() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        crate::test_support::fresh_layout_runtime();
        let [(ring, _), (dot, _)] = ring_and_dot(size, None)[..] else {
            panic!("a chosen radio paints its ring and its dot");
        };
        let side = crate::metrics::icon_size(size);
        assert_eq!(ring.width, side, "{size:?}");
        assert_eq!(
            dot.width,
            side - crate::metrics::gap_sm(size) * 2.0,
            "{size:?}"
        );
    }
}

#[test]
fn a_style_amendment_reshapes_the_ring() {
    crate::test_support::fresh_layout_runtime();
    let square = |s: RectStyle, _: telar::Rect| s.with_radius(BorderRadius::all(0.0));
    let [(_, ring), (_, dot)] = ring_and_dot(ControlSize::Regular, Some(square.into()))[..] else {
        panic!("a chosen radio paints its ring and its dot");
    };
    assert_eq!(ring.radius, BorderRadius::all(0.0));
    assert_ne!(
        dot.radius,
        BorderRadius::all(0.0),
        "the dot is not the principal surface"
    );
}
