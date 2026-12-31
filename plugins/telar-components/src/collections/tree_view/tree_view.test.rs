use std::cell::RefCell;
use std::time::Duration;

use telar::backend::drain_tasks;
use telar::testing::{
    advance_time, counted_press, key_with, lay_out, moved, named, press, release, route,
};
use telar::{
    AccessNode, ComponentList, Container, Delivery, DragItem, DragSession, Event, LayoutItem,
    LayoutStyle, ModifiersState, PressCount, RowAlign, StyledContainer, Text, box_item,
    focus::Role, relayout_if_dirty,
};

use super::super::tree_drag::{TreeDrag, TreeTarget};
use super::*;
use crate::collections::rows_handle::RowsHandle;
use crate::collections::tree_view::tree_view::{TreeViewProps, TreeViewPropsBuilder, tree_view};
use crate::shared::selection::Selection;

fn row_height() -> f32 {
    TreeViewTokens::current().row_height(ControlSize::Regular)
}

type Node = TreeNode<Arc<str>>;
type Builder = TreeViewPropsBuilder<Arc<str>, telar::Reactive<String>>;

fn node(id: impl Into<Arc<str>>, label: impl Into<Arc<str>>) -> Node {
    TreeNode::new(id.into(), label)
}

fn catalog() -> Vec<Node> {
    vec![
        node("inputs", "Inputs").with_children([
            node("button", "Button").with_children([
                node("button/primary", "Primary"),
                node("button/ghost", "Ghost"),
            ]),
            node("checkbox", "Checkbox").with_detail("new"),
        ]),
        node("layout", "Layout").with_children([node("stack", "Stack")]),
        node("about", "About"),
    ]
}

fn ids(rows: &ShownRows<Arc<str>>) -> Vec<&str> {
    rows.iter().map(|row| &*row.node.id).collect()
}

fn set(ids: &[&str]) -> HashSet<Arc<str>> {
    ids.iter().map(|id| Arc::from(*id)).collect()
}

fn sorted<'a>(set: impl IntoIterator<Item = &'a Arc<str>>) -> Vec<String> {
    let mut ids: Vec<String> = set.into_iter().map(|id| id.to_string()).collect();
    ids.sort();
    ids
}

struct Mounted {
    tree: telar::testing::Scoped<ComponentList>,
    selected: RwSignal<Option<Arc<str>>>,
    expanded: RwSignal<HashSet<Arc<str>>>,
    picked: Rc<RefCell<Vec<String>>>,
    asked: Rc<RefCell<Vec<Node>>>,
}

impl Mounted {
    fn new(items: Vec<Node>, height: f32) -> Self {
        Self::shaped(items, height, |props| props)
    }

    fn shaped(items: Vec<Node>, height: f32, shape: impl FnOnce(Builder) -> Builder) -> Self {
        Self::placed(items, height, shape, false)
    }

    fn focused(items: Vec<Node>, shape: impl FnOnce(Builder) -> Builder) -> Self {
        let mounted = Self::shaped(items, 400.0, shape);
        focus_newest_tree();
        mounted
    }

    /// A tree in the target of a context menu of one row, which its rows open.
    fn in_a_menu(items: Vec<Node>) -> Self {
        let mounted = Self::placed(items, 400.0, |props| props, true);
        focus_newest_tree();
        mounted
    }

    fn placed(
        items: Vec<Node>,
        height: f32,
        shape: impl FnOnce(Builder) -> Builder,
        in_a_menu: bool,
    ) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::testing::reset_keyboard();
        focus::clear();
        let selected = signal(None);
        let expanded = signal(HashSet::new());
        let picked = Rc::new(RefCell::new(Vec::new()));
        let sink = picked.clone();
        let asked = Rc::new(RefCell::new(Vec::new()));
        let asking = asked.clone();
        let props = shape(
            TreeViewProps::props()
                .items(items)
                .selection(selected)
                .expanded(expanded)
                .on_activate(move |id| sink.borrow_mut().push(id.to_string()))
                .on_context(move |node| asking.borrow_mut().push(node))
                .label("Components"),
        )
        .build();
        let tree = telar::testing::scoped(|| {
            let item = match in_a_menu {
                false => tree_view(props).unwrap(),
                true => {
                    let tree = std::cell::Cell::new(Some(props));
                    crate::context_menu(
                        crate::ContextMenuProps::props()
                            .target(telar::Children::one(move || {
                                tree_view(tree.take().expect("the tree is placed once"))
                            }))
                            .children(crate::test_support::menu_items(&["Rename"]))
                            .build(),
                    )
                    .unwrap()
                }
            };
            lay_out(item.layout_node(), 240.0, height);
            ComponentList::new(telar::WindowRoot::new(item))
        });
        let _ = tree.commands();
        Self {
            tree,
            selected,
            expanded,
            picked,
            asked,
        }
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn key(&mut self, key: NamedKey) {
        self.send(named(key));
    }

    fn keys(&mut self, keys: &[NamedKey]) {
        for key in keys {
            self.key(key.clone());
        }
    }

    fn held(&mut self, key: NamedKey, modifiers: ModifiersState) {
        self.send(Event::ModifiersChanged { modifiers });
        self.send(key_with(Key::Named(key), modifiers));
        self.send(Event::ModifiersChanged {
            modifiers: ModifiersState::default(),
        });
    }

    fn type_char(&mut self, c: char) {
        self.send(key_with(Key::Char(c), Default::default()));
    }

    fn rows(&self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::TreeItem)
            .collect()
    }

    fn names(&self) -> Vec<String> {
        self.rows().into_iter().map(|row| row.name).collect()
    }

    fn row(&self, name: &str) -> AccessNode {
        self.rows()
            .into_iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("no row {name:?} among {:?}", self.names()))
    }

    /// Clicks the row a reader calls `name`, holding `modifiers`.
    fn click_holding(&mut self, name: &str, modifiers: ModifiersState) {
        self.click_counted(name, PressCount::ONE, modifiers);
    }

    /// A click on the row `name` with `modifiers` held, its press counted as press `count` of a run.
    fn click_counted(&mut self, name: &str, count: PressCount, modifiers: ModifiersState) {
        let (x, y) = telar::testing::center(self.row(name).rect);
        self.send(Event::ModifiersChanged { modifiers });
        self.send(counted_press(x, y, count));
        self.send(release(x, y));
        self.send(Event::ModifiersChanged {
            modifiers: ModifiersState::default(),
        });
    }

    fn click(&mut self, name: &str) {
        self.click_holding(name, ModifiersState::default());
    }

    fn selected(&self) -> Option<String> {
        self.selected.get().as_deref().map(str::to_string)
    }

    fn open(&self) -> Vec<String> {
        sorted(&self.expanded.get())
    }
}

fn shift() -> ModifiersState {
    ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    }
}

fn alt() -> ModifiersState {
    ModifiersState {
        is_alt: true,
        ..ModifiersState::default()
    }
}

fn primary() -> ModifiersState {
    match telar::keyboard_convention() {
        telar::KeyboardConvention::Mac => ModifiersState {
            is_meta: true,
            ..ModifiersState::default()
        },
        telar::KeyboardConvention::Pc => ModifiersState {
            is_ctrl: true,
            ..ModifiersState::default()
        },
    }
}

/// Tab onto the tree this test built, which need not be the first in the order: a widget a test is done with stays registered.
fn focus_newest_tree() {
    let tree = focus::exposed()
        .into_iter()
        .filter(|exposed| matches!(exposed.role, Role::Tree | Role::TreeGrid))
        .map(|exposed| exposed.id)
        .max()
        .expect("a tree is on screen");
    focus::request(tree);
}

/// The name of the row a focused tree points a reader at, or `None` when it points at none.
fn pointed(tree: &Mounted) -> Option<String> {
    let nodes = telar::inspect::snapshot(&tree.tree.commands());
    let focused = nodes
        .iter()
        .find(|node| matches!(node.role, Role::Tree | Role::TreeGrid) && node.focused)?;
    let row = focused.active_descendant?;
    nodes
        .iter()
        .find(|node| node.id == Some(row))
        .map(|node| node.name.clone())
}

fn cyrillic_a(modifiers: ModifiersState) -> Event {
    Event::KeyPressed(
        telar::KeyPress::typed(Key::Char('ф'))
            .with_modifiers(modifiers)
            .with_position(telar::KeyPosition::KeyA),
    )
}

#[test]
fn the_open_branches_decide_which_rows_show_and_where_each_sits() {
    let shut = shown_rows(&catalog(), &HashSet::new(), None);
    assert_eq!(ids(&shut), ["inputs", "layout", "about"]);

    let open = shown_rows(&catalog(), &set(&["inputs", "button", "stack"]), None);
    assert_eq!(
        ids(&open),
        [
            "inputs",
            "button",
            "button/primary",
            "button/ghost",
            "checkbox",
            "layout",
            "about"
        ],
        "a leaf named open shows nothing more, and a shut branch hides what it holds"
    );
    let ghost = &open[3];
    assert_eq!(ghost.position.level.get(), 3);
    assert_eq!(
        (
            ghost.position.position.get(),
            ghost.position.size.unwrap().get()
        ),
        (2, 2)
    );
    assert_eq!(ghost.parent, Some(1));
}

#[test]
fn a_branch_with_nothing_under_it_and_one_not_loaded_are_still_branches() {
    let empty = node("empty", "Empty").with_children([]);
    let unloaded = node("later", "Later").unloaded();
    assert!(empty.is_branch() && unloaded.is_branch());
    assert!(empty.child_nodes().is_empty() && unloaded.child_nodes().is_empty());
    assert!(!node("leaf", "Leaf").is_branch());
    assert_eq!(
        Node::branch_ids(&[empty, unloaded, node("leaf", "Leaf")]),
        [Arc::from("empty"), Arc::from("later")]
    );
}

