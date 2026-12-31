use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use telar::testing::{center, finger_tap};
use telar::{
    LayoutError, LayoutItem, LayoutStyle, NamedKey, Reactive, RwSignal, Template, Text, box_item,
    focus::{self, Role},
    signal,
};

use super::*;
use crate::collections::tree_view::tree_drag::TreeDrag;
use crate::{GivenName, NamePart, NameSource, NamedNode, TreeLabelProps, TreeNames, tree_label};

const REFUSAL: &str = "A name holds no slash";

/// A tree of files whose nodes are named in their rows, a name with a slash in it being refused, with what the application was told.
struct Files {
    tree: Mounted,
    items: RwSignal<Vec<Node>>,
    names: TreeNames<Arc<str>>,
    given: Rc<RefCell<Vec<GivenName<NamedNode<Arc<str>>>>>>,
    refused: Rc<RefCell<Vec<(String, String)>>>,
}

fn drawer() -> Vec<Node> {
    vec![
        node("docs", "docs").with_children([node("report", "report.pdf"), node("notes", "notes")]),
        node("license", "LICENSE"),
        node("readme", "readme.md"),
    ]
}

/// `nodes` with `change` made to the node `id`.
fn changed(nodes: &[Node], id: &str, change: &dyn Fn(&mut Node)) -> Vec<Node> {
    let at_each = nodes.iter().map(|node| {
        let mut node = node.clone();
        if let TreeChildren::Loaded(within) = &node.children {
            node.children = TreeChildren::Loaded(changed(within, id, change).into());
        }
        if &*node.id == id {
            change(&mut node);
        }
        node
    });
    at_each.collect()
}

/// Puts what `given` names into `items`, answering its key.
fn put(items: RwSignal<Vec<Node>>, given: &GivenName<NamedNode<Arc<str>>>) -> Arc<str> {
    match &given.of {
        NamedNode::Existing(id) => {
            items.update(|items| {
                *items = changed(items, id, &|node| node.label = given.name.as_str().into());
            });
            id.clone()
        }
        NamedNode::New { under, .. } => {
            let made = node(given.name.as_str(), given.name.as_str());
            match under {
                None => items.update(|items| items.push(made.clone())),
                Some(under) => items.update(|items| {
                    *items = changed(items, under, &|branch| {
                        let held = branch.child_nodes().iter().cloned();
                        let held: Vec<Node> = held.chain([made.clone()]).collect();
                        *branch = branch.clone().with_children(held);
                    });
                }),
            }
            made.id
        }
    }
}

impl Files {
    fn new(shape: impl FnOnce(Builder) -> Builder) -> Self {
        Self::of(drawer(), 400.0, shape)
    }

    fn of(nodes: Vec<Node>, height: f32, shape: impl FnOnce(Builder) -> Builder) -> Self {
        Self::answering(nodes, height, shape, |_| {})
    }

    /// The files, with `asked` run as the application is asked about a name.
    fn answering(
        nodes: Vec<Node>,
        height: f32,
        shape: impl FnOnce(Builder) -> Builder,
        asked: impl Fn(&GivenName<NamedNode<Arc<str>>>) + 'static,
    ) -> Self {
        let items = signal(nodes);
        let given = Rc::new(RefCell::new(Vec::new()));
        let refused = Rc::new(RefCell::new(Vec::new()));
        let (gives, refuses) = (Rc::clone(&given), Rc::clone(&refused));
        let names = TreeNames::new(
            move |name: GivenName<NamedNode<Arc<str>>>| {
                gives.borrow_mut().push(name.clone());
                asked(&name);
                match name.name.contains('/') {
                    true => Err(REFUSAL.to_string()),
                    false => Ok(put(items, &name)),
                }
            },
            move |name, why| refuses.borrow_mut().push((name.name, why)),
        );
        let tree = Mounted::shaped(Vec::new(), height, |props| {
            shape(props.items(Reactive::of(move || items.get())).names(names))
        });
        focus_newest_tree();
        let files = Self {
            tree,
            items,
            names,
            given,
            refused,
        };
        files.settle();
        files
    }

