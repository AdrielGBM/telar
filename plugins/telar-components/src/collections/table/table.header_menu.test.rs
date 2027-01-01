use super::*;
use crate::{ContextMenuProps, context_menu};

type Sort = Vec<TableSort<&'static str>>;

/// The files in a window, in a [`context_menu`] of the application's holding a row called "Rename", told of every sort asked for.
fn stage(walked: bool, sort: RwSignal<Sort>, heard: &Rc<RefCell<Vec<Sort>>>) -> Stage {
    let heard = Rc::clone(heard);
    Stage::new(move || {
        let target = Children::one(move || {
            let heard = Rc::clone(&heard);
            let props = TableProps::props()
                .children(content(columns(), files))
                .sort(sort)
                .on_sort_change(move |sort| heard.borrow_mut().push(sort))
                .label("Files");
            match walked {
                true => table(props.on_activate(|_| {}).build()),
                false => table(props.build()),
            }
        });
        context_menu(
            ContextMenuProps::props()
                .target(target)
                .children(crate::test_support::menu_items(&["Rename"]))
                .build(),
        )
        .expect("the menu builds")
    })
}

fn by(column: &'static str, direction: SortDirection) -> TableSort<&'static str> {
    TableSort { column, direction }
}

const RADIO: Role = Role::MenuItemRadio;

/// The names of the rows of the menu open, in order.
fn rows_of(stage: &Stage) -> Vec<String> {
    let of_menu = |node: &AccessNode| matches!(node.role, Role::MenuItem | Role::MenuItemRadio);
    let rows = stage.read().into_iter().filter(of_menu);
    rows.map(|node| node.name).collect()
}

/// The menu of a grid's header, asked for with the context-menu key or Shift+F10 with the cursor there, sorts by its column either way, adds it to the others and stops sorting by it, saying each time which way it sorts now, and gives the keyboard back to the grid with the cursor still on the header.
#[test]
fn the_keyboard_sorts_every_way_from_the_menu_of_a_grid_s_header() {
    let (sort, heard) = (signal(Sort::new()), Rc::default());
    let mut stage = stage(true, sort, &heard);
    stage.focus(Role::Grid);
    stage.key(NamedKey::ArrowUp);
    let header = (Role::ColumnHeader, "Name".to_string());
    assert_eq!(stage.at(), Some(header.clone()));

    stage.key(NamedKey::ContextMenu);
    assert_eq!(rows_of(&stage), ["Sort ascending", "Sort descending"]);
    assert_eq!(stage.at(), Some((RADIO, "Sort ascending".to_string())));
    stage.key(NamedKey::ArrowDown);
    stage.key(NamedKey::Enter);
    assert_eq!(sort.peek(), [by("name", SortDirection::Descending)]);
    assert_eq!(rows_of(&stage), Vec::<String>::new());
    assert_eq!(stage.at(), Some(header.clone()));

    stage.shift(NamedKey::F10);
    let row = |name| stage.node(RADIO, name).toggled;
    assert_eq!(row("Sort ascending"), Some(telar::Toggled::Off));
    assert_eq!(row("Sort descending"), Some(telar::Toggled::On));
    stage.key(NamedKey::End);
    assert_eq!(
        stage.at(),
        Some((Role::MenuItem, "Stop sorting".to_string()))
    );
    stage.key(NamedKey::Enter);
    assert_eq!(sort.peek(), []);
    assert_eq!(stage.at(), Some(header));

    sort.set(vec![by("size", SortDirection::Descending)]);
    stage.settle();
    stage.key(NamedKey::ContextMenu);
    stage.key(NamedKey::End);
    assert_eq!(
        stage.at(),
        Some((Role::MenuItem, "Add to the sort".to_string()))
    );
    stage.key(NamedKey::Enter);
    let both = [
        by("size", SortDirection::Descending),
        by("name", SortDirection::Ascending),
    ];
    assert_eq!(sort.peek(), both);
    assert_eq!(
        heard.borrow().as_slice(),
        [
            vec![by("name", SortDirection::Descending)],
            vec![],
            both.to_vec()
        ],
        "the application hears each sort asked for, and not the one it wrote"
    );
}

/// From its menu a column the rows are sorted by with others turns where it stands among them, and goes from among them, leaving the others as they are.
#[test]
fn a_column_sorting_with_others_turns_and_goes_in_place() {
    let (sort, heard) = (signal(Sort::new()), Rc::default());
    let mut stage = stage(true, sort, &heard);
    let (name, size) = (
        by("name", SortDirection::Ascending),
        by("size", SortDirection::Ascending),
    );
    sort.set(vec![name.clone(), size.clone()]);
    stage.settle();

    stage.secondary_click(Role::ColumnHeader, "Name");
    stage.click(RADIO, "Sort descending");
    assert_eq!(
        sort.peek(),
        [by("name", SortDirection::Descending), size.clone()]
    );
    stage.secondary_click(Role::ColumnHeader, "Name");
    stage.click(Role::MenuItem, "Stop sorting");
    assert_eq!(sort.peek(), [size]);
}

/// A finger held on a header opens its menu, which sorts from there, and the keyboard is then where the header is.
#[test]
fn a_finger_held_on_a_header_sorts_from_its_menu() {
    for (walked, at) in [(true, Role::ColumnHeader), (false, Role::Button)] {
        let (sort, heard) = (signal(Sort::new()), Rc::default());
        let mut stage = stage(walked, sort, &heard);
        stage.long_press(Role::ColumnHeader, "Size");
        assert_eq!(rows_of(&stage), ["Sort ascending", "Sort descending"]);
        assert_eq!(sort.peek(), [], "the finger lifted sorts nothing");
        stage.click(RADIO, "Sort descending");
        assert_eq!(sort.peek(), [by("size", SortDirection::Descending)]);
        assert_eq!(stage.at(), Some((at, "Size".to_string())));

        stage.long_press(Role::ColumnHeader, "Size");
        stage.click(Role::MenuItem, "Stop sorting");
        assert_eq!(sort.peek(), []);
        stage.long_press(Role::ColumnHeader, "Name");
        stage.click(RADIO, "Sort ascending");
        stage.long_press(Role::ColumnHeader, "Size");
        stage.click(Role::MenuItem, "Add to the sort");
        assert_eq!(
            sort.peek(),
            [
                by("name", SortDirection::Ascending),
                by("size", SortDirection::Ascending)
            ]
        );
    }
}

/// In a table read, the button that sorts by a column opens the same menu from the keyboard, which goes back to it.
#[test]
fn the_keyboard_opens_the_menu_of_a_read_table_s_header_from_its_button() {
    let (sort, heard) = (signal(Sort::new()), Rc::default());
    let mut stage = stage(false, sort, &heard);
    stage.focus(Role::Button);
    stage.shift(NamedKey::F10);
    assert_eq!(rows_of(&stage), ["Sort ascending", "Sort descending"]);
    stage.key(NamedKey::ArrowDown);
    stage.key(NamedKey::Enter);
    assert_eq!(sort.peek(), [by("name", SortDirection::Descending)]);
    assert_eq!(stage.at(), Some((Role::Button, "Name".to_string())));

    stage.key(NamedKey::ContextMenu);
    stage.key(NamedKey::Escape);
    assert_eq!(rows_of(&stage), Vec::<String>::new());
    assert_eq!(stage.at(), Some((Role::Button, "Name".to_string())));
}

/// The menu the application put around the table goes on answering for the rows and for a header with nothing to sort, by the pointer and the keyboard.
#[test]
fn the_application_s_own_menu_answers_everywhere_but_on_a_sortable_header() {
    let (sort, heard) = (signal(Sort::new()), Rc::default());
    let mut stage = stage(true, sort, &heard);
    for (role, name) in [(Role::GridCell, "beta.txt"), (Role::ColumnHeader, "Kind")] {
        stage.secondary_click(role.clone(), name);
        assert_eq!(rows_of(&stage), ["Rename"], "{name}");
        stage.key(NamedKey::Escape);
        stage.long_press(role, name);
        assert_eq!(rows_of(&stage), ["Rename"], "{name}");
        stage.key(NamedKey::Escape);
    }
    stage.focus(Role::Grid);
    stage.key(NamedKey::ContextMenu);
    assert_eq!(rows_of(&stage), ["Rename"]);
    stage.key(NamedKey::Escape);
    stage.key(NamedKey::ArrowUp);
    stage.key(NamedKey::ContextMenu);
    assert_eq!(rows_of(&stage), ["Sort ascending", "Sort descending"]);
}