#[test]
fn fill_puts_children_under_the_node_it_names_wherever_it_is() {
    let tree = vec![node("a", "A").with_children([node("b", "B").unloaded()])];
    let filled = TreeNode::fill(&tree, &Arc::from("b"), [node("c", "C")]);
    let b = &filled[0].child_nodes()[0];
    assert_eq!(
        b.children,
        TreeChildren::Loaded(Arc::from([node("c", "C")]))
    );
    assert_eq!(tree[0].child_nodes()[0].children, TreeChildren::Unloaded);
}

#[test]
fn a_branch_reads_checked_from_what_it_holds() {
    let states = CheckStates::of(&catalog(), &set(&["button/primary", "about"]));
    let state = |id: &str| states.get(&Arc::from(id));
    assert_eq!(state("button/primary"), Toggled::On);
    assert_eq!(state("button/ghost"), Toggled::Off);
    assert_eq!(state("button"), Toggled::Mixed);
    assert_eq!(
        state("inputs"),
        Toggled::Mixed,
        "mixed below is mixed above"
    );
    assert_eq!(state("layout"), Toggled::Off);
    assert_eq!(state("about"), Toggled::On);

    let states = CheckStates::of(&catalog(), &set(&["button/primary", "button/ghost"]));
    assert_eq!(states.get(&Arc::from("button")), Toggled::On);
    let states = CheckStates::of(
        &[node("empty", "Empty").with_children([])],
        &set(&["empty"]),
    );
    assert_eq!(
        states.get(&Arc::from("empty")),
        Toggled::On,
        "a branch holding nothing reads its own place in the set"
    );
}

#[test]
fn checking_a_branch_checks_everything_under_it_and_the_branches_above_follow() {
    let checked = signal(set(&["button/primary"]));
    let mut tree = Mounted::focused(catalog(), |props| props.checked(checked));
    tree.expanded.set(set(&["inputs", "button"]));
    tree.key(NamedKey::ArrowDown);
    tree.key(NamedKey::Space);
    assert_eq!(
        sorted(&checked.get()),
        ["button", "button/ghost", "button/primary"],
        "a mixed branch is checked, and what it holds with it"
    );
    assert_eq!(tree.row("Button").checked, Some(Toggled::On));
    assert_eq!(tree.row("Inputs").checked, Some(Toggled::Mixed));
    assert_eq!(tree.selected(), None, "Space checks rather than chooses");

    tree.keys(&[
        NamedKey::ArrowDown,
        NamedKey::ArrowDown,
        NamedKey::ArrowDown,
    ]);
    tree.key(NamedKey::Space);
    assert!(
        checked.get().contains("inputs"),
        "the last row checked under a branch checks the branch"
    );
    tree.key(NamedKey::Space);
    assert!(!checked.get().contains("inputs"));
    assert!(checked.get().contains("button"));
}

#[test]
fn a_tree_handed_no_checked_set_carries_no_checks() {
    let tree = Mounted::new(catalog(), 400.0);
    assert!(tree.rows().iter().all(|row| row.checked.is_none()));
}

#[test]
fn a_reader_hears_a_row_by_its_label_and_is_told_its_detail() {
    let tree = Mounted::new(catalog(), 400.0);
    tree.expanded.set(set(&["inputs"]));
    let checkbox = tree.row("Checkbox");
    assert_eq!(checkbox.description.as_deref(), Some("new"));
    assert_eq!(tree.row("Button").description, None);
}

#[test]
fn a_disabled_node_is_heard_disabled_passed_over_and_never_chosen_or_activated() {
    let items = vec![
        node("alpha", "Alpha"),
        node("beta", "Beta")
            .disabled(true)
            .with_children([node("inside", "Inside")]),
        node("gamma", "Gamma"),
    ];
    let mut tree = Mounted::focused(items, |props| props);
    assert!(!tree.row("Beta").enabled);
    assert!(tree.row("Alpha").enabled);
    tree.key(NamedKey::ArrowDown);
    assert_eq!(
        pointed(&tree).as_deref(),
        Some("Gamma"),
        "the cursor passes over it"
    );
    tree.click("Alpha");
    tree.click("Beta");
    tree.click("Beta");
    assert_eq!(
        tree.selected().as_deref(),
        Some("alpha"),
        "it is never chosen"
    );
    assert!(tree.picked.borrow().is_empty(), "nor activated");
    assert!(tree.open().is_empty(), "nor opened from its row");
    tree.type_char('b');
    assert_eq!(
        pointed(&tree).as_deref(),
        Some("Alpha"),
        "nor found by type-ahead"
    );
}

#[test]
fn enter_and_a_double_press_activate_a_node_and_one_press_only_chooses_it() {
    let mut tree = Mounted::focused(catalog(), |props| props);
    tree.click("About");
    assert_eq!(tree.selected().as_deref(), Some("about"));
    assert!(tree.picked.borrow().is_empty());
    tree.click_counted("About", PressCount::TWO, ModifiersState::default());
    assert_eq!(*tree.picked.borrow(), ["about"]);
    tree.key(NamedKey::Home);
    tree.key(NamedKey::Enter);
    assert_eq!(*tree.picked.borrow(), ["about", "inputs"]);
    assert_eq!(tree.selected().as_deref(), Some("inputs"));
}

/// What the statuses say now: nothing from one that is silent.
fn statuses(tree: &ComponentList) -> Vec<String> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::Status && !node.name.is_empty())
        .map(|node| node.name)
        .collect()
}

#[test]
fn a_tree_with_no_nodes_says_so_until_its_nodes_arrive() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let items = signal(Vec::<Node>::new());
    let item = tree_view(
        TreeViewProps::props()
            .items(Reactive::of(move || items.get()))
            .label("Components")
            .empty(crate::EmptyContent::new(|| {
                crate::EmptyStateProps::props()
                    .title("No components yet")
                    .build()
            }))
            .build(),
    )
    .unwrap();
    lay_out(item.layout_node(), 240.0, 300.0);
    let tree = ComponentList::new(item);
    let _ = tree.commands();
    assert_eq!(statuses(&tree), ["No components yet"]);
    assert!(
        focus::exposed()
            .iter()
            .any(|exposed| exposed.role == Role::Tree),
        "the tree is still there to focus"
    );
    items.set(catalog());
    relayout_if_dirty();
    let _ = tree.commands();
    assert!(statuses(&tree).is_empty(), "{:?}", statuses(&tree));
    let names: Vec<String> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::TreeItem)
        .map(|node| node.name)
        .collect();
    assert_eq!(names, ["Inputs", "Layout", "About"]);
}

#[test]
fn a_row_template_draws_each_row_from_its_node_and_the_row_keeps_its_name() {
    let tree = Mounted::shaped(catalog(), 400.0, |props| {
        props.row(Template::one(|node: Node| {
            let shown = format!("[{}]", node.label);
            let text = Text::declaring(move || shown.clone(), LayoutStyle::new(), |t| t)?;
            Ok(box_item(text))
        }))
    });
    let drawn: Vec<String> = tree
        .tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect();
    assert!(
        drawn.contains(&"[Inputs]".to_string()) && !drawn.contains(&"Inputs".to_string()),
        "{drawn:?}"
    );
    assert_eq!(tree.names(), ["Inputs", "Layout", "About"]);
}

#[test]
fn walking_the_rows_commits_nothing() {
    let mut tree = Mounted::focused(catalog(), |props| props);
    tree.keys(&[NamedKey::ArrowDown, NamedKey::End, NamedKey::Home]);
    assert_eq!(tree.selected(), None);
    assert!(tree.picked.borrow().is_empty());
}

#[test]
fn typing_moves_to_the_visible_row_whose_name_it_starts() {
    let chosen_after = |c: char| {
        let mut tree = Mounted::focused(catalog(), |props| props);
        tree.type_char(c);
        tree.key(NamedKey::Enter);
        tree.selected()
    };
    assert_eq!(chosen_after('a').as_deref(), Some("about"));
    assert_eq!(
        chosen_after('L').as_deref(),
        Some("layout"),
        "case does not matter"
    );
    assert_eq!(
        chosen_after('p').as_deref(),
        Some("inputs"),
        "a row inside a shut branch is not on screen, so it is not found"
    );
}

#[test]
fn a_space_inside_a_query_is_a_character_not_a_selection() {
    let items = vec![
        node("set-a", "Set A"),
        node("set-b", "Set B"),
        node("settings", "Settings"),
    ];
    let mut tree = Mounted::focused(items, |props| props);
    for c in "set".chars() {
        tree.type_char(c);
    }
    tree.key(NamedKey::Space);
    assert_eq!(tree.selected(), None, "the space extended the query");
    tree.type_char('b');
    tree.key(NamedKey::Enter);
    assert_eq!(tree.selected().as_deref(), Some("set-b"));
}

#[test]
fn shutting_a_branch_shuts_the_branches_beneath_it() {
    let mut tree = Mounted::focused(catalog(), |props| props);
    tree.expanded.set(set(&["inputs", "button"]));
    tree.key(NamedKey::ArrowLeft);
    assert!(tree.open().is_empty());
    tree.key(NamedKey::ArrowRight);
    assert_eq!(
        tree.open(),
        ["inputs"],
        "opening it again shows its branches shut"
    );
}

