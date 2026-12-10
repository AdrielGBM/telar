use telar::testing::Scoped;
use telar::{
    AccessNode, Axis, Children, ComponentList, Container, DrawCommand, LayoutItem, LayoutStyle,
    Rect, Role, Text, TextStyle, box_item,
};

use crate::{SeparatorProps, separator};

fn mounted(props: SeparatorProps, row: bool) -> Scoped<ComponentList> {
    let style = match row {
        true => LayoutStyle::row().width(300.0).height(40.0),
        false => LayoutStyle::column().width(300.0),
    };
    telar::testing::scoped(|| {
        let item = Container::new(style, vec![separator(props).unwrap()]).unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
        ComponentList::new(box_item(item))
    })
}

fn rules(tree: &ComponentList) -> Vec<AccessNode> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::Separator)
        .collect()
}

fn drawn_rules(tree: &ComponentList) -> Vec<Rect> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style } if style.fill.is_some() => Some(*rect),
            _ => None,
        })
        .collect()
}

/// A rule is told to a reader as one that runs the way it does, and is drawn the theme's hairline thick across that way and whole along it.
#[test]
fn a_rule_is_heard_running_its_way_and_drawn_a_hairline_thick() {
    for (axis, row) in [(Axis::Horizontal, false), (Axis::Vertical, true)] {
        crate::test_support::fresh_layout_runtime();
        let tree = mounted(SeparatorProps::props().orientation(axis).build(), row);
        let heard = rules(&tree);
        assert_eq!(heard.len(), 1, "{axis:?}");
        assert_eq!(heard[0].orientation, Some(axis));
        assert_eq!(heard[0].id, None, "a reader never stops on it");
        let [drawn] = drawn_rules(&tree)[..] else {
            panic!("one rule drawn, {axis:?}");
        };
        let hairline = crate::metrics::border_width();
        let (thick, long) = match axis {
            Axis::Horizontal => (drawn.height, drawn.width),
            Axis::Vertical => (drawn.width, drawn.height),
        };
        assert_eq!(thick, hairline, "{axis:?}");
        let whole = match axis {
            Axis::Horizontal => 300.0,
            Axis::Vertical => 40.0,
        };
        assert_eq!(long, whole, "{axis:?}");
    }
}

/// With words in its middle, the separator is read as those words, with no rule told, and draws the rule on either side of them.
#[test]
fn words_in_the_middle_are_read_and_the_rule_runs_either_side() {
    crate::test_support::fresh_layout_runtime();
    let words = Children::one(|| {
        Ok(box_item(Text::new(
            || String::from("Or copy it as code"),
            LayoutStyle::new(),
            || TextStyle::new(12.0, telar::Color::BLACK),
        )?))
    });
    let tree = mounted(SeparatorProps::props().children(words).build(), false);
    assert!(rules(&tree).is_empty());
    assert!(
        telar::inspect::snapshot(&tree.commands())
            .iter()
            .any(|node| node.role == Role::Label && node.name == "Or copy it as code")
    );
    assert_eq!(drawn_rules(&tree).len(), 2);
}
