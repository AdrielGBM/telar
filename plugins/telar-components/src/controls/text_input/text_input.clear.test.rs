use std::cell::RefCell;

use telar::testing::{center, key_with, lay_out, named, press, release, route};
use telar::{
    AccessNode, ComponentList, DrawCommand, Event, NamedKey, Role, focus, relayout_if_dirty,
};

use crate::controls::text_input::text_input::*;
use std::rc::Rc;
use telar::{Children, Key, ModifiersState, RwSignal, signal};

const SEARCH: &str = "Search";

struct Mounted {
    tree: ComponentList,
    value: RwSignal<String>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Mounted {
    /// A text input for a query: the glass as its `leading`, its label hidden, "Search" as its placeholder, and cleared through `on_clear`.
    fn new(props: TextInputPropsBuilder<telar::Reactive<String>>) -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        let value = signal(String::new());
        let log = Rc::new(RefCell::new(Vec::new()));
        let (submitted, cleared) = (log.clone(), log.clone());
        let item = text_input(
            props
                .label_hidden(true)
                .value(value)
                .placeholder(SEARCH)
                .leading(Children::one(|| {
                    crate::glyph(
                        crate::GlyphProps::props()
                            .shape(crate::Mark::Search)
                            .build(),
                    )
                }))
                .on_submit(move || {
                    submitted
                        .borrow_mut()
                        .push(format!("submit {}", value.get()))
                })
                .on_clear(move || cleared.borrow_mut().push("clear".into()))
                .build(),
        )
        .unwrap();
        lay_out(item.layout_node(), 400.0, 200.0);
        let tree = ComponentList::new(item);
        let mut mounted = Self { tree, value, log };
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn read(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn node(&self, role: Role) -> Option<AccessNode> {
        self.read().into_iter().find(|node| node.role == role)
    }

    fn field(&self) -> AccessNode {
        self.node(Role::TextInput).expect("a text input")
    }

    fn focus_field(&mut self) {
        let at = center(self.field().rect);
        self.send(press(at.0, at.1));
        self.send(release(at.0, at.1));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.send(key_with(Key::Char(c), Default::default()));
        }
    }

    fn marks(&self) -> usize {
        self.tree
            .commands()
            .iter()
            .filter(|command| matches!(command, DrawCommand::Path { .. }))
            .count()
    }
}

#[test]
fn an_empty_query_input_is_called_by_its_hidden_label_and_shows_only_its_glass() {
    let mounted = Mounted::new(TextInputProps::props().label(SEARCH));
    assert_eq!(mounted.field().name, "Search");
    assert!(telar::testing::find_text(&mounted.tree, "Search"));
    assert_eq!(mounted.marks(), 1, "the magnifying glass");
    assert!(mounted.node(Role::Button).is_none(), "nothing to clear yet");
}

#[test]
fn a_query_brings_a_clear_button_that_empties_the_input_and_keeps_the_keyboard_there() {
    let mut mounted = Mounted::new(TextInputProps::props().label("Find files"));
    mounted.focus_field();
    mounted.type_text("main");
    assert_eq!(mounted.value.get(), "main");
    let clear = mounted.node(Role::Button).expect("a clear button");
    assert_eq!(clear.name, "Clear");
    assert_eq!(mounted.marks(), 2, "the glass and the cross");

    let at = center(clear.rect);
    mounted.send(press(at.0, at.1));
    mounted.send(release(at.0, at.1));
    assert_eq!(mounted.value.get(), "");
    assert_eq!(*mounted.log.borrow(), ["clear"]);
    assert!(mounted.node(Role::Button).is_none());
    assert_eq!(
        focus::current().map(telar::AccessId::own),
        mounted.field().id
    );
}

#[test]
fn the_clear_button_is_no_tab_stop_and_a_reader_presses_it_by_its_name() {
    let mut mounted = Mounted::new(TextInputProps::props().label(SEARCH));
    mounted.focus_field();
    mounted.type_text("main");
    let stops: Vec<Role> = focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(stops, [Role::TextInput], "Tab reaches the line alone");
    let clear = mounted
        .node(Role::Button)
        .expect("a reader finds the clear button");
    assert_eq!(clear.name, "Clear");
    let id = clear.id.expect("a control").id;
    assert!(focus::perform(id, focus::AccessAction::Activate));
    mounted.settle();
    assert_eq!(mounted.value.get(), "");
    assert_eq!(*mounted.log.borrow(), ["clear"]);
    assert_eq!(
        focus::current().map(telar::AccessId::own),
        mounted.field().id,
        "the keyboard stays in the line"
    );
}

#[test]
fn escape_clears_a_query_and_only_then_lets_the_input_go() {
    let mut mounted = Mounted::new(TextInputProps::props().label(SEARCH));
    mounted.focus_field();
    mounted.type_text("kite");
    mounted.send(named(NamedKey::Escape));
    assert_eq!(mounted.value.get(), "");
    assert_eq!(*mounted.log.borrow(), ["clear"]);
    assert_eq!(
        focus::current().map(telar::AccessId::own),
        mounted.field().id,
        "the first Escape only clears"
    );
    mounted.send(named(NamedKey::Escape));
    assert_ne!(
        focus::current().map(telar::AccessId::own),
        mounted.field().id,
        "with nothing to clear, Escape leaves the input"
    );
}

#[test]
fn enter_submits_the_query_as_it_stands() {
    let mut mounted = Mounted::new(TextInputProps::props().label(SEARCH));
    mounted.focus_field();
    mounted.type_text("telar");
    mounted.send(named(NamedKey::Enter));
    assert_eq!(*mounted.log.borrow(), ["submit telar"]);
}

#[test]
fn a_list_under_the_input_hears_its_keys_first() {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = heard.clone();
    let mut mounted = Mounted::new(TextInputProps::props().label(SEARCH).on_key(Rc::new(
        move |key: &Key, _modifiers: ModifiersState| {
            sink.borrow_mut().push(format!("{key:?}"));
            matches!(key, Key::Named(NamedKey::ArrowDown | NamedKey::Escape))
        },
    )));
    mounted.focus_field();
    mounted.type_text("a");
    mounted.send(named(NamedKey::ArrowDown));
    mounted.send(named(NamedKey::Escape));
    assert_eq!(heard.borrow().len(), 3);
    assert_eq!(
        mounted.value.get(),
        "a",
        "the list took Escape, so nothing was cleared"
    );
}

#[test]
fn the_focus_id_is_published_and_requesting_it_focuses_the_line() {
    let published = signal(None);
    let _mounted = Mounted::new(
        TextInputProps::props()
            .label(SEARCH)
            .track_focus_id(published),
    );
    let id = published.get().expect("the input publishes its id");
    focus::request(id);
    assert!(focus::text_entry_focused());
}

#[test]
fn an_input_without_on_clear_keeps_its_text_and_draws_no_clear_button() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let value = signal(String::from("kite"));
    let item = text_input(TextInputProps::props().label(SEARCH).value(value).build()).unwrap();
    lay_out(item.layout_node(), 400.0, 200.0);
    let mut tree = ComponentList::new(item);
    let read = |tree: &ComponentList| telar::inspect::snapshot(&tree.commands());
    assert!(read(&tree).iter().all(|node| node.role != Role::Button));
    let line = read(&tree)
        .into_iter()
        .find(|node| node.role == Role::TextInput)
        .expect("the input is read");
    let at = center(line.rect);
    route(&mut tree, &press(at.0, at.1));
    route(&mut tree, &release(at.0, at.1));
    route(&mut tree, &named(NamedKey::Escape));
    assert_eq!(value.get(), "kite");
}
