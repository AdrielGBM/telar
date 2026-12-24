//! Boxes set among a paragraph's words: where they stand among the words, what a reader hears, where Tab reaches them, and that they keep their own behaviour.

use std::cell::Cell;
use std::rc::Rc;

use layout_core::{LayoutStyle, NodeId};
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use renderer_core::{Color, RectStyle, Role, TextStyle};
use ui_tree::ComponentList;

use super::*;
use crate::container::Container;
use crate::context::reset_layout_runtime;
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::window_root::WindowRoot;

fn style() -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
}

fn words(said: &'static str) -> Text {
    Text::new(move || said.to_string(), LayoutStyle::new(), style).unwrap()
}

/// A button saying `label` that counts its presses in `pressed`.
fn button(label: &'static str, pressed: Rc<Cell<u32>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::row().padding_all(2.0),
        |_| RectStyle::default(),
        vec![box_item(words(label))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(move |_| pressed.set(pressed.get() + 1))
}

/// `before`, `held`, then `after`, as one paragraph.
fn sentence(before: &'static str, held: impl LayoutItem + 'static, after: &'static str) -> Text {
    Text::runs(
        vec![
            TextRun::new(move || before.to_string()),
            TextRun::holding(held),
            TextRun::new(move || after.to_string()),
        ],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap()
}

fn fresh() {
    reset_layout_runtime();
    crate::pointer::reset_pointer();
    crate::focus::clear();
}

struct Page {
    tree: ComponentList,
}

impl Page {
    fn new(width: u32, root: impl LayoutItem + 'static) -> Self {
        let column =
            Container::new(LayoutStyle::new().flex_column(), vec![box_item(root)]).unwrap();
        let mut page = Self {
            tree: ComponentList::new(WindowRoot::new(box_item(column))),
        };
        page.send(Event::WindowResized { width, height: 240 });
        page
    }

    fn send(&mut self, mut event: Event) {
        crate::count_press(&mut event);
        crate::pointer::observe_pointer(&event);
        let tree = &mut self.tree;
        reactive_core::batch(|| tree.on_event(&event));
    }

    fn tap(&mut self, node: NodeId) {
        let r = crate::use_absolute_rect(node).expect("the box is laid out");
        let (x, y) = ((r.x + r.width / 2.0) as f64, (r.y + r.height / 2.0) as f64);
        self.send(Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        });
        self.send(Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
    }

    /// What a reader meets, in order, as role and name.
    fn read(&self) -> Vec<(Role, String)> {
        crate::accessibility::snapshot(&self.tree.commands())
            .into_iter()
            .filter(|node| !node.name.is_empty())
            .map(|node| (node.role, node.name))
            .collect()
    }
}

#[test]
fn a_reader_hears_a_box_among_the_words_where_it_stands_in_the_sentence() {
    fresh();
    let held = button("Search", Rc::default());
    let page = Page::new(400, sentence("Press ", held, " to find it"));
    assert_eq!(
        page.read(),
        vec![
            (Role::Label, "Press".to_string()),
            (Role::Button, "Search".to_string()),
            (Role::Label, "to find it".to_string()),
        ]
    );
}

#[test]
fn a_reader_hears_a_box_where_it_stands_even_when_it_moved_to_the_next_line() {
    fresh();
    let held = button("Search everything", Rc::default());
    let page = Page::new(120, sentence("Press the ", held, " now"));
    let read: Vec<String> = page.read().into_iter().map(|(_, name)| name).collect();
    assert_eq!(read, ["Press the", "Search everything", "now"]);
}

#[test]
fn tab_reaches_a_control_among_the_words_between_the_controls_around_the_paragraph() {
    fresh();
    let before = button("Before", Rc::default());
    let held = button("Inside", Rc::default());
    let after = button("After", Rc::default());
    let (before_node, held_node, after_node) = (
        before.layout_node(),
        held.layout_node(),
        after.layout_node(),
    );
    let paragraph = sentence("Press ", held, " now");
    let column = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(before), box_item(paragraph), box_item(after)],
    )
    .unwrap();
    let _page = Page::new(400, column);
    let order: Vec<Option<NodeId>> = crate::focus::tab_order()
        .into_iter()
        .map(|stop| stop.node)
        .collect();
    assert_eq!(
        order,
        [Some(before_node), Some(held_node), Some(after_node)]
    );
}

#[test]
fn a_box_that_does_not_fit_beside_the_words_moves_to_the_next_line_whole() {
    fresh();
    let held = button("Search everything", Rc::default());
    let held_node = held.layout_node();
    let paragraph = sentence("Press the ", held, " now");
    let text_node = paragraph.layout_node();
    let _page = Page::new(120, paragraph);
    let text = crate::use_absolute_rect(text_node).unwrap();
    let held = crate::use_absolute_rect(held_node).unwrap();
    assert!(held.y > text.y, "the box starts a line below the first one");
    assert!(
        held.x - text.x < 1.0,
        "and it opens that line, unbroken, rather than hanging off the first"
    );
}

#[test]
fn a_control_among_the_words_is_pressed_as_anywhere_else() {
    fresh();
    let pressed = Rc::new(Cell::new(0));
    let held = button("Search", Rc::clone(&pressed));
    let held_node = held.layout_node();
    let mut page = Page::new(400, sentence("Press ", held, " to find it"));
    page.tap(held_node);
    assert_eq!(pressed.get(), 1);
}

#[test]
fn in_a_sentence_read_right_to_left_each_box_keeps_its_place_and_is_heard_there() {
    fresh();
    let first = button("A", Rc::default());
    let second = button("B", Rc::default());
    let (first_node, second_node) = (first.layout_node(), second.layout_node());
    let paragraph = Text::runs(
        vec![
            TextRun::new(|| "אחת ".to_string()),
            TextRun::holding(first),
            TextRun::new(|| " שתיים ".to_string()),
            TextRun::holding(second),
            TextRun::new(|| " שלוש".to_string()),
        ],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap();
    let page = Page::new(400, paragraph);
    let first = crate::use_absolute_rect(first_node).unwrap();
    let second = crate::use_absolute_rect(second_node).unwrap();
    assert!(
        second.x < first.x,
        "read right to left, the second box stands left of the first"
    );
    let read: Vec<String> = page.read().into_iter().map(|(_, name)| name).collect();
    assert_eq!(read, ["אחת", "A", "שתיים", "B", "שלוש"]);
}
