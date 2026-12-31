use std::cell::RefCell;
use std::rc::Rc;

use telar::focus::Role;
use telar::testing::{Scoped, center, key_with, named, press, release, route};
use telar::{
    AccessNode, AvailableSpace, ComponentList, Container, Key, LayoutItem, LayoutStyle,
    ModifiersState, NamedKey, RwSignal, Toggled, compute_layout, inspect, signal,
};

use crate::test_support::{drawn, fresh_layout_runtime, options};
use crate::{ComboboxProps, Selection, combobox};

fn typefaces() -> crate::Rows<&'static str> {
    options([
        ("atlas", "Atlas Sans"),
        ("harbor", "Harbor Grotesk"),
        ("ledger", "Ledger Mono"),
        ("tally", "Tally Mono"),
    ])
}

fn settle(tree: &ComponentList) {
    for _ in 0..3 {
        telar::relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// `combobox` built from `props` with a button after it to Tab to, laid out at the top of a 400 by 300 window.
fn mounted(props: ComboboxProps<&'static str>) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    let tree = telar::testing::scoped(|| {
        let field = combobox(props).unwrap();
        let after = crate::button(crate::ButtonProps::props().label("After").build()).unwrap();
        let root = Container::new(LayoutStyle::new().flex_column(), vec![field, after]).unwrap();
        telar::backend::set_surface_size(telar::Size::new(400.0, 300.0));
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(300.0),
        )
        .unwrap();
        ComponentList::new(telar::WindowRoot::new(telar::box_item(root)))
    });
    settle(&tree);
    tree
}

fn read(tree: &ComponentList) -> Vec<AccessNode> {
    inspect::snapshot(&tree.commands())
}

fn field(tree: &ComponentList) -> AccessNode {
    read(tree)
        .into_iter()
        .find(|node| node.role == Role::EditableComboBox)
        .expect("a combobox typed into is exposed")
}

fn typed(tree: &ComponentList) -> String {
    field(tree)
        .value
        .and_then(|value| value.text().map(str::to_string))
        .unwrap_or_default()
}

fn is_open(tree: &ComponentList) -> bool {
    field(tree).expanded == Some(true)
}

fn shown(tree: &ComponentList) -> Vec<String> {
    read(tree)
        .into_iter()
        .filter(|node| node.role == Role::Option)
        .map(|node| node.name)
        .collect()
}

/// The option the field points a reader at, by name.
fn pointed(tree: &ComponentList) -> Option<String> {
    let nodes = read(tree);
    let at = nodes
        .iter()
        .find(|node| node.role == Role::EditableComboBox)?
        .active_descendant?;
    nodes
        .into_iter()
        .find(|node| node.id == Some(at))
        .map(|node| node.name)
}

fn button(tree: &ComponentList, name: &str) -> Option<AccessNode> {
    read(tree)
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == name)
}

fn focus_field() {
    let id = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::EditableComboBox)
        .expect("the field is a control")
        .id;
    telar::focus::request(id);
}

fn type_in(tree: &mut ComponentList, text: &str) {
    for c in text.chars() {
        route(tree, &key_with(Key::Char(c), ModifiersState::default()));
        settle(tree);
    }
}

fn key(tree: &mut ComponentList, key: NamedKey) {
    route(tree, &named(key));
    settle(tree);
}

fn tap(tree: &mut ComponentList, rect: telar::Rect) {
    let (x, y) = center(rect);
    route(tree, &press(x, y));
    route(tree, &release(x, y));
    settle(tree);
}

fn tap_button(tree: &mut ComponentList, name: &str) {
    let node = button(tree, name).unwrap_or_else(|| panic!("a button named {name}"));
    tap(tree, node.rect);
}

fn one(value: Option<&'static str>) -> (RwSignal<Option<&'static str>>, Selection<&'static str>) {
    let held = signal(value);
    (held, Selection::from(held))
}

fn several() -> (RwSignal<Vec<&'static str>>, Selection<&'static str>) {
    let rows = signal(Vec::new());
    (rows, Selection::from(rows))
}

#[test]
fn the_field_is_a_combobox_typed_into_that_opens_a_list_box() {
    let tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .children(typefaces())
            .build(),
    );
    let field = field(&tree);
    assert_eq!(field.name, "Typeface");
    assert_eq!(field.expanded, Some(false));
    assert_eq!(field.has_popup, Some(telar::HasPopup::ListBox));
}

