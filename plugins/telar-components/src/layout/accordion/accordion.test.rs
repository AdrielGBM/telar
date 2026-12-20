use telar::testing::Scoped;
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

fn mounted(titles: &'static [&'static str]) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::testing::scoped(|| {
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
    })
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

/// The header of an open item points a reader at what the item holds, as any trigger of a collapsible does; a shut one at nothing.
#[test]
fn an_open_item_s_header_controls_what_it_holds() {
    use telar::focus::{self, Role};

    let tree = mounted(&["Fill", "Stroke"]);
    let headers: Vec<_> = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Disclosure)
        .map(|exposed| exposed.id)
        .collect();
    assert_eq!(headers.len(), 2);
    assert!(
        headers
            .iter()
            .all(|header| focus::controls_state(*header).is_none())
    );

    assert!(focus::perform(headers[1], focus::AccessAction::Activate));
    telar::relayout_if_dirty();
    let _ = tree.commands();
    let held = focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Group)
        .map(|exposed| exposed.id);
    assert!(held.is_some(), "what the open item holds is shown");
    assert_eq!(focus::controls_state(headers[1]), held);
    assert_eq!(focus::controls_state(headers[0]), None);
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

/// Opening an item by its header reports it open, and in an accordion that keeps one open, reports the item it shut as shut; the app writing `open` reports nothing.
#[test]
fn on_change_hears_each_item_the_person_opens_or_shuts() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use telar::focus::{self, Role};
    use telar::signal;

    crate::test_support::fresh_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let fill = signal(false);
    let tree = telar::testing::scoped(|| {
        let sink = Rc::clone(&seen);
        let items = Children::new(move || {
            ["Fill", "Stroke"]
                .into_iter()
                .map(|title| {
                    let sink = Rc::clone(&sink);
                    let item = AccordionItemProps::props()
                        .title(title)
                        .on_change(move |open| sink.borrow_mut().push((title, open)))
                        .children(text_body("Body"));
                    accordion_item(match title {
                        "Fill" => item.open(fill).build(),
                        _ => item.build(),
                    })
                })
                .collect()
        });
        let stack = accordion(AccordionProps::props().children(items).build()).unwrap();
        telar::testing::lay_out(stack.layout_node(), 300.0, 400.0);
        ComponentList::new(stack)
    });
    let headers: Vec<_> = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Disclosure)
        .map(|exposed| exposed.id)
        .collect();

    assert!(focus::perform(headers[0], focus::AccessAction::Activate));
    assert!(focus::perform(headers[1], focus::AccessAction::Activate));
    assert_eq!(
        *seen.borrow(),
        [("Fill", true), ("Fill", false), ("Stroke", true)]
    );

    fill.set(true);
    telar::relayout_if_dirty();
    let _ = tree.commands();
    assert_eq!(
        seen.borrow().len(),
        3,
        "the app's write is no change of the person's"
    );
}
