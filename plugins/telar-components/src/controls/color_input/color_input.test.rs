use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{
    Scoped, center, key_with, lay_out, moved, named, press, release, route, scoped,
};
use telar::{
    AccessNode, Color, ComponentList, Event, Key, NamedKey, Role, RwSignal, Transaction, focus,
    relayout_if_dirty, signal,
};

use crate::{ColorInputProps, color_input};

const START: Color = Color::rgb(0.5, 0.25, 0.25);

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<Color>,
    changes: Rc<RefCell<Vec<Color>>>,
    commits: Rc<RefCell<Vec<(Color, Color)>>>,
}

impl Mounted {
    fn new() -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::testing::reset_keyboard();
        focus::clear();
        let value = signal(START);
        let (changes, commits) = (Rc::default(), Rc::default());
        let (told, kept) = (Rc::clone(&changes), Rc::clone(&commits));
        let transaction = Transaction::new(value).on_commit({
            let kept: Rc<RefCell<Vec<(Color, Color)>>> = kept;
            move |before, after| kept.borrow_mut().push((*before, *after))
        });
        let tree = scoped(|| {
            let told: Rc<RefCell<Vec<Color>>> = told;
            let item = color_input(
                ColorInputProps::props()
                    .label("Fill")
                    .transaction(transaction)
                    .on_change(move |color| told.borrow_mut().push(color))
                    .build(),
            )
            .unwrap();
            lay_out(item.layout_node(), 700.0, 600.0);
            ComponentList::new(item)
        });
        let mut mounted = Self {
            tree,
            value,
            changes,
            commits,
        };
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn node(&self, role: Role, name: &str) -> Option<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == role && node.name == name)
    }

    fn at(&self, role: Role, name: &str) -> (f64, f64) {
        let node = self.node(role.clone(), name);
        center(
            node.unwrap_or_else(|| panic!("a {role:?} named `{name}`"))
                .rect,
        )
    }

    fn click(&mut self, role: Role, name: &str) {
        let (x, y) = self.at(role, name);
        self.send(press(x, y));
        self.send(release(x, y));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.send(key_with(Key::Char(c), Default::default()));
        }
    }

    fn open_picker(&mut self) {
        self.click(Role::Button, "Choose color");
        telar::testing::settle_motion();
        self.settle();
        assert!(self.is_open());
    }

    fn is_open(&self) -> bool {
        self.node(Role::Slider, "Hue").is_some()
    }

    /// Drags the picker's area across, still held.
    fn drag_area(&mut self) -> (f64, f64) {
        let (x, y) = self.at(Role::Slider, "Saturation");
        self.send(press(x, y));
        self.send(moved(x + 20.0, y));
        self.send(moved(x + 40.0, y));
        (x + 40.0, y)
    }

    fn drag_area_and_let_go(&mut self) {
        let at = self.drag_area();
        self.send(release(at.0, at.1));
    }
}

#[test]
fn a_picker_left_with_escape_gives_the_color_back() {
    let mut mounted = Mounted::new();
    mounted.open_picker();
    mounted.drag_area_and_let_go();
    assert_ne!(mounted.value.get(), START);
    mounted.send(named(NamedKey::Escape));
    assert!(!mounted.is_open());
    assert_eq!(mounted.value.get(), START);
    assert_eq!(mounted.changes.borrow().last(), Some(&START));
    assert_eq!(
        mounted
            .changes
            .borrow()
            .iter()
            .filter(|told| **told == START)
            .count(),
        1,
        "told once"
    );
    assert!(mounted.commits.borrow().is_empty());
}

#[test]
fn a_picker_accepted_is_one_commit_of_all_that_was_done_in_it() {
    let mut mounted = Mounted::new();
    mounted.open_picker();
    mounted.drag_area_and_let_go();
    mounted.drag_area_and_let_go();
    assert!(mounted.commits.borrow().is_empty());
    mounted.send(press(690.0, 590.0));
    mounted.send(release(690.0, 590.0));
    assert_eq!(*mounted.commits.borrow(), [(START, mounted.value.get())]);
}

#[test]
fn escape_while_dragging_in_the_picker_ends_the_drag_and_leaves_it_open() {
    let mut mounted = Mounted::new();
    mounted.open_picker();
    mounted.drag_area_and_let_go();
    let first = mounted.value.get();
    let at = mounted.drag_area();
    mounted.send(named(NamedKey::Escape));
    mounted.send(release(at.0, at.1));
    assert_eq!(mounted.value.get(), first, "only the drag goes back");
    assert!(mounted.is_open());
}

#[test]
fn a_color_typed_is_one_commit_and_escape_gives_it_back() {
    let mut mounted = Mounted::new();
    mounted.click(Role::TextInput, "Fill");
    mounted.type_text("33669980");
    assert_eq!(mounted.value.get().to_rgba8(), [0x33, 0x66, 0x99, 0x80]);
    focus::clear();
    mounted.settle();
    let typed = mounted.value.get();
    assert_eq!(*mounted.commits.borrow(), [(START, typed)]);

    mounted.click(Role::TextInput, "Fill");
    mounted.type_text("ff0000");
    assert_ne!(mounted.value.get(), typed);
    mounted.send(named(NamedKey::Escape));
    assert_eq!(mounted.value.get(), typed);
    assert_eq!(mounted.commits.borrow().len(), 1);
}

#[test]
fn a_visit_that_types_nothing_and_a_picker_left_alone_change_nothing() {
    let mut mounted = Mounted::new();
    mounted.click(Role::TextInput, "Fill");
    mounted.open_picker();
    mounted.send(press(690.0, 590.0));
    mounted.send(release(690.0, 590.0));
    assert_eq!(mounted.value.get(), START);
    assert!(mounted.changes.borrow().is_empty());
    assert!(mounted.commits.borrow().is_empty());
}