#[test]
fn on_expand_hears_the_branches_the_person_opens_and_shuts_and_not_the_app_s() {
    let heard = Rc::new(RefCell::new(Vec::<Vec<String>>::new()));
    let sink = heard.clone();
    let mut tree = Mounted::focused(catalog(), |props| {
        props.on_expanded_change(move |open: HashSet<Arc<str>>| {
            sink.borrow_mut().push(sorted(&open))
        })
    });
    tree.expanded.set(set(&["inputs", "button"]));
    assert!(
        heard.borrow().is_empty(),
        "the app's own write is not heard"
    );
    tree.key(NamedKey::ArrowLeft);
    tree.key(NamedKey::ArrowRight);
    assert_eq!(
        *heard.borrow(),
        [Vec::<String>::new(), vec!["inputs".to_string()]],
        "shutting a branch tells every branch beneath it shut too"
    );
}

#[test]
fn on_check_hears_the_rows_the_person_checks_and_draws_checks_of_its_own() {
    let heard = Rc::new(RefCell::new(Vec::<Vec<String>>::new()));
    let sink = heard.clone();
    let mut tree = Mounted::focused(catalog(), |props| {
        props.on_checked_change(move |checked: HashSet<Arc<str>>| {
            sink.borrow_mut().push(sorted(&checked))
        })
    });
    tree.expanded.set(set(&["inputs", "button"]));
    assert_eq!(
        tree.row("Button").checked,
        Some(Toggled::Off),
        "handed only on_checked_change, the tree draws its checkboxes"
    );
    tree.key(NamedKey::ArrowDown);
    tree.key(NamedKey::Space);
    tree.key(NamedKey::Space);
    assert_eq!(
        *heard.borrow(),
        [vec!["button", "button/ghost", "button/primary"], vec![]],
        "each change told as the whole set checked after it"
    );
    assert_eq!(tree.row("Button").checked, Some(Toggled::Off));
}

#[test]
fn shutting_a_branch_around_the_cursor_by_its_chevron_brings_the_cursor_out() {
    let mut tree = Mounted::focused(catalog(), |props| props);
    tree.expanded.set(set(&["inputs", "button"]));
    tree.keys(&[NamedKey::ArrowDown, NamedKey::ArrowDown]);
    assert_eq!(pointed(&tree).as_deref(), Some("Primary"));
    press_chevron(&mut tree, "Inputs");
    assert!(tree.open().is_empty());
    assert_eq!(pointed(&tree).as_deref(), Some("Inputs"));
    assert_eq!(
        tree.selected(),
        None,
        "the chevron opens and shuts without choosing"
    );
}

/// Presses the chevron of the top-level branch `name`.
fn press_chevron(tree: &mut Mounted, name: &str) {
    let row = tree.row(name).rect;
    let chevron = row.x
        + TreeViewTokens::current().pad_x(ControlSize::Regular)
        + crate::shared::icon_size(ControlSize::Regular) / 2.0;
    let (_, y) = telar::testing::center(row);
    tree.send(press(chevron as f64, y));
    tree.send(release(chevron as f64, y));
}

#[test]
fn opening_a_branch_by_its_chevron_brings_the_cursor_to_it() {
    let mut tree = Mounted::focused(catalog(), |props| props);
    assert_eq!(pointed(&tree).as_deref(), Some("Inputs"));
    press_chevron(&mut tree, "Layout");
    assert_eq!(tree.open(), ["layout"]);
    assert_eq!(pointed(&tree).as_deref(), Some("Layout"));
}

#[test]
fn the_application_may_take_back_a_choice_as_it_hears_of_it() {
    let chosen = signal(None::<Arc<str>>);
    let mut tree = Mounted::focused(catalog(), move |props| {
        props
            .selection(chosen)
            .on_change(move |_| chosen.set(Some("about".into())))
    });
    tree.key(NamedKey::Enter);
    assert_eq!(chosen.get().as_deref(), Some("about"));
}

#[test]
fn a_reader_is_pointed_at_the_row_the_cursor_is_on() {
    let mut tree = Mounted::focused(catalog(), |props| props);
    assert_eq!(pointed(&tree).as_deref(), Some("Inputs"));
    tree.key(NamedKey::ArrowDown);
    assert_eq!(pointed(&tree).as_deref(), Some("Layout"));
    tree.key(NamedKey::ArrowRight);
    assert_eq!(
        pointed(&tree).as_deref(),
        Some("Layout"),
        "opening keeps the reader on it"
    );
    tree.key(NamedKey::ArrowRight);
    assert_eq!(pointed(&tree).as_deref(), Some("Stack"));
}

fn forest(groups: usize, leaves: usize) -> Vec<Node> {
    (0..groups)
        .map(|g| {
            node(format!("group {g}"), format!("Group {g}")).with_children(
                (0..leaves).map(|l| node(format!("{g}/{l}"), format!("Node {g}/{l}"))),
            )
        })
        .collect()
}

#[test]
fn only_the_rows_on_screen_are_built_however_large_the_tree() {
    let height = row_height() * 10.0;
    let mut tree = Mounted::new(forest(100, 100), height);
    tree.expanded
        .set((0..100).map(|g| Arc::from(format!("group {g}"))).collect());
    relayout_if_dirty();
    let built = tree.names();
    assert!(built.contains(&"Group 0".to_string()), "{built:?}");
    assert!(
        built.len() < 50,
        "10,100 rows open, and only about a screenful is built: {}",
        built.len()
    );

    focus_newest_tree();
    tree.key(NamedKey::End);
    assert_eq!(pointed(&tree).as_deref(), Some("Node 99/99"));
    assert!(!tree.names().contains(&"Group 0".to_string()));
    tree.key(NamedKey::Enter);
    assert_eq!(tree.selected().as_deref(), Some("99/99"));
    tree.key(NamedKey::Home);
    assert_eq!(
        pointed(&tree).as_deref(),
        Some("Group 0"),
        "the first row, built again, is the one pointed at"
    );
}

#[test]
fn right_to_left_swaps_which_arrow_opens_and_which_shuts() {
    let mut tree = Mounted::focused(catalog(), |props| props);
    telar::set_direction(Direction::Rtl);
    tree.key(NamedKey::ArrowLeft);
    assert_eq!(
        tree.open(),
        ["inputs"],
        "left opens when the tree reads right to left"
    );
    tree.key(NamedKey::ArrowRight);
    telar::set_direction(Direction::Ltr);
    assert!(tree.open().is_empty(), "and right shuts");
}

#[test]
fn a_tree_that_selects_only_leaves_opens_a_branch_it_is_asked_to_choose_and_never_activates_it() {
    let mut tree = Mounted::focused(catalog(), |props| {
        props.select_branches(BranchSelection::Never)
    });
    tree.key(NamedKey::Enter);
    assert_eq!(tree.open(), ["inputs"]);
    assert_eq!(tree.selected(), None, "a branch is opened, not chosen");

    tree.keys(&[NamedKey::ArrowDown, NamedKey::ArrowDown, NamedKey::Space]);
    assert_eq!(tree.selected().as_deref(), Some("checkbox"));
    assert!(tree.picked.borrow().is_empty(), "Space only chooses");
    tree.key(NamedKey::Enter);

    tree.click("Inputs");
    tree.click("Inputs");
    assert_eq!(
        tree.open(),
        ["inputs"],
        "a click on a branch shuts it, and a second soon after opens it again"
    );
    assert_eq!(tree.selected().as_deref(), Some("checkbox"));
    assert_eq!(*tree.picked.borrow(), ["checkbox"]);
}

#[test]
fn the_tree_is_a_tab_stop_and_its_rows_are_not() {
    let _tree = Mounted::new(catalog(), 400.0);
    focus::clear();
    focus::focus_next();
    let held = focus::current().expect("tab reaches the tree");
    let exposed = focus::exposed();
    assert!(exposed.iter().any(|e| e.id == held && e.role == Role::Tree));
    focus::focus_next();
    assert_eq!(focus::current(), Some(held), "and nothing else is a stop");
}

/// A tree choosing several rows, bound to `chosen` and `active`.
fn several() -> (Mounted, RwSignal<Vec<Arc<str>>>, RwSignal<Option<Arc<str>>>) {
    let (chosen, active) = (signal(Vec::new()), signal(None));
    let tree = Mounted::focused(catalog(), move |props| {
        props.selection(Selection::Many {
            rows: chosen.into(),
            active: Some(active.into()),
        })
    });
    tree.expanded.set(set(&["inputs", "button"]));
    telar::testing::settle_motion();
    (tree, chosen, active)
}

#[test]
fn a_multiple_tree_says_so_and_chooses_runs_with_shift_and_rows_with_the_primary_key() {
    let (mut tree, chosen, active) = several();
    let snapshot = telar::inspect::snapshot(&tree.tree.commands());
    assert!(
        snapshot
            .iter()
            .any(|node| node.role == Role::Tree && node.multiselectable)
    );
    tree.click("Button");
    tree.click_holding("Ghost", shift());
    assert_eq!(
        sorted(&chosen.get()),
        ["button", "button/ghost", "button/primary"]
    );
    tree.click_holding("About", primary());
    tree.click_holding("Primary", primary());
    assert_eq!(sorted(&chosen.get()), ["about", "button", "button/ghost"]);
    tree.held(NamedKey::ArrowDown, shift());
    tree.held(NamedKey::ArrowDown, shift());
    assert_eq!(
        sorted(&chosen.get()),
        ["button/ghost", "button/primary", "checkbox"],
        "Shift with the arrows runs from the row last pressed"
    );
    tree.held(NamedKey::Home, shift());
    assert_eq!(
        sorted(&chosen.get()),
        ["button", "button/primary", "inputs"]
    );
    tree.key(NamedKey::ArrowDown);
    assert_eq!(
        sorted(&chosen.get()),
        ["button", "button/primary", "inputs"],
        "a bare arrow walks without choosing"
    );
    tree.key(NamedKey::Space);
    assert_eq!(sorted(&chosen.get()), ["button/primary", "inputs"]);
    tree.send(key_with(Key::Char('a'), primary()));
    assert_eq!(
        chosen.get().len(),
        7,
        "the primary key with A chooses every row showing"
    );
    tree.send(cyrillic_a(primary()));
    assert!(
        chosen.get().is_empty(),
        "and on a keyboard that prints another letter there, takes them all away"
    );
    tree.send(key_with(Key::Char('a'), primary()));
    assert_eq!(
        active.get().as_deref(),
        Some("button"),
        "the row Space toggled last"
    );
}

