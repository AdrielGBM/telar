//! An application's own data as a menu's rows, written with the public paths alone.

use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{
    Scoped, center, drawn_text, find_text, install_test_face, lay_out, press, release, route,
    scoped, settle_motion,
};
use telar::{
    Children, ComponentList, Container, Reactive, Tone, box_item, relayout_if_dirty, signal,
    use_membership,
};
use telar_components::{
    ContextMenuContext, ContextMenuProps, ItemProps, MenuPlace, NoKey, Rows, SeparatorProps,
    SubmenuProps, context_menu, item, separator, submenu,
};

#[derive(Clone)]
enum MenuEntry {
    Row {
        label: String,
        hint: String,
        act: Rc<dyn Fn()>,
        enabled: bool,
        tone: Tone,
    },
    Sub {
        label: String,
        entries: Vec<MenuEntry>,
    },
    Separator,
}

impl MenuEntry {
    fn declare(self) -> Rows<NoKey> {
        match self {
            MenuEntry::Row {
                label,
                hint,
                act,
                enabled,
                tone,
            } => {
                let props = ItemProps::props()
                    .label(label)
                    .disabled(!enabled)
                    .tone(tone)
                    .on_press(move |_| act());
                match hint.is_empty() {
                    true => Rows::row(props.build(), item),
                    false => Rows::row(props.detail(hint).build(), item),
                }
            }
            MenuEntry::Sub { label, entries } => Rows::row(
                SubmenuProps::props()
                    .label(label)
                    .children(rows(entries))
                    .build(),
                submenu,
            ),
            MenuEntry::Separator => Rows::row(SeparatorProps::props().build(), separator),
        }
    }
}

fn rows(entries: Vec<MenuEntry>) -> Rows<NoKey> {
    entries.into_iter().map(MenuEntry::declare).collect()
}

type Said = Rc<RefCell<Vec<String>>>;

fn row(said: &Said, label: &str, hint: &str, enabled: bool) -> MenuEntry {
    let (said, picked) = (Rc::clone(said), label.to_string());
    MenuEntry::Row {
        label: label.to_string(),
        hint: hint.to_string(),
        act: Rc::new(move || said.borrow_mut().push(picked.clone())),
        enabled,
        tone: Tone::Ink,
    }
}

fn settle(tree: &ComponentList) {
    settle_motion();
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

fn opened<K: telar_components::RowKey>(
    props: impl FnOnce(Children) -> ContextMenuProps<K>,
) -> Scoped<ComponentList> {
    install_test_face();
    telar::backend::set_surface_size(telar::Size::new(800.0, 600.0));
    telar::reset_layout_runtime();
    let target = Children::one(|| {
        use_membership::<ContextMenuContext>()
            .expect("a context menu's target")
            .ask(MenuPlace::At((40.0, 30.0)));
        Ok(box_item(Container::column(Vec::new())?))
    });
    let tree = scoped(|| {
        let menu = context_menu(props(target)).unwrap();
        lay_out(menu.layout_node(), 800.0, 600.0);
        ComponentList::new(menu)
    });
    settle(&tree);
    tree
}

fn click(tree: &mut Scoped<ComponentList>, text: &str) {
    let drawn = drawn_text(tree, text).unwrap_or_else(|| panic!("\"{text}\" is shown"));
    let (x, y) = center(drawn.rect);
    route(tree, &press(x, y));
    route(tree, &release(x, y));
    settle(tree);
}

fn editor_menu(said: &Said) -> Scoped<ComponentList> {
    let entries = vec![
        row(said, "Copy", "Ctrl+C", true),
        MenuEntry::Separator,
        row(said, "Paste", "", false),
        MenuEntry::Sub {
            label: "History".to_string(),
            entries: vec![row(said, "Undo", "", true)],
        },
    ];
    opened(|target| {
        ContextMenuProps::props()
            .target(target)
            .children(rows(entries))
            .build()
    })
}

#[test]
fn rows_built_from_data_show_in_a_menu() {
    let tree = editor_menu(&Said::default());

    for text in ["Copy", "Ctrl+C", "Paste", "History"] {
        assert!(find_text(&tree, text), "{text} is shown");
    }
    assert!(!find_text(&tree, "Undo"), "a submenu's rows wait for it");
}

#[test]
fn a_submenu_built_from_data_opens_with_its_own_rows_and_answers() {
    let said = Said::default();
    let mut tree = editor_menu(&said);

    click(&mut tree, "History");
    click(&mut tree, "Undo");

    assert_eq!(*said.borrow(), ["Undo"]);
    assert!(!find_text(&tree, "Copy"), "the whole menu closed");
}

#[test]
fn picking_a_row_built_from_data_runs_its_handler() {
    let said = Said::default();
    let mut tree = editor_menu(&said);

    click(&mut tree, "Copy");

    assert_eq!(*said.borrow(), ["Copy"]);
    assert!(!find_text(&tree, "Paste"), "the menu closed");
}

#[test]
fn a_disabled_row_built_from_data_does_not_answer() {
    let said = Said::default();
    let mut tree = editor_menu(&said);

    click(&mut tree, "Paste");

    assert!(said.borrow().is_empty(), "{:?}", said.borrow());
    assert!(find_text(&tree, "Paste"), "the menu stays open");
}

#[test]
fn a_keyed_row_built_from_data_tells_its_key() {
    let said = Said::default();
    let told = Rc::clone(&said);
    let fruit: Rows<String> = ["Pear", "Fig"]
        .into_iter()
        .map(|name| {
            let props = ItemProps::props().key(name.to_lowercase()).label(name);
            Rows::row(props.build(), item)
        })
        .collect();
    let mut tree = opened(|target| {
        ContextMenuProps::props()
            .target(target)
            .on_activate(move |key: String| told.borrow_mut().push(key))
            .children(fruit)
            .build()
    });

    click(&mut tree, "Fig");

    assert_eq!(*said.borrow(), ["fig"]);
}

#[test]
fn a_row_built_from_data_follows_the_state_its_label_reads() {
    let unread = signal(1);
    let labels = [
        Reactive::of(move || format!("Inbox {}", unread.get())),
        Reactive::of(|| "Sent".to_string()),
    ];
    let rows: Rows<NoKey> = labels
        .into_iter()
        .map(|label| Rows::row(ItemProps::props().label(label).build(), item))
        .collect();
    let tree = opened(|target| {
        ContextMenuProps::props()
            .target(target)
            .children(rows)
            .build()
    });

    unread.set(2);
    settle(&tree);

    assert!(find_text(&tree, "Inbox 2"));
    assert!(!find_text(&tree, "Inbox 1"));
    assert!(find_text(&tree, "Sent"));
}