#[test]
fn typing_narrows_the_list_and_enter_takes_the_first_match() {
    let (held, selection) = one(None);
    let picked = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&picked);
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .on_change(move |value| sink.borrow_mut().push(value))
            .children(typefaces())
            .build(),
    );
    focus_field();
    type_in(&mut tree, "mono");
    assert!(is_open(&tree));
    assert_eq!(shown(&tree), ["Ledger Mono", "Tally Mono"]);
    assert_eq!(pointed(&tree).as_deref(), Some("Ledger Mono"));
    let listbox = read(&tree)
        .into_iter()
        .find(|node| node.role == Role::ListBox)
        .expect("the list is a list box");
    assert_eq!(field(&tree).controls, listbox.id);
    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(pointed(&tree).as_deref(), Some("Tally Mono"));
    key(&mut tree, NamedKey::ArrowUp);
    key(&mut tree, NamedKey::Enter);
    assert_eq!(held.get(), Some("ledger"));
    assert_eq!(*picked.borrow(), [vec!["ledger"]]);
    assert_eq!(typed(&tree), "Ledger Mono");
    assert!(!is_open(&tree));
}

#[test]
fn the_list_opens_whole_on_a_press_with_the_choice_held_under_the_cursor() {
    let (_, selection) = one(Some("harbor"));
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    assert_eq!(typed(&tree), "Harbor Grotesk");
    tap(&mut tree, drawn(Role::EditableComboBox)[0]);
    assert!(is_open(&tree));
    assert_eq!(
        shown(&tree).len(),
        4,
        "what the choice fills the field with narrows nothing"
    );
    assert_eq!(pointed(&tree).as_deref(), Some("Harbor Grotesk"));
    let chosen: Vec<String> = read(&tree)
        .into_iter()
        .filter(|node| node.role == Role::Option && node.toggled == Some(Toggled::On))
        .map(|node| node.name)
        .collect();
    assert_eq!(chosen, ["Harbor Grotesk"]);
}

#[test]
fn leaving_with_text_that_picked_nothing_puts_back_the_choice_held() {
    let (held, selection) = one(Some("atlas"));
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::End);
    type_in(&mut tree, " Bold");
    assert_eq!(typed(&tree), "Atlas Sans Bold");
    key(&mut tree, NamedKey::Tab);
    assert_eq!(typed(&tree), "Atlas Sans");
    assert_eq!(held.get(), Some("atlas"));
    assert!(!is_open(&tree));
}

#[test]
fn leaving_an_emptied_field_lets_the_choice_go() {
    let (held, selection) = one(Some("atlas"));
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::End);
    for _ in "Atlas Sans".chars() {
        key(&mut tree, NamedKey::Backspace);
    }
    key(&mut tree, NamedKey::Tab);
    assert_eq!(held.get(), None);
    assert_eq!(typed(&tree), "");
}

#[test]
fn escape_shuts_the_list_and_then_puts_back_what_the_field_showed() {
    let (held, selection) = one(Some("tally"));
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::End);
    key(&mut tree, NamedKey::Backspace);
    assert!(is_open(&tree));
    key(&mut tree, NamedKey::Escape);
    assert!(!is_open(&tree));
    assert_eq!(
        typed(&tree),
        "Tally Mon",
        "the first Escape only shuts the list"
    );
    key(&mut tree, NamedKey::Escape);
    assert_eq!(typed(&tree), "Tally Mono");
    assert_eq!(held.get(), Some("tally"));
}

/// The arrows walk the open list from the field, which keeps the keyboard: the field keeps its ring and points a reader at the row the cursor is on, and that row wears the cursor's highlight rather than a ring of its own.
#[test]
fn the_field_keeps_the_ring_while_the_arrows_walk_the_rows() {
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::ArrowDown);
    key(&mut tree, NamedKey::ArrowDown);
    crate::test_support::assert_walked_from_beside(
        &tree,
        Role::EditableComboBox,
        Role::Option,
        "Harbor Grotesk",
    );
}

/// Opened by a press, the list rings none of its rows, the one the cursor starts on included.
#[test]
fn the_list_opened_by_a_press_rings_no_row() {
    let (_, selection) = one(Some("harbor"));
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    tap(&mut tree, drawn(Role::EditableComboBox)[0]);
    assert!(is_open(&tree));
    assert_eq!(
        crate::test_support::ringed_rows(&tree, Role::Option),
        Vec::<String>::new()
    );
}

#[test]
fn the_keys_open_the_shut_list_where_they_say() {
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::ArrowDown);
    assert!(is_open(&tree));
    assert_eq!(pointed(&tree).as_deref(), Some("Atlas Sans"));
    key(&mut tree, NamedKey::Escape);
    key(&mut tree, NamedKey::ArrowUp);
    assert!(is_open(&tree));
    assert_eq!(pointed(&tree).as_deref(), Some("Tally Mono"));
}