#[test]
fn a_finger_and_a_reader_put_a_row_of_several_in_or_take_it_out() {
    let (mut tree, chosen, _) = several();
    let tap = |tree: &mut Mounted, name: &str| {
        let (x, y) = telar::testing::center(tree.row(name).rect);
        for event in telar::testing::finger_tap(x, y) {
            tree.send(event);
        }
    };
    tap(&mut tree, "Ghost");
    tap(&mut tree, "About");
    assert_eq!(sorted(&chosen.get()), ["about", "button/ghost"]);
    tap(&mut tree, "Ghost");
    assert_eq!(sorted(&chosen.get()), ["about"]);

    let ghost = tree.row("Ghost");
    tree.send(crate::test_support::activated_by_a_reader(&ghost));
    assert_eq!(sorted(&chosen.get()), ["about", "button/ghost"]);
    tree.click("Primary");
    assert_eq!(sorted(&chosen.get()), ["button/primary"], "a mouse's press");
}

#[test]
fn a_multiple_tree_that_selects_only_leaves_runs_over_its_branches() {
    let chosen = signal(Vec::<Arc<str>>::new());
    let mut tree = Mounted::focused(catalog(), move |props| {
        props
            .selection(chosen)
            .select_branches(BranchSelection::Never)
    });
    tree.expanded.set(set(&["inputs", "button"]));
    telar::testing::settle_motion();
    tree.click("Primary");
    tree.click_holding("Checkbox", shift());
    assert_eq!(
        sorted(&chosen.get()),
        ["button/ghost", "button/primary", "checkbox"]
    );
}

#[test]
fn a_tree_that_selects_branches_with_a_modifier_opens_them_on_a_plain_press() {
    let chosen = signal(Vec::<Arc<str>>::new());
    let mut tree = Mounted::focused(catalog(), move |props| {
        props
            .selection(chosen)
            .select_branches(BranchSelection::WithModifier)
    });
    tree.click("Inputs");
    assert_eq!(tree.open(), ["inputs"], "a plain press opens it");
    assert!(chosen.get().is_empty(), "and does not choose it");
    telar::testing::settle_motion();

    tree.click("Checkbox");
    tree.click_holding("Inputs", primary());
    assert_eq!(sorted(&chosen.get()), ["checkbox", "inputs"]);
    assert_eq!(tree.open(), ["inputs"], "and it stays as it was");

    tree.click("Checkbox");
    tree.click_holding("Inputs", shift());
    assert!(
        chosen.get().iter().any(|id| &**id == "inputs"),
        "a range takes the branch it ends at"
    );

    tree.click("Checkbox");
    tree.click("Inputs");
    assert!(tree.open().is_empty(), "a plain press shuts it");
    assert_eq!(sorted(&chosen.get()), ["checkbox"]);
    tree.key(NamedKey::Space);
    assert_eq!(sorted(&chosen.get()), ["checkbox", "inputs"]);
    tree.key(NamedKey::Enter);
    assert_eq!(tree.open(), ["inputs"], "Enter opens it as a press does");
    assert!(tree.picked.borrow().is_empty(), "no branch is activated");
}

type Heard = Rc<RefCell<Vec<(Key, Option<String>)>>>;

/// A focused tree whose app takes F2 and nothing else, recording every key it is asked about with the node the keyboard was on.
fn commanded(shape: impl FnOnce(Builder) -> Builder) -> (Mounted, Heard) {
    let heard = Heard::default();
    let hearing = heard.clone();
    let tree = Mounted::focused(catalog(), move |props| {
        shape(props)
            .on_key(move |asked| {
                hearing.borrow_mut().push((
                    asked.key.clone(),
                    asked.node.map(|node| node.id.to_string()),
                ));
                asked.key == Key::Named(NamedKey::F2)
            })
            .consumes_keys(telar::ConsumedKeys::function_key(2))
    });
    (tree, heard)
}

#[test]
fn the_app_hears_each_key_first_with_the_node_the_keyboard_is_on() {
    let (mut tree, heard) = commanded(|props| props);
    tree.key(NamedKey::F2);
    tree.key(NamedKey::F3);
    tree.key(NamedKey::ArrowDown);
    tree.key(NamedKey::F2);
    assert_eq!(
        *heard.borrow(),
        [
            (Key::Named(NamedKey::F2), Some("inputs".to_string())),
            (Key::Named(NamedKey::ArrowDown), Some("inputs".to_string())),
            (Key::Named(NamedKey::F2), Some("layout".to_string())),
        ],
        "a key the app leaves is the tree's: the arrow moved the cursor; and one neither declared, F3, reaches neither"
    );
}

#[test]
fn an_arrow_with_a_modifier_held_is_the_tree_s_only_as_shift_in_a_multiple_tree() {
    let (mut tree, _) = commanded(|props| props);
    for key in [NamedKey::ArrowDown, NamedKey::ArrowRight, NamedKey::End] {
        tree.held(key.clone(), alt());
        tree.held(key, shift());
    }
    assert_eq!(pointed(&tree).as_deref(), Some("Inputs"), "nothing moved");
    assert!(tree.open().is_empty(), "and nothing opened");

    drop(tree);
    let (mut tree, _) = commanded(|props| props.selection(signal(Vec::<Arc<str>>::new())));
    tree.held(NamedKey::ArrowRight, shift());
    assert!(tree.open().is_empty(), "Shift never opens");
    tree.held(NamedKey::ArrowDown, alt());
    assert_eq!(pointed(&tree).as_deref(), Some("Inputs"));
    tree.held(NamedKey::ArrowDown, shift());
    assert_eq!(pointed(&tree).as_deref(), Some("Layout"));
}

/// Alt with Left or Right goes back or forward through a browser's history; the tree walks and opens on the bare arrows only, so it leaves that chord to the host rather than keep it.
#[test]
fn alt_with_a_side_arrow_is_not_kept_from_the_host() {
    let kept = crate::test_support::declared_keys(Role::Tree, || {
        Mounted::focused(catalog(), |props| props).tree
    });
    let [kept] = kept[..] else {
        panic!("one tree declares its keys, not {kept:?}")
    };
    for arrow in [NamedKey::ArrowLeft, NamedKey::ArrowRight] {
        let arrow = Key::Named(arrow);
        assert!(telar::consumes(
            kept,
            &telar::KeyPress::typed(arrow.clone()),
            telar::keyboard_convention()
        ));
        assert!(
            !telar::consumes(
                kept,
                &telar::KeyPress::typed(arrow.clone()).with_modifiers(alt()),
                telar::keyboard_convention()
            ),
            "{arrow:?}"
        );
    }
}

fn secondary(pressed: bool, x: f64, y: f64) -> Event {
    let (button, source) = (telar::PointerButton::Secondary, telar::PointerSource::Mouse);
    match pressed {
        true => Event::PointerPressed {
            x,
            y,
            button,
            source,
            count: None,
        },
        false => Event::PointerReleased {
            x,
            y,
            button,
            source,
            delivery: Delivery::Direct,
        },
    }
}

impl Mounted {
    /// Turns the wheel over the tree by `y` px, up for a positive `y`, leaving the cursor where it is.
    fn wheel(&mut self, y: f32) {
        let tree = telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Tree)
            .expect("a tree");
        let (x, at) = telar::testing::center(tree.rect);
        self.send(Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y },
            x,
            y: at,
            delivery: Delivery::Direct,
        });
        telar::testing::settle_motion();
        for _ in 0..8 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }
}

/// The cursor sent to the last of ten thousand rows open, then the wheel turned back to the top without moving it: the row it rests on stays built, alone so far from the view and saying its own level and place, so a reader is still pointed at it, in a tree of fixed rows and in one whose rows are measured.
#[test]
fn a_reader_still_hears_the_cursor_s_row_once_the_view_scrolls_far_from_it() {
    for wrap in [false, true] {
        let mut tree = Mounted::shaped(forest(100, 100), row_height() * 10.0, |props| {
            props.wrap(wrap)
        });
        tree.expanded
            .set((0..100).map(|g| Arc::from(format!("group {g}"))).collect());
        relayout_if_dirty();
        focus_newest_tree();
        tree.key(NamedKey::End);
        assert_eq!(pointed(&tree).as_deref(), Some("Node 99/99"), "wrap {wrap}");

        tree.wheel(10_000_000.0);
        let names = tree.names();
        assert_eq!(
            names.first().map(String::as_str),
            Some("Group 0"),
            "wrap {wrap}: the view is back at the top"
        );
        assert_eq!(
            pointed(&tree).as_deref(),
            Some("Node 99/99"),
            "wrap {wrap}: the cursor's row is still there to point a reader at"
        );
        assert_eq!(
            names.last().map(String::as_str),
            Some("Node 99/99"),
            "wrap {wrap}: it is built where it stands, after the rows on screen"
        );
        assert!(
            !names
                .iter()
                .any(|name| name == "Node 99/98" || name == "Group 99"),
            "wrap {wrap}: neither the rows between nor the branch above it are built"
        );
        let place = tree.row("Node 99/99").position.map(|place| {
            (
                place.level.get(),
                place.position.get(),
                place.size.unwrap().get(),
            )
        });
        assert_eq!(
            place,
            Some((2, 100, 100)),
            "wrap {wrap}: it says its own level and place among its siblings"
        );
    }
}

