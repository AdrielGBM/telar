use telar::{Children, ComponentList, DrawCommand};

use crate::test_support::text_body;
use crate::{AccordionItemProps, AccordionProps, AccordionTokens, accordion, accordion_item};

#[derive(Clone, Default)]
struct Ruled {
    accordions: Option<AccordionTokens>,
}

impl telar::ThemeTokens for Ruled {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(accordions) = &self.accordions {
            extensions.insert(accordions.clone());
        }
    }
}

fn mounted(titles: &'static [&'static str]) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let items = Children::new(move || {
        titles
            .iter()
            .map(|title| {
                accordion_item(
                    AccordionItemProps::props()
                        .title(*title)
                        .children(text_body("Body"))
                        .build(),
                )
            })
            .collect()
    });
    let stack = accordion(AccordionProps::props().children(items).build()).unwrap();
    telar::testing::lay_out(stack.layout_node(), 300.0, 400.0);
    ComponentList::new(stack)
}

fn rules(tree: &ComponentList, width: f32) -> usize {
    tree.commands()
        .iter()
        .filter(|command| {
            matches!(command, DrawCommand::Rect { style, .. }
                if style.border.is_some_and(|border| border.widths[0] == width))
        })
        .count()
}

#[test]
fn a_rule_of_the_tokens_width_stands_between_one_item_and_the_next() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Ruled {
        accordions: Some(AccordionTokens {
            pad_y: None,
            border_width: Some(4.0),
        }),
    });
    assert_eq!(rules(&mounted(&["Fill", "Stroke", "Effects"]), 4.0), 2);
    assert_eq!(
        rules(&mounted(&["Fill"]), 4.0),
        0,
        "a lone item has no rule"
    );
}