    fn settle(&self) {
        telar::testing::settle_motion();
        for _ in 0..4 {
            relayout_if_dirty();
            let _ = self.tree.tree.commands();
        }
    }

    fn rename(&mut self, id: &str, part: NamePart) {
        self.names.rename(&Arc::from(id), part);
        self.settle();
    }

    fn create(&mut self, under: Option<&str>, proposed: &str) {
        let under = under.map(Arc::from);
        let draft = node("a new one", proposed);
        self.names.create(under.as_ref(), draft, NamePart::Whole);
        self.settle();
    }

    fn nodes(&self) -> Vec<AccessNode> {
        self.settle();
        telar::inspect::snapshot(&self.tree.tree.commands())
    }

    /// The field a name is typed in, as a reader hears it.
    fn field(&self) -> Option<AccessNode> {
        self.nodes()
            .into_iter()
            .find(|node| node.role == Role::TextInput)
    }

    fn text(&self) -> Option<String> {
        let telar::Value::Text(text) = self.field()?.value? else {
            return None;
        };
        Some(text.to_string())
    }

    /// Types `text` over what is selected.
    fn write(&mut self, text: &str) {
        for c in text.chars() {
            self.tree.type_char(c);
        }
    }

    fn key(&mut self, key: NamedKey) {
        self.tree.key(key);
        self.settle();
    }

    fn told(&self) -> Vec<(String, NameSource)> {
        let given = self.given.borrow();
        given
            .iter()
            .map(|given| (given.name.clone(), given.source))
            .collect()
    }

    fn focused(&self) -> Option<String> {
        let focused = self.nodes().into_iter().find(|node| node.focused);
        focused.map(|node| node.name)
    }

    fn said(&self) -> Vec<String> {
        self.nodes()
            .into_iter()
            .filter(|node| node.role == Role::Status && !node.name.is_empty())
            .map(|node| node.name)
            .collect()
    }
}

fn typed(name: &str) -> (String, NameSource) {
    (name.to_string(), NameSource::Typed)
}

#[test]
fn a_node_is_renamed_in_its_row_by_what_is_typed_over_its_stem() {
    let mut files = Files::new(|props| props);
    files.rename("readme", NamePart::Stem);

    let field = files.field().expect("a field in the row");
    assert_eq!(field.name, "readme.md", "read under the node's name");
    assert!(field.focused);
    assert_eq!(files.text().as_deref(), Some("readme.md"));
    let row = files.tree.row("readme.md");
    assert!(row.rect.contains(field.rect.x, field.rect.y));
    assert_eq!(files.tree.selected(), None, "nothing is chosen");

    files.write("intro");
    assert_eq!(files.text().as_deref(), Some("intro.md"));
    files.key(NamedKey::Enter);
    assert_eq!(files.told(), [typed("intro.md")]);
    assert_eq!(
        files.given.borrow()[0].of,
        NamedNode::Existing("readme".into())
    );
    assert_eq!(files.tree.names(), ["docs", "LICENSE", "intro.md"]);
    assert_eq!(files.focused().as_deref(), Some("Components"));
    assert_eq!(pointed(&files.tree).as_deref(), Some("intro.md"));
}

#[test]
fn escape_gives_no_name_and_hands_the_keyboard_back_to_the_tree() {
    let mut files = Files::new(|props| props);
    files.rename("license", NamePart::Whole);
    files.write("COPYING");
    files.key(NamedKey::Escape);

    assert!(files.field().is_none());
    assert_eq!(files.told(), []);
    assert_eq!(files.tree.names(), ["docs", "LICENSE", "readme.md"]);
    assert_eq!(files.focused().as_deref(), Some("Components"));
    assert_eq!(pointed(&files.tree).as_deref(), Some("LICENSE"));
}