/// The context menus a tree's rows open, as a reader finds them.
fn menus() -> usize {
    focus::exposed()
        .iter()
        .filter(|exposed| exposed.role == Role::Menu)
        .count()
}

#[test]
fn a_secondary_press_on_a_row_asks_for_its_menu_and_moves_the_cursor_there() {
    let mut tree = Mounted::in_a_menu(catalog());
    let (x, y) = telar::testing::center(tree.row("Layout").rect);
    tree.send(secondary(true, x, y));
    tree.send(secondary(false, x, y));
    let asked = tree.asked.borrow().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(&*asked[0].id, "layout");
    assert_eq!(menus(), 1, "the menu opens");
    tree.key(NamedKey::Escape);
    assert_eq!(
        pointed(&tree).as_deref(),
        Some("Layout"),
        "the row it was about holds the cursor"
    );
    assert_eq!(tree.selected(), None, "asking for a menu chooses nothing");
}

#[test]
fn a_long_press_on_a_row_asks_for_its_menu_and_chooses_nothing() {
    let mut tree = Mounted::in_a_menu(catalog());
    let (x, y) = telar::testing::center(tree.row("Layout").rect);
    tree.send(telar::testing::finger_press(x, y));
    advance_time(telar::use_theme_tokens().motion_long_press());
    tree.send(telar::testing::finger_release(x, y));
    let asked = tree.asked.borrow().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(&*asked[0].id, "layout", "the row under the finger");
    assert_eq!(menus(), 1, "the menu opens");
    assert_eq!(tree.selected(), None, "lifting the finger chooses nothing");
    assert!(tree.picked.borrow().is_empty(), "nor activates the row");
}

#[test]
fn the_context_menu_key_asks_for_the_cursor_row_s_menu_under_it() {
    let mut tree = Mounted::in_a_menu(catalog());
    tree.key(NamedKey::ArrowDown);
    tree.key(NamedKey::ContextMenu);
    let asked = tree.asked.borrow().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(&*asked[0].id, "layout");
    assert_eq!(menus(), 1, "the menu opens");
    assert_eq!(tree.selected(), None);
}

/// How long a fetch of [`loading`] takes to answer.
const FETCH: Duration = Duration::from_millis(200);

/// A tree whose `later` branch fetches its children the first time it opens, or fails to while `failing` reads true, counting the fetches.
struct Loading {
    tree: Mounted,
    items: RwSignal<Vec<Node>>,
    checked: RwSignal<HashSet<Arc<str>>>,
    fetches: Rc<RefCell<usize>>,
    failing: Rc<std::cell::Cell<bool>>,
    handle: RowsHandle<Arc<str>>,
}

fn loading() -> Loading {
    loading_with(|props| props)
}

fn loading_with(shape: impl FnOnce(Builder) -> Builder) -> Loading {
    let items = signal(vec![
        node("later", "Later").unloaded(),
        node("about", "About"),
    ]);
    let checked = signal(HashSet::new());
    let handle = RowsHandle::new();
    let fetches = Rc::new(RefCell::new(0));
    let failing = Rc::new(std::cell::Cell::new(false));
    let (counted, fails) = (fetches.clone(), failing.clone());
    let load = TreeLoader::new(
        move |branch: &Node| {
            *counted.borrow_mut() += 1;
            let (id, fail) = (branch.id.clone(), fails.get());
            async move {
                telar::wait(FETCH).await;
                match fail {
                    true => Err(String::from("offline")),
                    false => Ok(vec![
                        node(format!("{id}/a"), "A"),
                        node(format!("{id}/b"), "B"),
                    ]),
                }
            }
        },
        move |id: Arc<str>, fetched: Result<Vec<Node>, String>| {
            if let Ok(children) = fetched {
                items.update(|items| *items = TreeNode::fill(items, &id, children));
            }
        },
    );
    let tree = Mounted::focused(Vec::new(), move |props| {
        shape(
            props
                .items(Reactive::of(move || items.get()))
                .checked(checked)
                .handle(handle)
                .load(load),
        )
    });
    Loading {
        tree,
        items,
        checked,
        fetches,
        failing,
        handle,
    }
}

impl Loading {
    fn come_back(&mut self) {
        fetches_answer();
        relayout_if_dirty();
        assert!(
            !self.tree.rows().iter().any(|row| row.busy),
            "the load came back"
        );
    }
}

/// Lets the fetches asked for since the last turn start and take their time.
fn fetches_answer() {
    drain_tasks();
    advance_time(FETCH);
    drain_tasks();
}

#[test]
fn a_branch_not_loaded_loads_once_as_it_opens_and_shows_what_came_back() {
    let mut loading = loading();
    loading.tree.key(NamedKey::ArrowRight);
    assert!(loading.tree.row("Later").busy);
    loading.tree.key(NamedKey::ArrowLeft);
    loading.tree.key(NamedKey::ArrowRight);
    assert_eq!(
        *loading.fetches.borrow(),
        1,
        "a branch on its way is not fetched again"
    );
    loading.come_back();
    assert_eq!(loading.tree.names(), ["Later", "A", "B", "About"]);
    assert_eq!(
        loading.items.get()[0].child_nodes().len(),
        2,
        "what came back is in the application's tree"
    );
    loading.tree.key(NamedKey::ArrowLeft);
    loading.tree.key(NamedKey::ArrowRight);
    assert_eq!(*loading.fetches.borrow(), 1);
}

#[test]
fn a_load_under_way_reaches_the_application_s_tree_once_the_view_is_off_the_screen() {
    let Loading {
        mut tree, items, ..
    } = loading();
    tree.key(NamedKey::ArrowRight);
    assert!(tree.row("Later").busy);
    drop(tree);

    fetches_answer();
    assert_eq!(items.with(|items| items[0].child_nodes().len()), 2);
}

#[test]
fn a_failed_load_shuts_the_branch_and_a_later_open_tries_again() {
    let mut loading = loading();
    loading.failing.set(true);
    loading.tree.key(NamedKey::ArrowRight);
    loading.come_back();
    assert!(loading.tree.open().is_empty(), "the branch shut again");
    assert_eq!(loading.tree.names(), ["Later", "About"]);
    loading.failing.set(false);
    loading.tree.key(NamedKey::ArrowRight);
    loading.come_back();
    assert_eq!(*loading.fetches.borrow(), 2);
    assert_eq!(loading.tree.names(), ["Later", "A", "B", "About"]);
}

/// A load that panicked, or that something canceled, hands nothing back, and its branch is not left spinning.
#[test]
fn a_load_that_ends_without_an_outcome_shuts_the_branch_and_a_later_open_tries_again() {
    let mut loading = loading();
    loading.tree.key(NamedKey::ArrowRight);
    assert!(loading.tree.row("Later").busy);
    let load = telar::running_tasks()[0].id;
    telar::cancel_task(load);
    relayout_if_dirty();
    assert!(!loading.tree.row("Later").busy);
    assert!(loading.tree.open().is_empty(), "the branch shut again");

    loading.tree.key(NamedKey::ArrowRight);
    loading.come_back();
    assert_eq!(*loading.fetches.borrow(), 2);
    assert_eq!(loading.tree.names(), ["Later", "A", "B", "About"]);
}

/// Whether the row `name` is on screen in a tree `height` tall.
fn shows(tree: &Mounted, name: &str, height: f32) -> bool {
    let rows = tree.rows();
    let row = rows.iter().find(|row| row.name == name);
    row.is_some_and(|row| row.rect.y >= 0.0 && row.rect.y + row.rect.height <= height + 1.0)
}

#[test]
fn going_to_a_node_under_shut_branches_opens_them() {
    let height = row_height() * 10.0;
    let handle = RowsHandle::new();
    let told = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&told);
    let nodes = vec![node("top", "Top").with_children(forest(40, 40))];
    let tree = Mounted::shaped(nodes, height, |props| {
        props
            .handle(handle)
            .on_expanded_change(move |open| sink.borrow_mut().push(sorted(&open)))
    });
    handle.go_to(&Arc::from("30/20"), RowAlign::Center, 0.0);
    telar::testing::settle_motion();
    assert!(shows(&tree, "Node 30/20", height), "{:?}", tree.names());
    assert_eq!(tree.open(), ["group 30", "top"]);
    assert_eq!(*told.borrow(), [["group 30", "top"]]);
    assert_eq!(tree.selected(), None);
    assert_eq!(pointed(&tree), None);
}

#[test]
fn going_to_a_node_of_a_branch_still_loading_waits_for_it() {
    let mut loading = loading();
    loading.items.update(|items| {
        items.splice(
            0..0,
            forest(1, 0)
                .into_iter()
                .chain((0..60).map(|at| node(format!("before {at}"), format!("Before {at}")))),
        );
    });
    loading.tree.expanded.set(set(&["later"]));
    loading
        .handle
        .go_to(&Arc::from("later/b"), RowAlign::Nearest, 0.0);
    assert!(!shows(&loading.tree, "B", 400.0));
    loading.come_back();
    assert!(
        shows(&loading.tree, "B", 400.0),
        "{:?}",
        loading.tree.names()
    );
}

