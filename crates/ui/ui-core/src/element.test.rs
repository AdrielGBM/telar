use layout_core::{AvailableSpace, LayoutStyle};
use reactive_core::signal;
use renderer_core::{Color, DrawCommand, RectStyle, Role, TextStyle};

use crate::accessibility::snapshot;
use crate::container::Container;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
use crate::focus;
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::{StyledContainer, style_follows};
use crate::text::Text;

fn words(text: &'static str) -> Box<dyn LayoutItem> {
    box_item(
        Text::new(
            move || text.to_string(),
            LayoutStyle::new().width(60.0).height(16.0),
            || TextStyle::new(12.0, Color::BLACK),
        )
        .unwrap(),
    )
}

/// The words a frame draws, in the order it draws them.
fn drawn(tree: &ui_tree::ComponentList) -> Vec<String> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

fn heard(tree: &ui_tree::ComponentList) -> Vec<(Role, String)> {
    snapshot(&tree.commands())
        .into_iter()
        .map(|node| (node.role, node.name))
        .collect()
}

fn said(role: Role, name: &str) -> (Role, String) {
    (role, name.to_owned())
}

/// A box taken out of layout flow draws nothing of what it holds, and a reader hears none of it: neither as words of their own nor as part of the name of a control drawn where the hidden box would stand. Shown again, it is drawn and read as before.
#[test]
fn a_box_out_of_flow_draws_nothing_and_nothing_in_it_is_heard() {
    reset_layout_runtime();
    focus::clear();
    let shown = signal(true);
    let button = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(30.0),
        |_| RectStyle::default(),
        vec![words("Apple")],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let aside = Container::new(LayoutStyle::new(), vec![words("Banana")]).unwrap();
    style_follows(aside.layout_node(), move || {
        LayoutStyle::new().shown(shown.get())
    });
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(button), box_item(aside)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let tree = ui_tree::ComponentList::new(root);
    assert_eq!(drawn(&tree), ["Apple", "Banana"]);

    shown.set(false);
    relayout_if_dirty();
    assert_eq!(drawn(&tree), ["Apple"], "the hidden box draws nothing");
    assert_eq!(heard(&tree), [said(Role::Button, "Apple")]);

    shown.set(true);
    relayout_if_dirty();
    assert_eq!(drawn(&tree), ["Apple", "Banana"]);
    assert_eq!(
        heard(&tree),
        [said(Role::Button, "Apple"), said(Role::Label, "Banana")]
    );
}

/// A box out of flow is not heard by the name it was given either, though its element stays for a document to show again.
#[test]
fn a_named_box_out_of_flow_is_not_heard() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let shown = signal(false);
    let aside = Container::new(LayoutStyle::new(), vec![words("Banana")])
        .unwrap()
        .a11y_label(|| String::from("Fruit"));
    style_follows(aside.layout_node(), move || {
        LayoutStyle::new().shown(shown.get())
    });
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![words("Apple"), box_item(aside)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let tree = ui_tree::ComponentList::new(root);
    assert_eq!(heard(&tree), [said(Role::Label, "Apple")]);

    shown.set(true);
    relayout_if_dirty();
    assert_eq!(
        heard(&tree),
        [said(Role::Label, "Apple"), said(Role::Label, "Fruit")]
    );
}