#[test]
fn a_name_left_as_it_was_or_blank_is_not_given() {
    let mut files = Files::new(|props| props);
    files.rename("license", NamePart::Whole);
    files.key(NamedKey::Enter);
    assert!(files.field().is_none());

    files.rename("license", NamePart::Whole);
    files.key(NamedKey::Backspace);
    files.write("  ");
    files.key(NamedKey::Enter);
    assert!(files.field().is_none());
    assert_eq!(files.told(), []);
    assert_eq!(files.tree.names(), ["docs", "LICENSE", "readme.md"]);
}

#[test]
fn a_name_refused_on_enter_leaves_the_field_open_and_says_why() {
    let mut files = Files::new(|props| props);
    files.rename("license", NamePart::Whole);
    files.write("a/b");
    files.key(NamedKey::Enter);

    let field = files.field().expect("the field stays");
    assert!(field.focused && field.invalid);
    assert_eq!(field.description.as_deref(), Some(REFUSAL));
    assert!(
        files.said().contains(&REFUSAL.to_string()),
        "{:?}",
        files.said()
    );
    assert!(
        telar::testing::find_text(&files.tree.tree, REFUSAL),
        "and is shown"
    );

    files.write("c");
    let field = files.field().expect("the field stays");
    assert!(!field.invalid, "a name typed since is not refused yet");
    assert!(!telar::testing::find_text(&files.tree.tree, REFUSAL));

    files.key(NamedKey::Enter);
    files.tree.click("docs");
    assert!(files.field().is_none());
    assert_eq!(
        files.told(),
        [typed("a/b"), typed("a/bc")],
        "each name is asked about once"
    );
    assert!(
        files.refused.borrow().is_empty(),
        "its reason was read at the field"
    );
}

#[test]
fn leaving_the_field_gives_the_name_and_a_press_on_another_row_chooses_that_row() {
    let mut files = Files::new(|props| props);
    files.rename("license", NamePart::Whole);
    files.write("COPYING");
    files.tree.click("readme.md");
    files.settle();

    assert!(files.field().is_none());
    assert_eq!(files.told(), [typed("COPYING")]);
    assert_eq!(files.tree.names(), ["docs", "COPYING", "readme.md"]);
    assert_eq!(files.tree.selected().as_deref(), Some("readme"));
    assert_eq!(pointed(&files.tree).as_deref(), Some("readme.md"));
}

#[test]
fn tab_out_of_the_field_gives_the_name() {
    let mut files = Files::new(|props| props);
    files.rename("license", NamePart::Whole);
    files.write("COPYING");
    files.key(NamedKey::Tab);
    assert!(files.field().is_none());
    assert_eq!(files.told(), [typed("COPYING")]);
}

#[test]
fn a_name_refused_as_the_field_is_left_closes_it_and_tells_the_application() {
    let mut files = Files::new(|props| props);
    files.rename("license", NamePart::Whole);
    files.write("a/b");
    files.tree.click("readme.md");
    files.settle();

    assert!(files.field().is_none());
    assert_eq!(files.tree.names(), ["docs", "LICENSE", "readme.md"]);
    assert_eq!(
        *files.refused.borrow(),
        [("a/b".to_string(), REFUSAL.to_string())]
    );
    assert_eq!(files.told(), [typed("a/b")]);
}

#[test]
fn a_dialog_opened_while_a_name_is_asked_about_keeps_the_keyboard_and_asks_no_second_time() {
    for name in ["COPYING", "a/b"] {
        let dialog = Rc::new(std::cell::Cell::new(None));
        let opens = Rc::clone(&dialog);
        let mut files = Files::answering(
            drawer(),
            400.0,
            |props| props,
            move |_| focus::request(opens.get().expect("a dialog")),
        );
        let _held = telar::testing::scoped(|| {
            crate::button(crate::ButtonProps::props().label("Replace").build()).unwrap()
        });
        let buttons = focus::exposed()
            .into_iter()
            .filter(|exposed| exposed.role == Role::Button);
        dialog.set(buttons.map(|exposed| exposed.id).max());
        files.rename("license", NamePart::Whole);
        files.write(name);
        files.key(NamedKey::Enter);
        assert_eq!(files.told(), [typed(name)]);
        assert_eq!(focus::current(), dialog.get(), "{name}");
        assert!(files.field().is_none(), "{name}");
    }
}