#[test]
fn a_node_waited_for_is_let_go_of_when_its_load_fails() {
    let mut loading = loading();
    loading.failing.set(true);
    loading.tree.expanded.set(set(&["later"]));
    loading
        .handle
        .go_to(&Arc::from("later/b"), RowAlign::Nearest, 0.0);
    loading.come_back();
    assert!(loading.tree.open().is_empty(), "the branch shut again");

    loading.failing.set(false);
    loading.items.update(|items| {
        items.splice(
            0..0,
            (0..60).map(|at| node(format!("before {at}"), format!("Before {at}"))),
        );
    });
    loading.tree.expanded.set(set(&["later"]));
    relayout_if_dirty();
    loading.come_back();
    assert!(
        !shows(&loading.tree, "B", 400.0),
        "nobody asked for it again"
    );
}

#[test]
fn a_node_waited_for_does_not_pull_back_a_person_who_scrolls() {
    let mut loading = loading();
    loading.items.update(|items| {
        items.extend((0..60).map(|at| node(format!("after {at}"), format!("After {at}"))));
    });
    loading.tree.expanded.set(set(&["later"]));
    loading
        .handle
        .go_to(&Arc::from("later/b"), RowAlign::Nearest, 0.0);
    relayout_if_dirty();
    loading.tree.wheel(-600.0);
    assert!(!shows(&loading.tree, "Later", 400.0));
    loading.come_back();
    assert!(
        !shows(&loading.tree, "B", 400.0),
        "{:?}",
        loading.tree.names()
    );
}

#[test]
fn children_loaded_under_a_checked_branch_come_checked() {
    let mut loading = loading();
    loading.tree.key(NamedKey::Space);
    loading.tree.key(NamedKey::ArrowRight);
    loading.come_back();
    assert_eq!(
        sorted(&loading.checked.get()),
        ["later", "later/a", "later/b"]
    );
    assert_eq!(loading.tree.row("A").checked, Some(Toggled::On));
}

#[derive(Clone, Debug, PartialEq)]
enum Carried {
    Node(Arc<str>),
    Sentence(u32),
}

type Drops = Rc<RefCell<Vec<(Carried, TreeTarget<Arc<str>>)>>>;

/// A tree `height` tall whose rows are carried as [`Carried::Node`], over a 40px box below it that carries `Sentence(7)`, both in one session, with the drops the tree reports.
struct Dragged {
    tree: ComponentList,
    expanded: RwSignal<HashSet<Arc<str>>>,
    drops: Drops,
    session: DragSession<Carried>,
    height: f32,
}

fn dragged(
    items: Vec<Node>,
    height: f32,
    accepts: impl Fn(&Carried, &TreeTarget<Arc<str>>) -> bool + 'static,
) -> Dragged {
    dragged_as(items, height, accepts, |drag| drag)
}

/// [`dragged`], its rows carried as `shape` has them.
fn dragged_as(
    items: Vec<Node>,
    height: f32,
    accepts: impl Fn(&Carried, &TreeTarget<Arc<str>>) -> bool + 'static,
    shape: impl FnOnce(TreeDrag<Arc<str>>) -> TreeDrag<Arc<str>>,
) -> Dragged {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    focus::clear();
    let items = signal(items);
    let expanded = signal(HashSet::new());
    let drops = Drops::default();
    let session = DragSession::new();
    let dropping = drops.clone();
    let drag = TreeDrag::new(
        &session,
        |node: &Node| Some(Carried::Node(node.id.clone())),
        accepts,
        move |payload, target| dropping.borrow_mut().push((payload, target)),
    );
    let tree = tree_view(
        TreeViewProps::props()
            .items(Reactive::of(move || items.get()))
            .expanded(expanded)
            .drag(shape(drag))
            .label("Library")
            .build(),
    )
    .unwrap();
    let source = session.item(
        StyledContainer::new(
            LayoutStyle::new().width(240.0).height(40.0),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap(),
        DragItem::new(|| Some(Carried::Sentence(7))).threshold(0.0),
    );
    let column = Container::new(
        LayoutStyle::column().width(240.0),
        vec![
            box_item(Container::new(LayoutStyle::column().height(height), vec![tree]).unwrap()),
            box_item(source),
        ],
    )
    .unwrap();
    let node = column.layout_node();
    let tree = ComponentList::new(box_item(column));
    lay_out(node, 240.0, height + 40.0);
    let mut dragged = Dragged {
        tree,
        expanded,
        drops,
        session,
        height,
    };
    dragged.settle();
    dragged
}

fn anything(_: &Carried, _: &TreeTarget<Arc<str>>) -> bool {
    true
}

const X: f64 = 120.0;

/// Where on row `index` the pointer is, `along` of the way down it: where a drag is carried to.
fn on_row(index: usize, along: f32) -> f64 {
    ((index as f32 + along) * row_height()) as f64
}

impl Dragged {
    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    /// Presses at `from`, carries the payload past the drag threshold and on to `to`, and holds it there.
    fn carry(&mut self, from: f64, to: f64) {
        self.send(press(X, from));
        self.send(moved(X, from + 8.0));
        self.send(moved(X, to));
    }

    fn drag(&mut self, from: f64, to: f64) {
        self.carry(from, to);
        self.send(release(X, to));
    }

    fn below(&self) -> f64 {
        (self.height + 20.0) as f64
    }

    fn drops(&self) -> Vec<(Carried, TreeTarget<Arc<str>>)> {
        self.drops.borrow().clone()
    }
}

fn key(id: &str) -> Option<Arc<str>> {
    Some(Arc::from(id))
}

#[test]
fn a_row_dropped_between_two_others_lands_among_their_siblings() {
    let mut tree = dragged(catalog(), 400.0, anything);
    tree.drag(on_row(2, 0.5), on_row(1, 0.1));
    assert_eq!(
        tree.drops(),
        [(
            Carried::Node(Arc::from("about")),
            TreeTarget::Between {
                parent: None,
                after: key("inputs"),
                before: key("layout"),
            }
        )]
    );
}

/// Rows go into the catalog's branches and never onto a leaf: what an app whose rows are folders and files says.
fn into_branches(_: &Carried, target: &TreeTarget<Arc<str>>) -> bool {
    match target {
        TreeTarget::Inside(node) => ["inputs", "button", "layout"].contains(&&**node),
        TreeTarget::Between { .. } => true,
    }
}

#[test]
fn a_row_dropped_onto_a_node_the_app_takes_it_into_lands_inside_it() {
    let mut tree = dragged(catalog(), 400.0, into_branches);
    tree.drag(on_row(2, 0.5), on_row(1, 0.5));
    tree.drag(on_row(1, 0.5), on_row(2, 0.6));
    assert_eq!(
        tree.drops(),
        [
            (
                Carried::Node(Arc::from("about")),
                TreeTarget::Inside(Arc::from("layout"))
            ),
            (
                Carried::Node(Arc::from("layout")),
                TreeTarget::Between {
                    parent: None,
                    after: key("about"),
                    before: None,
                }
            ),
        ],
        "past the middle of a node that takes nothing onto it is the gap after it"
    );
}

#[test]
fn an_empty_branch_takes_a_row_dropped_into_it() {
    let mut tree = dragged(
        vec![
            node("empty", "Empty").with_children([]),
            node("note", "Note"),
        ],
        400.0,
        anything,
    );
    tree.drag(on_row(1, 0.5), on_row(0, 0.5));
    assert_eq!(
        tree.drops(),
        [(
            Carried::Node(Arc::from("note")),
            TreeTarget::Inside(Arc::from("empty"))
        )]
    );
}

#[test]
fn a_branch_is_never_dropped_into_itself_nor_put_back_where_it_was() {
    let mut tree = dragged(catalog(), 400.0, anything);
    tree.expanded.set(set(&["inputs"]));
    tree.settle();
    tree.drag(on_row(0, 0.5), on_row(1, 0.5));
    tree.drag(on_row(0, 0.5), on_row(2, 0.1));
    tree.drag(on_row(4, 0.5), on_row(4, 0.9));
    assert!(
        tree.drops().is_empty(),
        "into a branch under it, among what it holds, or beside itself: {:?}",
        tree.drops()
    );
}

#[test]
fn held_over_a_shut_branch_the_pointer_opens_it() {
    let mut tree = dragged(catalog(), 400.0, anything);
    tree.carry(on_row(2, 0.5), on_row(1, 0.5));
    advance_time(Duration::from_secs(1));
    tree.settle();
    assert_eq!(tree.expanded.get(), set(&["layout"]));
    tree.send(release(X, on_row(1, 0.5)));
    assert_eq!(
        tree.drops(),
        [(
            Carried::Node(Arc::from("about")),
            TreeTarget::Inside(Arc::from("layout"))
        )]
    );
}

/// Before `inputs` opens, the lower half of its row is the gap before `layout`, at the top level; once it opens under a pointer that does not move, the same gap is the first among what `inputs` holds, which this app refuses.
#[test]
fn a_branch_opened_under_a_still_pointer_is_measured_again() {
    let mut tree = dragged(catalog(), 400.0, |_, target| match target {
        TreeTarget::Inside(_) => false,
        TreeTarget::Between { parent, .. } => parent.as_deref() != Some("inputs"),
    });
    tree.carry(on_row(2, 0.5), on_row(0, 0.85));
    assert!(tree.session.over().is_some(), "the gap before `layout`");
    advance_time(Duration::from_secs(1));
    tree.settle();
    assert!(tree.expanded.get().contains("inputs"));
    assert_eq!(
        tree.session.over(),
        None,
        "the gap now lands among what `inputs` holds"
    );
    tree.send(release(X, on_row(0, 0.85)));
    assert!(tree.drops().is_empty());
}

/// A sentence from a list beside the tree lands on `about`, a leaf, as a sentence lands on a section of a text, and nowhere else.
#[test]
fn a_payload_from_another_widget_lands_on_the_node_the_app_accepts_it_on() {
    let mut tree = dragged(catalog(), 400.0, |payload, target| {
        matches!(
            (payload, target),
            (Carried::Sentence(_), TreeTarget::Inside(node)) if &**node == "about"
        )
    });
    let below = tree.below();
    tree.carry(below, on_row(1, 0.5));
    assert_eq!(tree.session.over(), None, "`layout` takes no sentence");
    tree.send(moved(X, on_row(2, 0.5)));
    tree.send(release(X, on_row(2, 0.5)));
    assert_eq!(
        tree.drops(),
        [(Carried::Sentence(7), TreeTarget::Inside(Arc::from("about")))]
    );
}

#[test]
fn escape_mid_drag_drops_nothing() {
    let mut tree = dragged(catalog(), 400.0, anything);
    tree.carry(on_row(2, 0.5), on_row(1, 0.5));
    tree.send(named(NamedKey::Escape));
    assert_eq!(tree.session.carried(), None);
    tree.send(moved(X, on_row(0, 0.5)));
    tree.send(release(X, on_row(0, 0.5)));
    assert!(tree.drops().is_empty());
}

fn names_built(tree: &ComponentList) -> Vec<String> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::TreeItem)
        .map(|node| node.name)
        .collect()
}