#[test]
fn nothing_found_says_so_in_place_of_the_rows() {
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .empty(crate::EmptyContent::new(|| {
                crate::EmptyStateProps::props()
                    .title("No typeface by that name")
                    .build()
            }))
            .children(typefaces())
            .build(),
    );
    focus_field();
    type_in(&mut tree, "zzz");
    assert!(telar::testing::find_text(&tree, "No typeface by that name"));
    assert!(shown(&tree).is_empty());
    assert!(!is_open(&tree), "no list is showing");
    assert_eq!(field(&tree).controls, None, "there is no list to point at");
}

#[test]
fn the_text_typed_is_reported_and_loading_is_said_as_a_status() {
    let queries = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&queries);
    let loading = signal(true);
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .loading(loading)
            .on_query(move |query| sink.borrow_mut().push(query))
            .children(typefaces())
            .build(),
    );
    focus_field();
    type_in(&mut tree, "atl");
    assert_eq!(*queries.borrow(), ["a", "at", "atl"]);
    assert!(telar::testing::find_text(&tree, "Loading…"));
    assert!(
        read(&tree).iter().any(|node| node.role == Role::Status),
        "a reader hears the options are on their way"
    );
    assert_eq!(
        shown(&tree),
        ["Atlas Sans"],
        "the rows found so far still show"
    );
    loading.set(false);
    settle(&tree);
    assert!(!telar::testing::find_text(&tree, "Loading…"));
}

#[test]
fn a_creating_combobox_offers_a_row_for_what_names_no_option() {
    let created = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&created);
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .on_create(move |typed| sink.borrow_mut().push(typed))
            .children(typefaces())
            .build(),
    );
    focus_field();
    type_in(&mut tree, "Ledger Mono");
    assert_eq!(
        shown(&tree),
        ["Ledger Mono"],
        "an exact label offers nothing"
    );
    for _ in " Mono".chars() {
        key(&mut tree, NamedKey::Backspace);
    }
    assert_eq!(shown(&tree), ["Ledger Mono", "Create “Ledger”"]);
    type_in(&mut tree, "wood");
    assert_eq!(shown(&tree), ["Create “Ledgerwood”"]);
    assert_eq!(pointed(&tree).as_deref(), Some("Create “Ledgerwood”"));
    key(&mut tree, NamedKey::Enter);
    assert_eq!(*created.borrow(), ["Ledgerwood"]);
    assert!(!is_open(&tree));
}

#[test]
fn a_creating_combobox_keeps_nothing_of_the_rows_it_offered_for_each_letter() {
    let tree = RefCell::new(mounted(
        ComboboxProps::props()
            .label("Typeface")
            .on_create(|_: String| {})
            .children(typefaces())
            .build(),
    ));
    focus_field();
    type_in(&mut tree.borrow_mut(), "a");
    let held: [_; 3] = crate::test_support::held_each_round(|| {
        type_in(&mut tree.borrow_mut(), "bcdef");
        for _ in "bcdef".chars() {
            key(&mut tree.borrow_mut(), NamedKey::Backspace);
        }
    });
    assert_eq!(held[0], held[2], "{held:?}");
}

#[test]
fn a_combobox_of_several_keeps_its_choices_as_tags_each_removed_by_its_button() {
    let (rows, selection) = several();
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typefaces")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    focus_field();
    type_in(&mut tree, "mono");
    key(&mut tree, NamedKey::Enter);
    assert!(is_open(&tree), "the list stays open");
    assert_eq!(typed(&tree), "", "the text goes once it picked");
    let listbox = read(&tree)
        .into_iter()
        .find(|node| node.role == Role::ListBox)
        .expect("the list is a list box");
    assert!(listbox.multiselectable);
    type_in(&mut tree, "atl");
    key(&mut tree, NamedKey::Enter);
    assert_eq!(rows.get(), vec!["ledger", "atlas"]);
    assert!(button(&tree, "Remove Atlas Sans").is_some());
    assert!(button(&tree, "Remove Ledger Mono").is_some());

    key(&mut tree, NamedKey::Backspace);
    assert_eq!(
        rows.get(),
        vec!["atlas"],
        "Backspace in an empty field takes the last tag, in the order the options are declared"
    );
    tap_button(&mut tree, "Remove Atlas Sans");
    assert!(rows.get().is_empty());
    assert!(button(&tree, "Remove Atlas Sans").is_none());
}