/// A key the node keeps once it is made, as a path worked out beforehand.
#[test]
fn a_node_made_under_the_key_it_was_proposed_with_becomes_an_ordinary_row() {
    let items = signal(drawer());
    let names = TreeNames::new(
        move |given: GivenName<NamedNode<Arc<str>>>| {
            items.update(|items| items.push(node("draft", given.name.as_str())));
            Ok(Arc::from("draft"))
        },
        |_, _| {},
    );
    let mut tree = Mounted::focused(Vec::new(), |props| {
        props.items(Reactive::of(move || items.get())).names(names)
    });
    names.create(None, node("draft", "draft"), NamePart::Whole);
    relayout_if_dirty();
    tree.key(NamedKey::Enter);
    assert_eq!(tree.names(), ["docs", "LICENSE", "readme.md", "draft"]);
    assert_eq!(pointed(&tree).as_deref(), Some("draft"));
    tree.key(NamedKey::Enter);
    assert_eq!(tree.selected().as_deref(), Some("draft"));
}

#[test]
fn a_node_not_made_yet_is_named_first_under_its_branch_which_opens() {
    let mut files = Files::new(|props| props);
    files.create(Some("docs"), "untitled.md");

    assert_eq!(files.tree.open(), ["docs"]);
    assert_eq!(
        files.tree.names(),
        [
            "docs",
            "untitled.md",
            "report.pdf",
            "notes",
            "LICENSE",
            "readme.md"
        ]
    );
    let row = files.tree.row("untitled.md").position.expect("a place");
    assert_eq!(
        (row.level.get(), row.position.get(), row.size.unwrap().get()),
        (2, 1, 3)
    );
    assert_eq!(files.text().as_deref(), Some("untitled.md"));
    assert_eq!(files.focused().as_deref(), Some("untitled.md"));

    files.write("plan.md");
    files.key(NamedKey::Enter);
    assert_eq!(files.told(), [typed("plan.md")]);
    let under = Some(Arc::from("docs"));
    assert!(
        matches!(&files.given.borrow()[0].of, NamedNode::New { under: at, .. } if *at == under)
    );
    assert_eq!(
        files.tree.names(),
        [
            "docs",
            "report.pdf",
            "notes",
            "plan.md",
            "LICENSE",
            "readme.md"
        ]
    );
    assert_eq!(files.focused().as_deref(), Some("Components"));
    assert_eq!(pointed(&files.tree).as_deref(), Some("plan.md"));
}

#[test]
fn escape_takes_away_the_row_of_a_node_not_made_yet() {
    let mut files = Files::new(|props| props);
    files.tree.click("readme.md");
    files.create(None, "untitled");
    assert_eq!(
        files.tree.names(),
        ["untitled", "docs", "LICENSE", "readme.md"]
    );
    files.key(NamedKey::Escape);
    assert_eq!(files.tree.names(), ["docs", "LICENSE", "readme.md"]);
    assert_eq!(files.told(), []);
    assert_eq!(pointed(&files.tree).as_deref(), Some("readme.md"));
}

#[test]
fn a_blank_name_makes_nothing() {
    for leaves in [false, true] {
        let mut files = Files::new(|props| props);
        files.create(None, "");
        assert_eq!(files.focused().as_deref(), Some("Name"));
        match leaves {
            true => files.tree.click("docs"),
            false => files.key(NamedKey::Enter),
        }
        assert!(files.field().is_none());
        assert_eq!(files.told(), []);
        assert_eq!(files.tree.names(), ["docs", "LICENSE", "readme.md"]);
    }
}

