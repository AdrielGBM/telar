use telar::testing::{Scoped, texts};
use telar::{
    AvailableSpace, ComponentList, Container, ControlSize, DrawCommand, EnterKey, Inherited, Input,
    LayoutItem, LayoutStyle, Lines, RwSignal, TabKey, TextWrap, box_item, compute_layout, line_box,
    relayout_if_dirty, signal,
};

use crate::shared;
use crate::{LineGutterProps, line_gutter};

/// A gutter of `count` lines from `first` at the top of a row, beside an input of several lines holding `text`, both of `size`.
fn beside_an_input(
    first: RwSignal<u32>,
    count: RwSignal<u32>,
    size: ControlSize,
    text: &str,
) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    let tree = telar::testing::scoped(|| {
        let gutter = line_gutter(
            LineGutterProps::props()
                .line_count(count)
                .first_line(first)
                .size(size)
                .build(),
        )
        .unwrap();
        let input = Input::new(
            signal(text.to_string()),
            Lines::Several {
                wrap: TextWrap::NoWrap,
                tab_key: TabKey::Indents,
                enter_key: EnterKey::BreaksLine,
            },
            LayoutStyle::new().width(300.0),
            move || shared::control_text(size, Inherited::initial().text, 1.0),
        )
        .unwrap();
        let root = Container::new(
            LayoutStyle::row().width(600.0).gap(12.0),
            vec![gutter, box_item(input)],
        )
        .unwrap();
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(600.0),
            AvailableSpace::MaxContent,
        )
        .unwrap();
        ComponentList::new(box_item(root))
    });
    let _ = tree.commands();
    relayout_if_dirty();
    tree
}

/// Where the first line of what draws `needle` stands, and how far apart its lines are.
fn drawn(tree: &ComponentList, needle: &str) -> (f32, f32) {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text {
                text, rect, style, ..
            } if text.contains(needle) => Some((rect.y, line_box(style))),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing draws {needle:?}"))
}

#[test]
fn its_numbers_stand_on_the_lines_of_an_input_of_the_same_size() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let tree = beside_an_input(signal(1), signal(4), size, "a\nb\nc\nd");
        assert_eq!(
            drawn(&tree, "1\n2\n3\n4"),
            drawn(&tree, "a\nb\nc\nd"),
            "{size:?}"
        );
    }
}

#[test]
fn it_follows_the_count_and_the_first_line() {
    let (first, count) = (signal(1), signal(2));
    let tree = beside_an_input(first, count, ControlSize::Regular, "");
    assert_eq!(texts(&tree).first().map(String::as_str), Some("1\n2"));
    count.set(3);
    first.set(998);
    relayout_if_dirty();
    assert_eq!(
        texts(&tree).first().map(String::as_str),
        Some("998\n999\n1000")
    );
}

#[test]
fn an_empty_text_still_has_its_first_line_numbered() {
    let tree = beside_an_input(signal(0), signal(0), ControlSize::Regular, "");
    assert_eq!(texts(&tree).first().map(String::as_str), Some("1"));
}
