use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{Scoped, key_with, lay_out, press, release, route, scoped};
use telar::{AccessNode, ComponentList, Key, RwSignal, focus, relayout_if_dirty, signal};

use crate::{CodeInputProps, code_input};

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<String>,
    completed: Rc<RefCell<Vec<String>>>,
}

impl Mounted {
    fn holding(code: &str) -> Self {
        Self::told(code, |_| {})
    }

    /// A code input holding `code`, which runs `then` with what holds it each time it tells a whole code.
    fn told(code: &str, then: impl Fn(RwSignal<String>) + 'static) -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        let value = signal(code.to_string());
        let completed: Rc<RefCell<Vec<String>>> = Rc::default();
        let on_complete = {
            let completed = Rc::clone(&completed);
            move |code: String| {
                completed.borrow_mut().push(code);
                then(value);
            }
        };
        let tree = scoped(|| {
            let item = code_input(
                CodeInputProps::props()
                    .label("Verification code")
                    .label_hidden(true)
                    .value(value)
                    .on_complete(on_complete)
                    .build(),
            )
            .unwrap();
            lay_out(item.layout_node(), 600.0, 200.0);
            ComponentList::new(item)
        });
        let mut mounted = Self {
            tree,
            value,
            completed,
        };
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn field(&self) -> AccessNode {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == telar::Role::TextInput)
            .expect("one text field")
    }

    fn press_cell(&mut self, cell: usize) {
        let rect = self.field().rect;
        let x = f64::from(rect.x + rect.width * (cell as f32 + 0.5) / 6.0);
        let y = f64::from(rect.y + rect.height / 2.0);
        route(&mut self.tree, &press(x, y));
        route(&mut self.tree, &release(x, y));
        self.settle();
    }

    fn type_char(&mut self, c: char) {
        route(&mut self.tree, &key_with(Key::Char(c), Default::default()));
        self.settle();
    }
}

#[test]
fn a_press_on_a_filled_cell_of_an_unfinished_code_types_before_its_character() {
    let mut code = Mounted::holding("123");
    code.press_cell(1);
    code.type_char('9');
    assert_eq!(code.value.get(), "1923");
}

#[test]
fn a_press_on_an_empty_cell_types_into_the_first_empty_one() {
    let mut code = Mounted::holding("12");
    code.press_cell(4);
    code.type_char('7');
    assert_eq!(code.value.get(), "127");
}

#[test]
fn a_full_code_is_typed_over_cell_by_cell_from_a_pressed_cell() {
    let mut code = Mounted::holding("123456");
    code.press_cell(0);
    for c in "9876".chars() {
        code.type_char(c);
    }
    assert_eq!(code.value.get(), "987656");
}

#[test]
fn every_whole_code_the_person_leaves_is_told_and_none_the_app_writes() {
    let mut code = Mounted::holding("12345");
    code.press_cell(5);
    code.type_char('6');
    code.press_cell(0);
    code.type_char('9');
    assert_eq!(*code.completed.borrow(), ["123456", "923456"]);

    code.press_cell(0);
    code.type_char('9');
    code.value.set("000000".to_string());
    code.settle();
    assert_eq!(
        code.completed.borrow().len(),
        2,
        "the same code, or the app's"
    );
}

#[test]
fn a_code_cleared_as_it_is_told_is_told_again_once_typed_again() {
    let mut code = Mounted::told("12345", |value| value.set(String::new()));
    code.press_cell(5);
    code.type_char('6');
    assert_eq!(code.value.get(), "");
    for c in "123456".chars() {
        code.type_char(c);
    }
    assert_eq!(*code.completed.borrow(), ["123456", "123456"]);
}

#[test]
fn the_ring_the_keyboard_brings_stands_outside_the_cell_whose_frame_keeps_its_tone() {
    let mut mounted = Mounted::holding("12");
    focus::focus_next();
    mounted.settle();
    let accent = crate::shared::accent();
    let mut framed = None;
    telar::backend::for_each_with_matrix(&mounted.tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, style, .. } = command
            && style
                .border
                .is_some_and(|border| border.paint.solid_color() == accent)
        {
            framed = Some(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    let cell = framed.expect("the cell the next character goes into is framed in the accent");
    assert!(
        crate::test_support::ringed_around(&mounted.tree, cell),
        "and ringed round"
    );
}

/// A code runs left to right on a page that reads right to left, its first character in the leftmost cell, where a press types it.
#[test]
fn a_code_runs_left_to_right_whichever_way_the_page_reads() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let value = signal("123".to_string());
    let tree = scoped(|| {
        let item = code_input(
            CodeInputProps::props()
                .label("Verification code")
                .value(value)
                .build(),
        )
        .unwrap();
        let page =
            telar::Container::new(telar::LayoutStyle::new().width(600.0), vec![item]).unwrap();
        let page = telar::Accessible::dir(page, telar::Direction::Rtl);
        lay_out(telar::LayoutItem::layout_node(&page), 600.0, 200.0);
        ComponentList::new(page)
    });
    for _ in 0..2 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
    let at = |digit: &str| {
        telar::testing::drawn_text(&tree, digit)
            .unwrap_or_else(|| panic!("{digit} is drawn"))
            .rect
            .x
    };
    assert!(at("1") < at("2") && at("2") < at("3"));
}