#[test]
fn the_application_is_told_a_proposed_name_nobody_touched_from_one_taken_or_typed() {
    let give = |write: &str, leaves: bool| {
        let mut files = Files::new(|props| props);
        files.create(None, "untitled");
        files.write(write);
        match leaves {
            true => files.tree.click("docs"),
            false => files.key(NamedKey::Enter),
        }
        files.told()
    };
    let untitled = |source| [("untitled".to_string(), source)];
    assert_eq!(give("", true), untitled(NameSource::Untouched));
    assert_eq!(give("", false), untitled(NameSource::Accepted));
    assert_eq!(give("untitled", true), untitled(NameSource::Typed));
}

#[test]
fn the_keys_pressed_in_the_field_leave_the_tree_alone() {
    let (heard, picked) = (Rc::new(RefCell::new(0)), Rc::new(RefCell::new(0)));
    let (hears, picks) = (Rc::clone(&heard), Rc::clone(&picked));
    let mut files = Files::new(move |props| {
        props
            .on_key(move |_| {
                *hears.borrow_mut() += 1;
                false
            })
            .on_change(move |_| *picks.borrow_mut() += 1)
    });
    files.rename("docs", NamePart::Whole);
    files.write("re");
    for key in [
        NamedKey::ArrowRight,
        NamedKey::ArrowLeft,
        NamedKey::ArrowDown,
        NamedKey::ArrowUp,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::PageDown,
        NamedKey::PageUp,
        NamedKey::Space,
    ] {
        files.key(key.clone());
        assert_eq!(files.focused().as_deref(), Some("docs"), "{key:?}");
    }
    assert_eq!(files.text().as_deref(), Some("re "));
    assert_eq!((*heard.borrow(), *picked.borrow()), (0, 0));
    assert!(files.tree.open().is_empty());
}

#[test]
fn a_press_in_the_field_puts_the_caret_and_neither_chooses_the_row_nor_activates_it() {
    let mut files = Files::new(|props| props);
    files.rename("docs", NamePart::Whole);
    let (x, y) = center(files.field().expect("a field").rect);
    for count in [PressCount::ONE, PressCount::new(2).unwrap()] {
        files.tree.send(counted_press(x, y, count));
        files.tree.send(release(x, y));
    }
    for event in finger_tap(x, y) {
        files.tree.send(event);
    }
    assert!(files.field().expect("the field stays").focused);
    assert_eq!(files.tree.selected(), None);
    assert!(files.tree.picked.borrow().is_empty() && files.tree.open().is_empty());
}

#[test]
fn a_row_far_down_a_shut_branch_is_brought_into_view_to_be_renamed_and_kept_there() {
    let height = row_height() * 10.0;
    let nodes = vec![node("top", "Top").with_children(forest(40, 40))];
    let mut files = Files::of(nodes, height, |props| props);
    files.rename("30/20", NamePart::Whole);
    assert!(
        shows(&files.tree, "Node 30/20", height),
        "{:?}",
        files.tree.names()
    );
    files.write("Moved");

    files.tree.wheel(20_000.0);
    assert!(!shows(&files.tree, "Node 30/20", height));
    assert_eq!(
        files.text().as_deref(),
        Some("Moved"),
        "scrolled away, it keeps what is typed"
    );
    files.key(NamedKey::Enter);
    assert_eq!(files.told(), [typed("Moved")]);
    assert!(
        shows(&files.tree, "Moved", height),
        "{:?}",
        files.tree.names()
    );
}