/// The row picked up scrolls out of the rows built while the list scrolls under the pointer, and the stroke goes on without it.
fn two_rows() -> (Vec<Node>, f32) {
    let rows = vec![node("a", "Letters"), node("b", "Notes")];
    (rows, row_height() * 2.0)
}

#[test]
fn what_is_carried_goes_by_its_row() {
    let (rows, height) = two_rows();
    let mut tree = dragged(rows, height, |_, _| true);
    tree.carry(on_row(0, 0.5), on_row(1, 0.5));
    assert_eq!(tree.session.label().as_deref(), Some("Letters"));
}

#[test]
fn the_application_can_call_what_is_carried_otherwise() {
    let (rows, height) = two_rows();
    let mut tree = dragged_as(
        rows,
        height,
        |_, _| true,
        |drag| drag.label(|node| format!("{} and 2 more", node.label)),
    );
    tree.carry(on_row(0, 0.5), on_row(1, 0.5));
    assert_eq!(tree.session.label().as_deref(), Some("Letters and 2 more"));
}

#[test]
fn a_row_carried_past_the_rows_built_is_still_dropped() {
    let rows: Vec<Node> = (0..200)
        .map(|i| node(format!("row {i}"), format!("Row {i}")))
        .collect();
    let height = row_height() * 10.0;
    let mut tree = dragged(rows, height, |_, target| {
        matches!(target, TreeTarget::Between { .. })
    });
    tree.carry(on_row(0, 0.5), (height - 2.0) as f64);
    for _ in 0..40 {
        advance_time(Duration::from_millis(50));
        tree.settle();
    }
    assert!(
        !names_built(&tree.tree).contains(&"Row 0".to_string()),
        "the row picked up is no longer built"
    );
    assert_eq!(
        tree.session.carried(),
        Some(Carried::Node(Arc::from("row 0")))
    );
    tree.send(release(X, (height - 2.0) as f64));
    let drops = tree.drops();
    assert_eq!(drops.len(), 1, "{drops:?}");
    let (payload, TreeTarget::Between { after, .. }) = &drops[0] else {
        panic!("dropped between two rows: {drops:?}");
    };
    assert_eq!(*payload, Carried::Node(Arc::from("row 0")));
    let after: usize = after
        .as_deref()
        .and_then(|after| after.strip_prefix("row "))
        .and_then(|n| n.parse().ok())
        .expect("after a row");
    assert!(
        after > 20,
        "landed past what was in view at the press: row {after}"
    );
}

#[path = "tree_view.motion.test.rs"]
mod motion;

#[path = "tree_view.names.test.rs"]
mod names;

/// What `on_change` was run with, call by call, by each node's key.
type Changes = Rc<RefCell<Vec<Vec<String>>>>;

fn hearing(heard: &Changes) -> impl Fn(Vec<Arc<str>>) + 'static {
    let heard = Rc::clone(heard);
    move |rows| {
        let rows = rows.iter().map(|id| id.to_string()).collect();
        heard.borrow_mut().push(rows);
    }
}

/// Each row the person chooses is reported with the rows chosen after it, a run chosen with Shift in the order chosen; the app writing the selection reports nothing.
#[test]
fn on_change_hears_the_rows_the_person_chooses_and_not_the_app() {
    let heard = Changes::default();
    let on_change = hearing(&heard);
    let mut tree = Mounted::shaped(catalog(), 400.0, move |props| props.on_change(on_change));
    tree.click("About");
    tree.click("About");
    tree.click("Layout");
    assert_eq!(*heard.borrow(), [vec!["about"], vec!["layout"]]);
    tree.selected.set(Some(Arc::from("inputs")));
    assert_eq!(tree.selected().as_deref(), Some("inputs"));
    assert_eq!(
        heard.borrow().len(),
        2,
        "the app's write is no change of the person's"
    );
    drop(tree);

    let heard = Changes::default();
    let on_change = hearing(&heard);
    let chosen = signal(Vec::<Arc<str>>::new());
    let mut tree = Mounted::focused(catalog(), move |props| {
        props.selection(chosen).on_change(on_change)
    });
    tree.click("Inputs");
    tree.click_holding("About", shift());
    assert_eq!(
        *heard.borrow(),
        [vec!["inputs"], vec!["inputs", "layout", "about"]]
    );
    chosen.set(Vec::new());
    assert!(
        tree.rows()
            .iter()
            .all(|row| row.toggled != Some(telar::Toggled::On))
    );
    assert_eq!(
        heard.borrow().len(),
        2,
        "the app's write is no change of the person's"
    );
}

/// A tree each row of which holds a button deleting its node, which records the nodes it deletes.
fn deleting() -> (Mounted, Rc<RefCell<Vec<String>>>) {
    let deleted = Rc::new(RefCell::new(Vec::new()));
    let log = deleted.clone();
    let action = Template::one(move |node: Node| {
        let (log, id) = (log.clone(), node.id.clone());
        crate::button(
            crate::ButtonProps::props()
                .label(format!("Delete {}", node.label))
                .on_press(move |_| log.borrow_mut().push(id.to_string()))
                .build(),
        )
    });
    (
        Mounted::focused(catalog(), |props| props.action(action)),
        deleted,
    )
}

/// A tree handed an action is a tree grid: each row a row at its level, open or shut, holding the cell its node names and the cell holding its action, no tree item left inside.
#[test]
fn a_tree_handed_an_action_is_a_tree_grid_of_a_cell_and_an_action_per_row() {
    let (mounted, _) = deleting();
    let nodes = telar::inspect::snapshot(&mounted.tree.commands());
    assert!(nodes.iter().all(|node| node.role != Role::TreeItem));
    let grid = nodes
        .iter()
        .position(|node| node.role == Role::TreeGrid)
        .expect("a tree grid");
    assert_eq!(nodes[grid].name, "Components");
    let held = |at: usize| {
        nodes
            .iter()
            .enumerate()
            .filter(move |(_, node)| node.parent == Some(at))
    };
    let rows: Vec<_> = held(grid)
        .map(|(row, node)| {
            let cells: Vec<_> = held(row)
                .map(|(cell, node)| {
                    let inside: Vec<_> = held(cell)
                        .map(|(_, node)| (node.role.clone(), node.name.clone()))
                        .collect();
                    (node.role.clone(), node.name.clone(), inside)
                })
                .collect();
            let level = node.position.map(|p| p.level.get());
            (
                node.role.clone(),
                node.name.clone(),
                level,
                node.expanded,
                cells,
            )
        })
        .collect();
    let row = |name: &str, expanded: Option<bool>| {
        let delete = format!("Delete {name}");
        (
            Role::TreeRow,
            name.to_string(),
            Some(1),
            expanded,
            vec![
                (Role::GridCell, name.to_string(), Vec::new()),
                (Role::GridCell, delete.clone(), vec![(Role::Button, delete)]),
            ],
        )
    };
    assert_eq!(
        rows,
        [
            row("Inputs", Some(false)),
            row("Layout", Some(false)),
            row("About", None)
        ]
    );
}