#[test]
fn a_combobox_of_several_reports_every_change_the_person_makes_as_the_choices_held() {
    let (rows, selection) = several();
    let heard = Rc::new(RefCell::new(Vec::<Vec<&'static str>>::new()));
    let sink = Rc::clone(&heard);
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typefaces")
            .value(selection)
            .on_change(move |rows| sink.borrow_mut().push(rows))
            .on_clear(|| {})
            .children(typefaces())
            .build(),
    );
    focus_field();
    type_in(&mut tree, "mono");
    key(&mut tree, NamedKey::Enter);
    type_in(&mut tree, "atl");
    key(&mut tree, NamedKey::Enter);
    type_in(&mut tree, "harb");
    key(&mut tree, NamedKey::Enter);
    key(&mut tree, NamedKey::Backspace);
    tap_button(&mut tree, "Remove Atlas Sans");
    rows.set(vec!["tally", "atlas"]);
    settle(&tree);
    tap_button(&mut tree, "Clear");
    assert_eq!(
        *heard.borrow(),
        [
            vec!["ledger"],
            vec!["ledger", "atlas"],
            vec!["ledger", "atlas", "harbor"],
            vec!["atlas", "harbor"],
            vec!["harbor"],
            vec![],
        ],
        "picks, Backspace, a tag's button and Clear, in the order chosen; the app's own write runs nothing"
    );
}

#[test]
fn a_combobox_of_one_reports_the_choice_it_lets_go_as_none_held() {
    let (_, selection) = one(Some("atlas"));
    let heard = Rc::new(RefCell::new(Vec::<Vec<&'static str>>::new()));
    let sink = Rc::clone(&heard);
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .on_change(move |held| sink.borrow_mut().push(held))
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::End);
    for _ in "Atlas Sans".chars() {
        key(&mut tree, NamedKey::Backspace);
    }
    key(&mut tree, NamedKey::Tab);
    assert_eq!(*heard.borrow(), [Vec::<&'static str>::new()]);
}

#[test]
fn picking_a_chosen_row_again_takes_it_away() {
    let (rows, selection) = several();
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typefaces")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::ArrowDown);
    key(&mut tree, NamedKey::Enter);
    assert_eq!(rows.get(), vec!["atlas"]);
    key(&mut tree, NamedKey::Enter);
    assert!(rows.get().is_empty());
}

#[test]
fn the_clear_button_empties_the_choice_and_the_text() {
    let (held, selection) = one(Some("atlas"));
    let cleared = Rc::new(RefCell::new(0));
    let sink = Rc::clone(&cleared);
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .on_clear(move || *sink.borrow_mut() += 1)
            .children(typefaces())
            .build(),
    );
    tap_button(&mut tree, "Clear");
    assert_eq!(held.get(), None);
    assert_eq!(typed(&tree), "");
    assert_eq!(*cleared.borrow(), 1);
    assert!(button(&tree, "Clear").is_none(), "nothing is left to clear");
}

#[test]
fn without_on_clear_there_is_no_clear_button() {
    let (_, selection) = one(Some("atlas"));
    let tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    assert!(button(&tree, "Clear").is_none());
}

#[test]
fn a_disabled_combobox_says_so_and_does_not_open() {
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .disabled(true)
            .children(typefaces())
            .build(),
    );
    assert!(!field(&tree).enabled);
    tap(&mut tree, drawn(Role::EditableComboBox)[0]);
    assert!(!is_open(&tree));
}

#[test]
fn a_press_on_an_option_picks_it_and_a_press_on_the_field_keeps_the_list_open() {
    let (held, selection) = one(None);
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    tap(&mut tree, drawn(Role::EditableComboBox)[0]);
    assert!(is_open(&tree));
    tap(&mut tree, drawn(Role::EditableComboBox)[0]);
    assert!(
        is_open(&tree),
        "pressing the field again moves the caret, not the list"
    );
    tap(&mut tree, drawn(Role::Option)[2]);
    assert_eq!(held.get(), Some("ledger"));
    assert_eq!(typed(&tree), "Ledger Mono");
    assert!(!is_open(&tree));
}

/// Erasing the text takes the cursor off the rows, so Enter shuts the list and picks nothing; the downward arrow goes on to the first row.
#[test]
fn erasing_the_text_leaves_enter_nothing_to_pick() {
    let (held, selection) = one(Some("ledger"));
    let mut tree = mounted(
        ComboboxProps::props()
            .label("Typeface")
            .value(selection)
            .children(typefaces())
            .build(),
    );
    focus_field();
    key(&mut tree, NamedKey::End);
    for _ in "Ledger Mono".chars() {
        key(&mut tree, NamedKey::Backspace);
    }
    assert!(is_open(&tree));
    assert_eq!(shown(&tree).len(), 4);
    assert_eq!(pointed(&tree), None);

    key(&mut tree, NamedKey::Enter);
    assert!(!is_open(&tree));
    assert_eq!(typed(&tree), "");
    key(&mut tree, NamedKey::Tab);
    assert_eq!(held.get(), None);

    focus_field();
    type_in(&mut tree, "a");
    key(&mut tree, NamedKey::Backspace);
    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(pointed(&tree).as_deref(), Some("Atlas Sans"));
}