#[test]
fn a_row_that_goes_takes_its_field_with_it_and_gives_no_name() {
    let mut files = Files::new(|props| props);
    files.rename("report", NamePart::Whole);
    files.write("draft");
    files.items.update(|items| {
        items.remove(0);
    });
    files.settle();
    assert!(files.field().is_none());
    assert_eq!(files.told(), []);
    files.items.set(drawer());
    assert!(
        files.field().is_none(),
        "nor does it come back with the row"
    );
}

#[test]
fn a_node_no_tree_has_opens_nothing() {
    let mut files = Files::new(|props| props);
    files.rename("gone", NamePart::Whole);
    files.items.update(|items| items.push(node("gone", "gone")));
    assert!(files.field().is_none(), "nor once it comes");
    assert_eq!(files.focused().as_deref(), Some("Components"));
}

#[test]
fn asking_for_another_node_gives_the_name_being_typed() {
    let mut files = Files::new(|props| props);
    files.rename("license", NamePart::Whole);
    files.write("COPYING");
    files.rename("readme", NamePart::Stem);
    assert_eq!(files.told(), [typed("COPYING")]);
    assert_eq!(files.focused().as_deref(), Some("readme.md"));
}

#[test]
fn a_drag_in_the_field_selects_its_text_and_carries_no_row() {
    let session = DragSession::<Arc<str>>::new();
    let dropped = Rc::new(RefCell::new(0));
    let drops = Rc::clone(&dropped);
    let drag = TreeDrag::new(
        &session,
        |node: &Node| Some(node.id.clone()),
        |_: &Arc<str>, _: &TreeTarget<Arc<str>>| true,
        move |_, _| *drops.borrow_mut() += 1,
    );
    let mut files = Files::new(|props| props.drag(drag));
    files.rename("license", NamePart::Whole);
    files.key(NamedKey::End);
    let field = files.field().expect("a field");
    let (_, y) = center(field.rect);
    let start = f64::from(field.rect.x);
    files.tree.send(press(start, y));
    files.tree.send(moved(start + 60.0, y));
    files.tree.send(moved(start + 60.0, y + 60.0));
    files.tree.send(release(start + 60.0, y + 60.0));
    let selection = files.field().expect("the field stays").selection;
    assert!(
        selection.is_some_and(|at| at.anchor != at.focus),
        "{selection:?}"
    );
    assert_eq!(*dropped.borrow(), 0);
}

#[test]
fn no_menu_of_the_row_is_asked_for_from_the_field() {
    let items = signal(drawer());
    let names = TreeNames::new(|_| Err(String::new()), |_, _| {});
    let mut tree = Mounted::placed(
        Vec::new(),
        400.0,
        |props| props.items(Reactive::of(move || items.get())).names(names),
        true,
    );
    names.rename(&Arc::from("license"), NamePart::Whole);
    relayout_if_dirty();
    let nodes = telar::inspect::snapshot(&tree.tree.commands());
    let field = nodes.iter().find(|node| node.role == Role::TextInput);
    let (x, y) = center(field.expect("a field").rect);
    tree.send(secondary(true, x, y));
    tree.send(secondary(false, x, y));
    tree.key(NamedKey::ContextMenu);
    assert!(tree.asked.borrow().is_empty());
    assert_eq!(menus(), 0);
    assert_eq!(focused(&tree).as_deref(), Some("LICENSE"));
}

#[test]
fn a_node_is_named_under_a_branch_still_loading_and_goes_if_the_load_fails() {
    let open = |fails: bool| {
        let names = TreeNames::new(|_| Ok(Arc::from("new")), |_, _| {});
        let mut loading = loading_with(|props| props.names(names));
        loading.failing.set(fails);
        names.create(
            Some(&Arc::from("later")),
            node("new", "new"),
            NamePart::Whole,
        );
        relayout_if_dirty();
        assert_eq!(loading.tree.names(), ["Later", "new", "About"]);
        assert_eq!(focused(&loading.tree).as_deref(), Some("new"));
        loading.come_back();
        loading.tree.names()
    };
    assert_eq!(open(false), ["Later", "new", "A", "B", "About"]);
    assert_eq!(open(true), ["Later", "About"]);
}