/// The tree grid is the one Tab stop: the arrows open and shut branches from a node's cell and reach its action, the cursor resting on the action's control, which Enter presses without choosing or activating its row.
#[test]
fn the_arrows_reach_a_node_s_action_and_enter_presses_it_without_choosing_the_row() {
    let (mut mounted, deleted) = deleting();
    let stops: Vec<Role> = focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(
        stops,
        [Role::TreeGrid],
        "an action is no Tab stop of its own"
    );
    assert_eq!(pointed(&mounted).as_deref(), Some("Inputs"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.open(), ["inputs"]);
    assert_eq!(pointed(&mounted).as_deref(), Some("Inputs"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(pointed(&mounted).as_deref(), Some("Delete Inputs"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(pointed(&mounted).as_deref(), Some("Delete Button"));
    mounted.key(NamedKey::Enter);
    assert_eq!(*deleted.borrow(), ["button"]);
    assert_eq!(mounted.selected(), None);
    assert!(mounted.picked.borrow().is_empty());
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(pointed(&mounted).as_deref(), Some("Button"));
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(
        pointed(&mounted).as_deref(),
        Some("Inputs"),
        "a shut branch climbs to its parent"
    );
    mounted.key(NamedKey::ArrowLeft);
    assert!(mounted.open().is_empty());
    mounted.key(NamedKey::End);
    assert_eq!(pointed(&mounted).as_deref(), Some("Delete Inputs"));
    mounted.key(NamedKey::Home);
    mounted.keys(&[NamedKey::ArrowDown, NamedKey::ArrowDown]);
    assert_eq!(pointed(&mounted).as_deref(), Some("About"));
    mounted.key(NamedKey::Space);
    assert_eq!(mounted.selected().as_deref(), Some("about"));
    mounted.key(NamedKey::Enter);
    assert_eq!(*mounted.picked.borrow(), ["about"]);
    assert_eq!(*deleted.borrow(), ["button"]);
}

/// A press on an action does what its control does and neither chooses nor activates its row.
#[test]
fn pressing_a_node_s_action_chooses_nothing() {
    let (mut mounted, deleted) = deleting();
    let delete = telar::inspect::snapshot(&mounted.tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Delete Layout")
        .expect("Layout's action");
    let (x, y) = telar::testing::center(delete.rect);
    mounted.send(press(x, y));
    mounted.send(release(x, y));
    assert_eq!(*deleted.borrow(), ["layout"]);
    assert_eq!(mounted.selected(), None);
    assert!(mounted.picked.borrow().is_empty());
}

/// A tree each row of which holds a "Hide" switch and a "Delete" button, About's disabled, its node disabled too.
fn hiding_and_deleting() -> Mounted {
    let action = Template::new(move |node: Node| {
        Ok(vec![
            crate::switch(
                crate::SwitchProps::props()
                    .label(format!("Hide {}", node.label))
                    .label_hidden(true)
                    .build(),
            )?,
            crate::button(
                crate::ButtonProps::props()
                    .label(format!("Delete {}", node.label))
                    .disabled(&*node.id == "about")
                    .build(),
            )?,
        ])
    });
    let nodes = vec![
        node("inputs", "Inputs"),
        node("layout", "Layout").disabled(true),
        node("about", "About"),
    ];
    Mounted::focused(nodes, |props| props.action(action))
}

/// Each control a tree's action builds is a cell of its own: the arrows walk to each, Up and Down keeping the column, a disabled row's node passed over while its action is reached, and a disabled control passed over for the one before it.
#[test]
fn each_control_of_a_node_s_action_is_a_cell_the_arrows_reach() {
    let mut mounted = hiding_and_deleting();
    let stops: Vec<Role> = focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(
        stops,
        [Role::TreeGrid],
        "no control is a Tab stop of its own"
    );
    assert_eq!(pointed(&mounted).as_deref(), Some("Inputs"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(
        pointed(&mounted).as_deref(),
        Some("About"),
        "a disabled row's node is passed over"
    );
    mounted.key(NamedKey::Home);
    mounted.key(NamedKey::ArrowUp);
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(pointed(&mounted).as_deref(), Some("Hide Inputs"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(pointed(&mounted).as_deref(), Some("Delete Inputs"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(
        pointed(&mounted).as_deref(),
        Some("Delete Inputs"),
        "a row's last cell goes no further"
    );
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(
        pointed(&mounted).as_deref(),
        Some("Delete Layout"),
        "a disabled row's action is reached"
    );
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(
        pointed(&mounted).as_deref(),
        Some("Hide About"),
        "a disabled control is passed over for the one before it"
    );
    mounted.key(NamedKey::ArrowUp);
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(pointed(&mounted).as_deref(), Some("Hide Layout"));
    mounted.key(NamedKey::Space);
    let hide = telar::inspect::snapshot(&mounted.tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Switch && node.name == "Hide Layout")
        .expect("Layout's switch");
    assert_eq!(hide.toggled, Some(telar::Toggled::On), "Space flipped it");
    assert_eq!(mounted.selected(), None);
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(
        pointed(&mounted).as_deref(),
        Some("Hide Layout"),
        "a disabled row's node is no cell to come back to"
    );
}

/// A reader moving to a control of a node's action puts the tree grid's cursor on its cell and the keyboard on the tree.
#[test]
fn a_reader_reaching_a_node_s_action_moves_the_cursor_there() {
    let mut mounted = hiding_and_deleting();
    let tree = focus::tab_order()
        .into_iter()
        .find(|stop| stop.role == Role::TreeGrid)
        .expect("the tree grid")
        .id;
    let delete = telar::inspect::snapshot(&mounted.tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Delete Inputs")
        .and_then(|node| node.id)
        .expect("Inputs' delete button");
    focus::perform(delete.id, focus::AccessAction::Focus);
    relayout_if_dirty();
    let _ = mounted.tree.commands();
    assert_eq!(focus::current(), Some(tree));
    assert_eq!(pointed(&mounted).as_deref(), Some("Delete Inputs"));
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(pointed(&mounted).as_deref(), Some("Hide Inputs"));
}

/// The name of the control holding the keyboard, as a reader hears it.
fn focused(tree: &Mounted) -> Option<String> {
    telar::inspect::snapshot(&tree.tree.commands())
        .into_iter()
        .find(|node| node.focused)
        .map(|node| node.name)
}

/// A field in a node's action is a cell of its own and no Tab stop: Enter hands it the keyboard, the arrows then moving through its text rather than the tree, and Escape hands the keyboard back to the tree with the cursor on that cell.
#[test]
fn a_field_in_a_node_s_action_is_a_cell_enter_enters_and_escape_leaves() {
    let action = Template::one(move |node: Node| {
        crate::text_input(
            crate::TextInputProps::props()
                .label(format!("Rename {}", node.label))
                .label_hidden(true)
                .value(signal(node.label.to_string()))
                .build(),
        )
    });
    let mut mounted = Mounted::focused(catalog(), |props| props.action(action));
    let stops: Vec<Role> = focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(
        stops,
        [Role::TreeGrid],
        "the field is no Tab stop of its own"
    );
    mounted.key(NamedKey::End);
    assert_eq!(pointed(&mounted).as_deref(), Some("Rename Inputs"));
    mounted.key(NamedKey::Enter);
    assert_eq!(focused(&mounted).as_deref(), Some("Rename Inputs"));
    mounted.key(NamedKey::ArrowRight);
    assert!(
        mounted.open().is_empty(),
        "inside, the arrows are the field's"
    );
    mounted.key(NamedKey::Escape);
    assert_eq!(focused(&mounted).as_deref(), Some("Components"));
    assert_eq!(pointed(&mounted).as_deref(), Some("Rename Inputs"));
    mounted.key(NamedKey::Home);
    assert_eq!(pointed(&mounted).as_deref(), Some("Inputs"));
}

/// What is typed in a field of a node's action stays in it, the keyboard with it, as a node comes above it and a branch above it opens and shuts.
#[test]
fn a_node_keeps_the_text_typed_in_its_action_as_rows_come_and_go_above_it() {
    let action = Template::one(move |node: Node| {
        crate::text_input(
            crate::TextInputProps::props()
                .label(format!("Rename {}", node.label))
                .label_hidden(true)
                .value(signal(String::new()))
                .build(),
        )
    });
    let nodes = signal(catalog());
    let mut mounted = Mounted::focused(catalog(), |props| {
        let nodes = Reactive::of(move || nodes.get());
        props.items(nodes).action(action)
    });
    let field = |mounted: &Mounted| {
        relayout_if_dirty();
        telar::inspect::snapshot(&mounted.tree.commands())
            .into_iter()
            .find(|node| node.name == "Rename About" && node.role == Role::TextInput)
            .map(|node| {
                let typed = node
                    .value
                    .and_then(|value| value.text().map(str::to_string));
                (typed.unwrap_or_default(), node.focused)
            })
    };
    mounted.key(NamedKey::ArrowDown);
    mounted.key(NamedKey::ArrowDown);
    mounted.key(NamedKey::End);
    assert_eq!(pointed(&mounted).as_deref(), Some("Rename About"));
    mounted.key(NamedKey::Enter);
    mounted.type_char('A');
    mounted.type_char('b');
    let typed = Some(("Ab".to_string(), true));
    assert_eq!(field(&mounted), typed);

    nodes.update(|nodes| nodes.insert(0, node("new", "New")));
    assert_eq!(field(&mounted), typed, "a node came above");

    mounted.expanded.set(set(&["inputs"]));
    assert_eq!(field(&mounted), typed, "a branch above opened");

    mounted.expanded.set(set(&[]));
    assert_eq!(field(&mounted), typed, "and shut");
}

/// A row says its node's name, detail, state and place as they change, whether it is a leaf or becomes a branch.
#[test]
fn a_row_follows_what_its_node_now_says() {
    let nodes = signal(vec![node("a", "Alpha"), node("b", "Beta")]);
    let tree = Mounted::shaped(Vec::new(), 400.0, |props| {
        props.items(Reactive::of(move || nodes.get()))
    });
    let place = |name: &str| tree.row(name).position.map(|at| at.position.get());
    assert_eq!((place("Beta"), tree.row("Beta").expanded), (Some(2), None));

    nodes.update(|nodes| {
        let changed = nodes.remove(1).with_detail("new").disabled(true);
        nodes.insert(0, changed);
        nodes[0].label = "Gamma".into();
    });
    let row = tree.row("Gamma");
    assert_eq!(tree.names(), ["Gamma", "Alpha"]);
    assert_eq!(
        (place("Gamma"), row.description.as_deref(), row.enabled),
        (Some(1), Some("new"), false)
    );

    nodes.update(|nodes| nodes[0] = node("b", "Gamma").with_children([node("c", "Delta")]));
    let row = tree.row("Gamma");
    assert_eq!(
        (row.description, row.enabled, row.expanded),
        (None, true, Some(false))
    );
    tree.expanded.set(set(&["b"]));
    assert_eq!(tree.names(), ["Gamma", "Delta", "Alpha"]);
    assert_eq!(tree.row("Gamma").expanded, Some(true));
}
