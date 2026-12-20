use telar::{Children, ComponentList, DrawCommand, Role};

use crate::{ButtonProps, CardProps, CardTokens, button, card};

#[derive(Clone, Default)]
struct Carded {
    cards: Option<CardTokens>,
}

impl telar::ThemeTokens for Carded {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(cards) = &self.cards {
            extensions.insert(cards.clone());
        }
    }
}

fn mounted() -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let content = Children::one(|| button(ButtonProps::props().label("Upgrade").build()));
    let item = card(CardProps::props().children(content).build()).unwrap();
    telar::testing::lay_out(item.layout_node(), 300.0, 200.0);
    ComponentList::new(item)
}

/// A reader hears what the card holds as it would without it: the card adds no node of its own.
#[test]
fn what_a_card_holds_is_read_as_it_is() {
    let tree = mounted();
    let nodes = telar::inspect::snapshot(&tree.commands());
    let roles: Vec<Role> = nodes.iter().map(|node| node.role.clone()).collect();
    assert_eq!(roles, vec![Role::Button], "{nodes:?}");
}

#[test]
fn a_titled_card_is_a_section_named_by_its_title() {
    crate::test_support::fresh_layout_runtime();
    let content = Children::one(|| button(ButtonProps::props().label("Upgrade").build()));
    let item = card(CardProps::props().title("Plan").children(content).build()).unwrap();
    telar::testing::lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    let read: Vec<(Role, &str, Option<usize>)> = nodes
        .iter()
        .map(|node| (node.role.clone(), node.name.as_str(), node.parent))
        .collect();
    assert_eq!(
        read,
        vec![
            (Role::Section, "Plan", None),
            (Role::Heading(telar::HeadingLevel::Three), "Plan", Some(0)),
            (Role::Button, "Upgrade", Some(0)),
        ],
        "{nodes:?}"
    );
}

#[test]
fn a_card_s_title_takes_the_heading_level_it_is_given() {
    crate::test_support::fresh_layout_runtime();
    let item = card(
        CardProps::props()
            .title("Plan")
            .heading_level(telar::HeadingLevel::Two)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    let headings: Vec<(Role, &str)> = nodes
        .iter()
        .filter(|node| matches!(node.role, Role::Heading(_)))
        .map(|node| (node.role.clone(), node.name.as_str()))
        .collect();
    assert_eq!(
        headings,
        vec![(Role::Heading(telar::HeadingLevel::Two), "Plan")],
        "{nodes:?}"
    );
}

#[test]
fn the_card_tokens_frame_and_round_the_card() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Carded {
        cards: Some(CardTokens {
            radius: Some(3.0),
            pad: None,
            border_width: Some(4.0),
        }),
    });
    let tree = mounted();
    let framed = tree.commands().iter().any(|command| {
        matches!(command, DrawCommand::Rect { style, .. }
            if style.border.is_some_and(|border| border.widths[0] == 4.0)
                && style.radius == telar::BorderRadius::all(3.0))
    });
    assert!(framed);
}

#[test]
fn a_call_can_make_a_titled_card_an_article() {
    use telar::Accessible;
    crate::test_support::fresh_layout_runtime();
    let item = card(CardProps::props().title("Release notes").build())
        .unwrap()
        .a11y_role(Role::Article);
    telar::testing::lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    assert_eq!(nodes[0].role, Role::Article, "{nodes:?}");
    assert_eq!(nodes[0].name, "Release notes", "{nodes:?}");
}