#[test]
fn a_tree_taken_off_the_screen_lets_go_of_the_name_being_typed() {
    let names = TreeNames::<Arc<str>>::new(|_| panic!("no name is given"), |_, _| {});
    let mount = || Mounted::focused(drawer(), |props| props.names(names));
    let tree = mount();
    names.rename(&Arc::from("license"), NamePart::Whole);
    relayout_if_dirty();
    assert_eq!(focused(&tree).as_deref(), Some("LICENSE"));
    drop(tree);
    assert_eq!(focused(&mount()).as_deref(), Some("Components"));
}

fn said(words: String) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = Text::declaring(move || words.clone(), LayoutStyle::new(), |text| text)?;
    Ok(box_item(text))
}

fn icon_and_label() -> Template<Node> {
    Template::new(|node: Node| {
        let icon = said(format!("[{}]", node.id))?;
        Ok(vec![icon, tree_label(TreeLabelProps {})?])
    })
}

#[test]
fn a_row_the_application_draws_keeps_what_stands_beside_its_label() {
    let mut files = Files::new(|props| props.row(icon_and_label()));
    let drawn = |files: &Files, words: &str| telar::testing::find_text(&files.tree.tree, words);
    assert!(drawn(&files, "[license]") && drawn(&files, "LICENSE"));
    files.rename("license", NamePart::Whole);
    assert_eq!(files.focused().as_deref(), Some("LICENSE"));
    assert!(drawn(&files, "[license]"));

    files.items.update(|items| {
        *items = changed(items, "license", &|node| {
            node.detail = Some("changed".into())
        });
    });
    files.write("COPYING");
    assert_eq!(
        files.text().as_deref(),
        Some("COPYING"),
        "a node told again keeps its field"
    );
    files.key(NamedKey::Enter);
    assert!(drawn(&files, "[license]") && drawn(&files, "COPYING"));
}

#[test]
fn a_row_drawn_without_its_label_gives_its_whole_place_to_the_field() {
    let row = Template::one(|node: Node| said(format!("<{}>", node.label)));
    let mut files = Files::new(|props| props.row(row));
    files.rename("license", NamePart::Whole);
    assert!(files.field().expect("a field").focused);
    assert!(!telar::testing::find_text(&files.tree.tree, "<LICENSE>"));
    files.key(NamedKey::Escape);
    assert!(telar::testing::find_text(&files.tree.tree, "<LICENSE>"));
}

#[test]
fn a_tree_with_no_nodes_shows_the_row_of_the_first_one_named() {
    let mut files = Files::of(Vec::new(), 400.0, |props| props);
    assert_eq!(statuses(&files.tree.tree), ["Nothing to show"]);
    files.create(None, "first");
    assert_eq!(files.tree.names(), ["first"]);
    files.key(NamedKey::Enter);
    assert_eq!(files.told(), [("first".to_string(), NameSource::Accepted)]);
    assert_eq!(pointed(&files.tree).as_deref(), Some("first"));
}

#[test]
fn a_tree_grid_renames_in_the_cell_of_its_node() {
    let action = Template::one(|node: Node| {
        crate::button(
            crate::ButtonProps::props()
                .label(format!("Remove {}", node.label))
                .build(),
        )
    });
    let mut files = Files::new(|props| props.action(action));
    files.rename("license", NamePart::Whole);
    files.write("COPYING");
    files.key(NamedKey::Enter);
    assert_eq!(files.told(), [typed("COPYING")]);
    assert_eq!(pointed(&files.tree).as_deref(), Some("COPYING"));

    files.create(None, "new");
    let actions = files.nodes().into_iter();
    let named: Vec<String> = actions
        .filter(|node| node.role == Role::Button)
        .map(|node| node.name)
        .collect();
    assert!(!named.contains(&"Remove new".to_string()), "{named:?}");
}
