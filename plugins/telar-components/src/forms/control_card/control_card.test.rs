use telar::testing::{press, release};
use telar::{
    AccessNode, Children, ComponentList, DrawCommand, Rect, Role, RwSignal, Toggled, signal,
};

use crate::{
    CheckboxProps, ControlCardProps, RadioGroupProps, RadioProps, checkbox, control_card, radio,
    radio_group,
};

const FORMATS: [&str; 2] = ["PNG", "SVG"];

/// Two formats to export in, each a radio in a card that describes it, choosing into `chosen`.
fn formats(chosen: RwSignal<Option<usize>>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let cards = Children::new(|| {
        FORMATS
            .iter()
            .enumerate()
            .map(|(at, name)| {
                let control = Children::one(move || {
                    radio(RadioProps::props().value(at).label(*name).build())
                });
                control_card(
                    ControlCardProps::props()
                        .description(format!("Exports as {name}"))
                        .children(control)
                        .build(),
                )
            })
            .collect()
    });
    let item = radio_group(
        RadioGroupProps::props()
            .label("Format")
            .value(chosen)
            .children(cards)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 400.0);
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

/// The rects drawn with a frame, and what frames them.
fn framed(tree: &ComponentList) -> Vec<(Rect, telar::Color)> {
    telar::relayout_if_dirty();
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style } => style
                .border
                .map(|border| (*rect, border.paint.solid_color())),
            _ => None,
        })
        .collect()
}

/// The card around the radio named `name`.
fn card_of(tree: &ComponentList, name: &str) -> Rect {
    card_round(tree, radio_named(&read(tree), name).rect)
}

/// The card around the control laid out at `control`: the widest framed rect holding it.
fn card_round(tree: &ComponentList, control: Rect) -> Rect {
    let radio = control;
    framed(tree)
        .into_iter()
        .map(|(rect, _)| rect)
        .filter(|rect| rect.contains(radio.x + 1.0, radio.y + 1.0))
        .max_by(|a, b| a.width.total_cmp(&b.width))
        .expect("a card round the radio")
}

#[test]
fn a_press_anywhere_on_the_card_chooses_its_radio() {
    let chosen = signal(None);
    let mut tree = formats(chosen);
    let card = card_of(&tree, "SVG");
    let (x, y) = (card.x + card.width - 4.0, card.y + card.height - 4.0);
    tree.on_event(&press(x, y));
    tree.on_event(&release(x, y));
    assert_eq!(chosen.get(), Some(1));
    assert_eq!(radio_named(&read(&tree), "SVG").toggled, Some(Toggled::On));
}

#[test]
fn the_radio_is_described_by_its_card_and_the_card_is_heard_as_nothing() {
    let tree = formats(signal(None));
    let nodes = read(&tree);
    assert_eq!(
        radio_named(&nodes, "PNG").description.as_deref(),
        Some("Exports as PNG")
    );
    let group = nodes
        .iter()
        .position(|node| node.role == Role::RadioGroup)
        .expect("the group");
    for name in FORMATS {
        assert_eq!(radio_named(&nodes, name).parent, Some(group), "{name}");
    }
}

#[test]
fn the_chosen_card_is_framed_in_the_radio_s_tone() {
    let tree = formats(signal(Some(0)));
    let accent = crate::shared::accent();
    let frame_of = |name| {
        let card = card_of(&tree, name);
        framed(&tree)
            .into_iter()
            .find(|(rect, _)| *rect == card)
            .map(|(_, color)| color)
    };
    assert_eq!(frame_of("PNG"), Some(accent));
    assert_ne!(frame_of("SVG"), Some(accent));
}

/// The card draws the focus ring of the control it holds round itself, and the control draws none of its own.
#[test]
fn the_card_rings_its_control_s_focus_in_its_stead() {
    let tree = formats(signal(Some(0)));
    let before = framed(&tree);
    telar::focus::focus_next();
    let card = card_of(&tree, "PNG");
    let after = framed(&tree);
    let ring: Vec<Rect> = after
        .iter()
        .filter(|framed| !before.contains(framed))
        .map(|(rect, _)| *rect)
        .collect();
    assert!(!ring.is_empty(), "focus draws a ring");
    assert!(
        ring.iter()
            .all(|rect| rect.width > card.width * 0.9 && rect.height > card.height * 0.9),
        "the ring goes round the card, and none round the radio: {ring:?} in {card:?}"
    );
    telar::focus::clear();
}

#[test]
fn a_checkbox_in_a_card_lights_its_frame_while_on() {
    crate::test_support::fresh_layout_runtime();
    let on = signal(true);
    let control = Children::one(move || {
        checkbox(
            CheckboxProps::props()
                .label("Include layers")
                .selected(on)
                .build(),
        )
    });
    let item = control_card(
        ControlCardProps::props()
            .description("Keeps each layer apart")
            .children(control)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = read(&tree);
    let checkbox = nodes
        .iter()
        .find(|node| node.role == Role::CheckBox)
        .expect("the checkbox");
    assert_eq!(
        checkbox.description.as_deref(),
        Some("Keeps each layer apart")
    );
    let card = card_round(&tree, checkbox.rect);
    let frame = |tree: &ComponentList| {
        framed(tree)
            .into_iter()
            .find(|(rect, _)| *rect == card)
            .map(|(_, color)| color)
    };
    assert_eq!(frame(&tree), Some(crate::shared::accent()));
    on.set(false);
    assert_ne!(frame(&tree), Some(crate::shared::accent()));
}
