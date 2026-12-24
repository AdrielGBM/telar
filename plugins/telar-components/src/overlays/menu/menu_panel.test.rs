use std::cell::RefCell;

use telar::testing::{
    Scoped, center, key_with, lay_out, moved, named, press, release, route, scoped,
};
use telar::{
    ComponentList, Container, MarkupCall, ModifiersState, RectStyle, ThemeTokens, markup,
    relayout_if_dirty,
};

use super::*;
use crate::layout::list::list::{GroupProps, ItemProps, ListTokens, group, item};
use crate::overlays::menu::context_menu::{ContextMenuProps, context_menu, is_context_menu_key};
use crate::overlays::menu::menu::{MenuProps, menu};
use crate::shared::declared_rows::{NoKey, Rows, RowsSink};
use crate::test_support::{drawn, fresh_layout_runtime};
use crate::{SeparatorProps, separator};
use telar::focus::Role;

const WINDOW: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 800.0,
    height: 300.0,
};

/// What a test menu is written as: rows that say their name into a shared record when picked, rules, headings and submenus.
#[derive(Clone)]
enum Line {
    Row(&'static str),
    Detailed(&'static str, &'static str),
    Disabled(&'static str),
    Rule,
    Heading(&'static str),
    Sub(&'static str, Vec<Line>),
}

type Said = Rc<RefCell<Vec<String>>>;

fn written(lines: Vec<Line>, said: &Said) -> Rows<NoKey> {
    let said = said.clone();
    markup(move |rows| {
        for line in &lines {
            declared(rows, line, &said)?;
        }
        Ok(())
    })
}

fn declared(rows: &mut RowsSink<NoKey>, line: &Line, said: &Said) -> Result<(), LayoutError> {
    let picked = |name: &'static str| {
        let said = said.clone();
        move |_| said.borrow_mut().push(name.to_string())
    };
    match line.clone() {
        Line::Row(name) => {
            let row = ItemProps::props().label(name).on_press(picked(name));
            MarkupCall::call(rows, row.build(), item)
        }
        Line::Detailed(name, detail) => {
            let row = ItemProps::props()
                .label(name)
                .detail(detail)
                .on_press(picked(name));
            MarkupCall::call(rows, row.build(), item)
        }
        Line::Disabled(name) => {
            let row = ItemProps::props()
                .label(name)
                .disabled(true)
                .on_press(picked(name));
            MarkupCall::call(rows, row.build(), item)
        }
        Line::Rule => MarkupCall::call(rows, SeparatorProps::props().build(), separator),
        Line::Heading(name) => {
            MarkupCall::call(rows, GroupProps::props().label(name).build(), group)
        }
        Line::Sub(name, lines) => {
            let sub = SubmenuProps::props()
                .label(name)
                .children(written(lines, said))
                .build();
            MarkupCall::call(rows, sub, submenu)
        }
    }
}

/// copiar · rule · [disabled] pegar · más ▸ hondo: the menu most of these tests open.
fn sample() -> Vec<Line> {
    vec![
        Line::Detailed("copiar", "ctrl+c"),
        Line::Rule,
        Line::Disabled("pegar"),
        Line::Sub("más", vec![Line::Row("hondo")]),
    ]
}

fn rows(count: usize) -> Vec<Line> {
    const NAMES: [&str; 30] = [
        "fila 0", "fila 1", "fila 2", "fila 3", "fila 4", "fila 5", "fila 6", "fila 7", "fila 8",
        "fila 9", "fila 10", "fila 11", "fila 12", "fila 13", "fila 14", "fila 15", "fila 16",
        "fila 17", "fila 18", "fila 19", "fila 20", "fila 21", "fila 22", "fila 23", "fila 24",
        "fila 25", "fila 26", "fila 27", "fila 28", "fila 29",
    ];
    NAMES[..count].iter().map(|name| Line::Row(name)).collect()
}

fn settle(tree: &ComponentList) {
    telar::testing::settle_motion();
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// A context menu of `lines` asked for at `at` in [`WINDOW`], laid out and drawn, over a record of what was picked and whether it asked to be closed.
fn opened_at(at: (f32, f32), lines: Vec<Line>) -> (Scoped<ComponentList>, Said) {
    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let closing = said.clone();
    let tree = scoped(|| {
        let menu = context_menu(
            ContextMenuProps::props()
                .target(crate::test_support::asked(crate::MenuPlace::At(at)))
                .on_close(move || closing.borrow_mut().push("cerrar".into()))
                .panel_width(120.0)
                .within(WINDOW)
                .children(written(lines, &said))
                .build(),
        )
        .unwrap();
        lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
        ComponentList::new(menu)
    });
    settle(&tree);
    (tree, said)
}

fn opened() -> (Scoped<ComponentList>, Said) {
    opened_at((40.0, 30.0), sample())
}

/// Every string the tree draws.
fn drawn_texts(tree: &ComponentList) -> Vec<String> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

fn shows(tree: &ComponentList, text: &str) -> bool {
    drawn_texts(tree).iter().any(|drawn| drawn == text)
}

fn panels() -> Vec<Rect> {
    drawn(Role::Menu)
}

fn bottom(rect: Rect) -> f32 {
    rect.y + rect.height
}

fn lists() -> Vec<FocusId> {
    focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Menu)
        .map(|exposed| exposed.id)
        .collect()
}

fn exposed_named(role: Role, rect: Rect) -> focus::Exposed {
    focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role && telar::visible_rect(exposed.node) == Some(rect))
        .expect("the control is exposed")
}

/// **The arrows step over what cannot be picked.** A separator is not a row and a disabled one is there to be read, not chosen — a menu that stops on either is one where the keyboard counts lines instead of offering answers.
#[test]
fn the_keyboard_walks_the_rows_that_can_be_picked() {
    let (mut tree, said) = opened();

    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::ArrowUp));
    route(&mut tree, &named(NamedKey::Enter));

    assert_eq!(
        *said.borrow(),
        vec!["cerrar", "copiar"],
        "{:?}",
        said.borrow()
    );
}

/// Rightwards into a submenu, with the cursor on its first row as a menu opened from the keyboard puts it; what is picked inside it is picked, and closes the whole menu.
#[test]
fn a_submenu_opens_beside_its_row_and_answers_the_keyboard() {
    let (mut tree, said) = opened();
    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    assert!(
        shows(&tree, "hondo"),
        "el submenú no se abrió: {:?}",
        drawn_texts(&tree)
    );

    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(
        *said.borrow(),
        vec!["cerrar", "hondo"],
        "{:?}",
        said.borrow()
    );
}

/// Enter and Space on a submenu's row open it as the rightward arrow does: a row that does nothing when it is committed is a row the keyboard cannot use.
#[test]
fn enter_on_a_submenu_s_row_opens_it_at_its_first_row() {
    for key in [NamedKey::Enter, NamedKey::Space] {
        let (mut tree, said) = opened();
        route(&mut tree, &named(NamedKey::End));
        route(&mut tree, &named(key.clone()));
        settle(&tree);
        assert!(shows(&tree, "hondo"), "{key:?} opened it");
        route(&mut tree, &named(NamedKey::Enter));
        assert_eq!(*said.borrow(), vec!["cerrar", "hondo"], "{key:?}");
    }
}

/// The leftward arrow and Escape each close the submenu alone, and leave the menu it opened from open, with its cursor where it was.
#[test]
fn the_leftward_arrow_and_escape_close_only_the_submenu() {
    for key in [NamedKey::ArrowLeft, NamedKey::Escape] {
        let (mut tree, said) = opened();
        route(&mut tree, &named(NamedKey::End));
        route(&mut tree, &named(NamedKey::ArrowRight));
        settle(&tree);
        route(&mut tree, &named(key.clone()));
        settle(&tree);
        assert!(!shows(&tree, "hondo"), "{key:?} closed the submenu");
        assert!(shows(&tree, "copiar"), "and left the menu open");
        assert!(
            said.borrow().is_empty(),
            "{key:?} closed nothing else: {:?}",
            said.borrow()
        );
        route(&mut tree, &named(NamedKey::ArrowRight));
        settle(&tree);
        assert!(
            shows(&tree, "hondo"),
            "the cursor stayed on the submenu's row"
        );
    }
}

/// A leftward arrow on the first panel is not a way out: there is nothing to its left to go back to.
#[test]
fn the_leftward_arrow_does_nothing_on_the_first_panel() {
    let (mut tree, said) = opened();
    route(&mut tree, &named(NamedKey::ArrowLeft));
    settle(&tree);
    assert!(shows(&tree, "copiar"));
    assert!(said.borrow().is_empty());
}

/// **A submenu opens by being pointed at, once the pointer rests on its row, and closes when the pointer moves to another row.**
///
/// The two halves are one behavior: what makes hovering back and forth across a list of submenus show one at a time is that an ordinary row closes whatever was open. Opening on the press alone made somebody click twice to reach a row they could already see the way to; opening the moment the pointer arrived flashed every submenu a pointer passed on its way down.
#[test]
fn pointing_at_a_submenu_opens_it() {
    let (mut tree, _said) = opened();
    assert!(
        !shows(&tree, "hondo"),
        "the submenu is closed, so its rows are not drawn"
    );

    let (x, y) = center(drawn(Role::MenuItem)[2]);
    route(&mut tree, &moved(x, y));
    settle(&tree);
    assert!(!shows(&tree, "hondo"), "the pointer only arrived");
    telar::testing::advance_time(crate::HoverTokens::current().submenu_delay());
    settle(&tree);
    assert!(shows(&tree, "hondo"), "el submenú no se abrió al apuntarlo");

    let (x, y) = center(drawn(Role::MenuItem)[0]);
    route(&mut tree, &moved(x, y));
    settle(&tree);
    assert!(!shows(&tree, "hondo"), "salir a otra fila no lo cerró");
}

/// The pointer resting on a row puts the keyboard's cursor there, so the arrows go on from where the hand left them.
#[test]
fn the_pointer_moves_the_cursor() {
    let (mut tree, said) = opened_at((40.0, 30.0), rows(3));
    let (x, y) = center(drawn(Role::MenuItem)[1]);
    route(&mut tree, &moved(x, y));
    settle(&tree);
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(*said.borrow(), vec!["cerrar", "fila 2"]);
}

/// Escape is done with it, and so is a press anywhere off the panel — while a press *on* it is not.
#[test]
fn every_way_out_says_so_once() {
    let (mut tree, said) = opened();
    let disabled = drawn(Role::MenuItem)[1];
    let (x, y) = center(disabled);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    assert!(
        said.borrow().is_empty(),
        "una pulsación en el panel lo cerró"
    );

    route(&mut tree, &press(380.0, 280.0));
    route(&mut tree, &release(380.0, 280.0));
    assert_eq!(*said.borrow(), vec!["cerrar"], "el clic fuera no lo cerró");
    route(&mut tree, &press(380.0, 280.0));
    route(&mut tree, &release(380.0, 280.0));
    assert_eq!(*said.borrow(), vec!["cerrar"], "una vez");
    drop(tree);

    let (mut tree, said) = opened();
    route(&mut tree, &named(NamedKey::Escape));
    assert_eq!(*said.borrow(), vec!["cerrar"], "escape no lo cerró");
}

/// Type-ahead walks a context menu's rows as it walks a `menu`'s: both are the same panel.
#[test]
fn a_typed_letter_takes_the_cursor_to_the_row_it_names() {
    let (mut tree, said) = opened_at(
        (40.0, 30.0),
        vec![Line::Row("abrir"), Line::Row("borrar"), Line::Row("buscar")],
    );
    telar::testing::reset_keyboard();
    route(
        &mut tree,
        &key_with(Key::Char('b'), ModifiersState::default()),
    );
    route(
        &mut tree,
        &key_with(Key::Char('u'), ModifiersState::default()),
    );
    route(&mut tree, &named(NamedKey::Enter));
    telar::testing::reset_keyboard();
    assert_eq!(*said.borrow(), vec!["cerrar", "buscar"]);
}

/// Thirty rows are taller than the window; the panel used to be pushed up to its top edge and still run off the bottom.
#[test]
fn a_long_menu_is_capped_to_the_window_and_scrolls_to_the_keyboard() {
    let (mut tree, _) = opened_at((40.0, 30.0), rows(30));
    let panel = panels()[0];
    assert_eq!(
        panel.y,
        30.0 + crate::shared::panel_pad(telar::ControlSize::Regular),
        "at the point"
    );
    assert!(
        bottom(panel) <= WINDOW.height,
        "inside the window: {panel:?}"
    );

    route(&mut tree, &named(NamedKey::End));
    settle(&tree);
    let last = *drawn(Role::MenuItem)
        .last()
        .expect("the rows are announced");
    assert!(
        last.y >= panel.y - 0.5 && bottom(last) <= bottom(panel) + 0.5,
        "the highlighted row is scrolled into the panel: {last:?} in {panel:?}"
    );
}

#[test]
fn a_menu_asked_for_near_the_bottom_opens_above_the_point() {
    let point = (40.0, 280.0);
    let (tree, _) = opened_at(point, rows(3));
    let panel = panels()[0];
    assert!(
        bottom(panel) <= point.1,
        "above the point it was asked at: {panel:?}"
    );
    assert!(shows(&tree, "fila 0"), "and whole");
}

/// A submenu opens against the panel it hangs from, its first row level with the row that opened it.
#[test]
fn a_submenu_opens_flush_beside_its_panel_and_level_with_its_row() {
    let mut lines = rows(2);
    lines.push(Line::Sub("más", rows(3)));
    let (mut tree, _) = opened_at((40.0, 30.0), lines);
    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);

    let found = panels();
    assert_eq!(found.len(), 2, "the submenu opened: {found:?}");
    let pad = crate::shared::panel_pad(telar::ControlSize::Regular);
    let (menu, sub) = (found[0], found[1]);
    assert_eq!(
        sub.x - pad,
        menu.x + menu.width + pad,
        "flush against the menu's edge"
    );
    let row = drawn(Role::MenuItem)[2];
    assert_eq!(
        sub.y, row.y,
        "its first row level with the row it opened from"
    );
}

/// Beside the right edge a submenu opens on the left of its row, and one low in the window is lifted to stay in it.
#[test]
fn a_submenu_opens_on_the_side_with_room_and_stays_in_the_window() {
    let mut lines = rows(4);
    lines.push(Line::Sub("más", rows(6)));
    let (mut tree, _) = opened_at((WINDOW.width - 100.0, 120.0), lines);
    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);

    let found = panels();
    assert_eq!(found.len(), 2, "the submenu opened: {found:?}");
    let (menu, sub) = (found[0], found[1]);
    assert!(
        sub.x + sub.width <= menu.x,
        "left of the menu: {sub:?} beside {menu:?}"
    );
    assert!(bottom(sub) <= WINDOW.height, "inside the window: {sub:?}");
}

/// A submenu's row says it opens a menu and whether that menu is showing; the submenu is a menu of its own.
#[test]
fn a_submenu_s_row_says_it_opens_a_menu_and_whether_it_is_open() {
    let (mut tree, _) = opened();
    let row = drawn(Role::MenuItem)[2];
    let said = exposed_named(Role::MenuItem, row);
    assert_eq!(said.has_popup, Some(telar::HasPopup::Menu));
    assert_eq!(said.expanded, Some(false));
    assert_eq!(
        exposed_named(Role::MenuItem, drawn(Role::MenuItem)[0]).has_popup,
        None,
        "a plain row opens nothing"
    );

    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    assert_eq!(exposed_named(Role::MenuItem, row).expanded, Some(true));
    assert_eq!(lists().len(), 2, "the submenu is a menu");
}

/// A row with a tick is a checkbox of the menu, and one of a set of choices a radio, each telling a reader whether it is on.
#[test]
fn ticked_rows_say_what_they_are_and_whether_they_are_on() {
    fresh_layout_runtime();
    focus::clear();
    let (rulers, light, dark) = (
        telar::signal(true),
        telar::signal(false),
        telar::signal(true),
    );
    let rows = markup(move |rows| {
        let ruled = ItemProps::props().label("Reglas").selected(rulers).build();
        MarkupCall::call(rows, ruled, item)?;
        for (name, on) in [("Claro", light), ("Oscuro", dark)] {
            let choice = ItemProps::props().label(name).selected(on).radio(true);
            MarkupCall::call(rows, choice.build(), item)?;
        }
        Ok(())
    });
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(crate::MenuPlace::At((0.0, 0.0))))
            .within(WINDOW)
            .children(rows)
            .build(),
    )
    .unwrap();
    lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
    let tree = ComponentList::new(menu);
    settle(&tree);
    let toggled = |role: Role| -> Vec<Option<telar::Toggle>> {
        focus::exposed()
            .into_iter()
            .filter(|exposed| exposed.role == role)
            .map(|exposed| exposed.toggled)
            .collect()
    };
    assert_eq!(
        toggled(Role::MenuItemCheckBox),
        vec![Some(telar::Toggle::On)]
    );
    assert_eq!(
        toggled(Role::MenuItemRadio),
        vec![Some(telar::Toggle::Off), Some(telar::Toggle::On)]
    );
}

/// Every row of a panel keeps the column a tick stands in once one row draws a tick, so the labels line up whether or not their row carries one.
#[test]
fn the_labels_line_up_when_one_row_carries_a_tick() {
    fresh_layout_runtime();
    focus::clear();
    let rulers = telar::signal(true);
    let rows = markup(move |rows| {
        let mode = SubmenuProps::props().label("Modo").build();
        MarkupCall::call(rows, mode, submenu)?;
        let ruled = ItemProps::props().label("Reglas").selected(rulers).build();
        MarkupCall::call(rows, ruled, item)
    });
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(crate::MenuPlace::At((0.0, 0.0))))
            .within(WINDOW)
            .children(rows)
            .build(),
    )
    .unwrap();
    lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
    let tree = ComponentList::new(menu);
    settle(&tree);
    let left_of = |needle: &str| {
        tree.commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Text { text, rect, .. } if text.as_ref() == needle => {
                    Some(rect.x)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{needle:?} is drawn"))
    };
    assert_eq!(left_of("Modo"), left_of("Reglas"));
}

/// The modes the submenu of the test that reports a key chooses between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Mode {
    System,
    Light,
    Dark,
}

/// A row committed in a submenu tells the menu's `on_activate` its key, wherever it stands, and closes the whole menu.
#[test]
fn a_row_committed_in_a_submenu_reports_its_key_to_the_menu() {
    fresh_layout_runtime();
    focus::clear();
    let picked = telar::signal(Vec::<Mode>::new());
    let rows = markup(|rows| {
        let modes = markup(|rows| {
            for (mode, name) in [
                (Mode::System, "Sistema"),
                (Mode::Light, "Claro"),
                (Mode::Dark, "Oscuro"),
            ] {
                let mode = ItemProps::props().key(mode).label(name);
                MarkupCall::call(rows, mode.build(), item)?;
            }
            Ok(())
        });
        let mode = SubmenuProps::props().label("Modo").children(modes).build();
        MarkupCall::call(rows, mode, submenu)
    });
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(crate::MenuPlace::At((0.0, 0.0))))
            .within(WINDOW)
            .on_activate(move |key| picked.update(|picked| picked.push(key)))
            .children(rows)
            .build(),
    )
    .unwrap();
    lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
    let mut tree = ComponentList::new(menu);
    settle(&tree);
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert_eq!(picked.get(), [Mode::Dark]);
    assert!(lists().is_empty(), "the whole menu closed");
}

/// A button that had the keyboard, and a menu shown while `open` holds, the way an application hosts one: closing it is the caller taking it out of the tree.
fn hosted(open: RwSignal<bool>, lines: Vec<Line>) -> (ComponentList, FocusId) {
    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let button = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| {})
    .stop(Role::Button);
    let button_id = button.focus_id().expect("a control");
    let menu = telar::ReactiveList::new(
        move || vec![open.get()],
        |shown: &bool| *shown,
        move |shown| -> Result<Box<dyn LayoutItem>, LayoutError> {
            if !shown {
                return Ok(box_item(Container::new(LayoutStyle::new(), vec![])?));
            }
            context_menu(
                ContextMenuProps::props()
                    .target(crate::test_support::asked(crate::MenuPlace::At((
                        40.0, 60.0,
                    ))))
                    .on_close(move || open.set(false))
                    .panel_width(120.0)
                    .within(WINDOW)
                    .children(written(lines.clone(), &said))
                    .build(),
            )
        },
        0.0,
    )
    .unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(button), box_item(menu)],
    )
    .unwrap();
    lay_out(root.layout_node(), WINDOW.width, WINDOW.height);
    let tree = ComponentList::new(root);
    settle(&tree);
    focus::request(button_id);
    (tree, button_id)
}

/// A context menu takes the keyboard as it opens, hands it to a submenu as the keys go there and back as they return, and gives it back to whatever held it when the menu goes.
#[test]
fn the_keyboard_goes_into_the_menu_follows_its_submenus_and_comes_back() {
    let mut lines = rows(2);
    lines.push(Line::Sub("más", rows(2)));
    let open = telar::signal(false);
    let (mut tree, button) = hosted(open, lines);

    open.set(true);
    settle(&tree);
    let menu = lists()[0];
    assert_eq!(focus::current(), Some(menu), "into the menu");

    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    let opened = lists();
    assert_eq!(opened.len(), 2, "the submenu opened: {opened:?}");
    assert_eq!(focus::current(), Some(opened[1]), "into the submenu");

    route(&mut tree, &named(NamedKey::ArrowLeft));
    settle(&tree);
    assert_eq!(focus::current(), Some(menu), "back to the menu");

    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    route(&mut tree, &named(NamedKey::Escape));
    settle(&tree);
    assert!(open.get(), "Escape in the submenu closes only the submenu");
    assert_eq!(
        focus::current(),
        Some(menu),
        "and the keyboard is back on the menu"
    );
    route(&mut tree, &named(NamedKey::Escape));
    settle(&tree);
    assert!(!open.get(), "Escape on the menu asked to be closed");
    assert_eq!(
        focus::current(),
        Some(button),
        "and the keyboard is back where it was"
    );
}

/// A pick closes the menu as Escape does, and the keyboard comes back the same way, from as deep as a submenu.
#[test]
fn a_pick_gives_the_keyboard_back_too() {
    let mut lines = rows(1);
    lines.push(Line::Sub("más", rows(2)));
    let open = telar::signal(false);
    let (mut tree, button) = hosted(open, lines);
    open.set(true);
    settle(&tree);
    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert!(!open.get());
    assert_eq!(focus::current(), Some(button));
}

/// Asked for from the keyboard, a context menu opens under the control the keyboard is on, the menu's offset away, with the cursor on its first row.
#[test]
fn a_menu_asked_for_from_the_keyboard_opens_under_the_focused_control() {
    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let control = Rect::new(40.0, 50.0, 100.0, 30.0);
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(crate::MenuPlace::FromKeyboard(
                control,
            )))
            .within(WINDOW)
            .children(written(rows(3), &said))
            .build(),
    )
    .unwrap();
    lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
    let mut tree = ComponentList::new(menu);
    settle(&tree);
    let panel = panels()[0];
    assert_eq!(
        panel.y - crate::shared::panel_pad(telar::ControlSize::Regular),
        bottom(control) + crate::shared::popup_offset(telar::ControlSize::Regular)
    );
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(*said.borrow(), vec!["fila 0"]);
}

/// How many of the frame's boxes wear the band of the keyboard's ring.
fn ringed(tree: &ComponentList) -> usize {
    let band = crate::shared::focus_ring().band;
    tree.commands()
        .iter()
        .filter(|command| match command {
            telar::DrawCommand::Rect { style, .. } => style
                .border
                .is_some_and(|border| border.paint.solid_color() == band),
            _ => false,
        })
        .count()
}

/// Opened from the keyboard, a menu shows where the keyboard is, a ring on the row its cursor rests on; opened by a press, it shows no ring, as a press that hands focus on shows none.
#[test]
fn a_menu_shows_the_keyboard_s_ring_only_when_the_keyboard_opened_it() {
    let open = |keyboard: bool| {
        fresh_layout_runtime();
        focus::clear();
        let said: Said = Rc::default();
        let props = ContextMenuProps::props().within(WINDOW);
        let props = match keyboard {
            true => props.target(crate::test_support::asked(crate::MenuPlace::FromKeyboard(
                Rect::new(40.0, 50.0, 100.0, 30.0),
            ))),
            false => {
                focus::pointer_took_over();
                props.target(crate::test_support::asked(crate::MenuPlace::At((
                    40.0, 60.0,
                ))))
            }
        };
        let tree = scoped(|| {
            let menu = context_menu(props.children(written(rows(3), &said)).build()).unwrap();
            lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
            ComponentList::new(menu)
        });
        settle(&tree);
        let menu = lists()[0];
        (focus::is_focus_visible(menu), ringed(&tree))
    };
    let (shows, rings) = open(true);
    assert!(shows, "the menu shows focus");
    assert!(rings > 0, "its cursor row wears the ring");
    assert_eq!(open(false), (false, 0));
}

/// A key is the keyboard taking over: walking a menu a press opened shows the ring on the row the cursor reaches.
#[test]
fn an_arrow_key_in_a_menu_opened_by_a_press_shows_the_ring() {
    fresh_layout_runtime();
    focus::clear();
    focus::pointer_took_over();
    let said: Said = Rc::default();
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(crate::MenuPlace::At((
                40.0, 60.0,
            ))))
            .within(WINDOW)
            .children(written(rows(3), &said))
            .build(),
    )
    .unwrap();
    lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
    let mut tree = ComponentList::new(menu);
    settle(&tree);
    assert_eq!(ringed(&tree), 0, "a press opened it, so no ring yet");

    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    assert!(ringed(&tree) > 0, "the arrow key shows the ring");
}

#[test]
fn the_context_menu_key_and_shift_f10_ask_for_a_context_menu() {
    assert!(is_context_menu_key(&Key::Named(NamedKey::ContextMenu)));
    telar::testing::reset_keyboard();
    assert!(!is_context_menu_key(&Key::Named(NamedKey::F10)));
    assert!(!is_context_menu_key(&Key::Char('m')));
}

/// The rows, the tokens, the keyboard and the submenus of a menu are the panel's, not the opener's: a `menu` opened from its button and a `context_menu` opened at a point show the same panel.
#[test]
fn both_openers_open_the_same_panel() {
    let window = Rect::new(0.0, 0.0, 800.0, 600.0);
    let lines = || {
        vec![
            Line::Detailed("copiar", "ctrl+c"),
            Line::Rule,
            Line::Heading("más"),
            Line::Disabled("pegar"),
            Line::Sub("compartir", rows(2)),
        ]
    };
    let shape = |tree: &mut ComponentList, said: &Said| {
        settle(tree);
        let panel = panels()[0];
        let rows: Vec<(f32, f32)> = drawn(Role::MenuItem)
            .iter()
            .map(|row| (row.width, row.height))
            .collect();
        let paint = tree
            .commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Rect { style, .. } if style.border.is_some() => Some(**style),
                _ => None,
            })
            .expect("the panel is painted");
        let texts = drawn_texts(tree)
            .into_iter()
            .filter(|text| text != "Abrir")
            .collect::<Vec<_>>();
        route(tree, &named(NamedKey::End));
        route(tree, &named(NamedKey::ArrowRight));
        settle(tree);
        let sub = panels().get(1).copied().expect("the submenu opened");
        route(tree, &named(NamedKey::End));
        route(tree, &named(NamedKey::Enter));
        settle(tree);
        (
            panel.width,
            panel.height,
            sub.width,
            rows,
            paint,
            texts,
            said.borrow().clone(),
        )
    };

    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let mut tree = scoped(|| {
        let opened = context_menu(
            ContextMenuProps::props()
                .target(crate::test_support::asked(crate::MenuPlace::At((
                    40.0, 30.0,
                ))))
                .within(window)
                .children(written(lines(), &said))
                .build(),
        )
        .unwrap();
        lay_out(opened.layout_node(), window.width, window.height);
        ComponentList::new(opened)
    });
    let at_a_point = shape(&mut tree, &said);
    drop(tree);

    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let mut tree = scoped(|| {
        let dropped = menu(
            MenuProps::props()
                .trigger(crate::test_support::menu_trigger("Abrir"))
                .children(written(lines(), &said))
                .build(),
        )
        .unwrap();
        let placed = Container::new(telar::LayoutStyle::row(), vec![dropped]).unwrap();
        lay_out(placed.layout_node(), window.width, window.height);
        ComponentList::new(placed)
    });
    settle(&tree);
    focus::focus_next();
    route(&mut tree, &named(NamedKey::Enter));
    let from_a_button = shape(&mut tree, &said);

    assert_eq!(at_a_point, from_a_button);
    assert_eq!(
        at_a_point.6,
        vec!["fila 1"],
        "a pick in the submenu, in both"
    );
}

/// A theme in one of two schemes, with every color a menu could fall back to told apart.
#[derive(Clone)]
struct Scheme {
    dark: bool,
    menus: Option<MenuTokens>,
}

impl Scheme {
    fn pick(&self, light: Color, dark: Color) -> Color {
        if self.dark { dark } else { light }
    }
}

impl telar::ThemeTokens for Scheme {
    fn surface(&self) -> Color {
        self.pick(
            Color::rgba(0.98, 0.98, 0.97, 1.0),
            Color::rgba(0.11, 0.11, 0.13, 1.0),
        )
    }
    fn border(&self) -> Color {
        self.pick(
            Color::rgba(0.85, 0.85, 0.84, 1.0),
            Color::rgba(0.26, 0.26, 0.3, 1.0),
        )
    }
    fn ink(&self) -> Color {
        self.pick(
            Color::rgba(0.1, 0.1, 0.12, 1.0),
            Color::rgba(0.93, 0.93, 0.95, 1.0),
        )
    }
    fn muted(&self) -> Color {
        self.pick(
            Color::rgba(0.45, 0.45, 0.5, 1.0),
            Color::rgba(0.6, 0.6, 0.66, 1.0),
        )
    }
    fn radius(&self) -> f32 {
        4.0
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(menus) = self.menus {
            extensions.insert(menus);
        }
    }
}

/// The paint of the first panel drawn: the first box with a frame.
fn panel_paint(tree: &ComponentList) -> RectStyle {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Rect { style, .. } if style.border.is_some() => Some(**style),
            _ => None,
        })
        .expect("the panel is painted")
}

/// The color a string is drawn in.
fn ink_of(tree: &ComponentList, needle: &str) -> Color {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Text { text, style, .. } if text.as_ref() == needle => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{needle:?} is drawn"))
}

/// Every color comes from the theme in force, and a switch of scheme while the menu is open repaints it.
#[test]
fn the_panel_is_drawn_from_the_theme_in_force_in_light_and_in_dark() {
    use telar::{BorderRadius, Paint};

    let light = Scheme {
        dark: false,
        menus: None,
    };
    let dark = Scheme {
        dark: true,
        menus: None,
    };
    telar::set_theme(light.clone());
    let (tree, _) = opened();
    let panel = panel_paint(&tree);
    assert_eq!(panel.fill, Some(Paint::Solid(light.surface())));
    assert_eq!(
        panel.border.map(|border| border.paint),
        Some(Paint::Solid(light.border()))
    );
    assert_eq!(panel.radius, BorderRadius::all(light.radius_surface()));
    assert_eq!(ink_of(&tree, "copiar"), light.ink());
    assert_eq!(ink_of(&tree, "ctrl+c"), light.muted());
    assert_eq!(ink_of(&tree, "pegar"), light.muted(), "disabled");

    telar::set_theme(dark.clone());
    relayout_if_dirty();
    let panel = panel_paint(&tree);
    assert_eq!(panel.fill, Some(Paint::Solid(dark.surface())));
    assert_eq!(
        panel.border.map(|border| border.paint),
        Some(Paint::Solid(dark.border()))
    );
    assert_eq!(ink_of(&tree, "copiar"), dark.ink());
    assert_eq!(ink_of(&tree, "ctrl+c"), dark.muted());
}

/// The row under the keyboard wears the theme's hover wash in the corner every list's rows share.
#[test]
fn the_highlighted_row_wears_the_theme_s_hover_wash() {
    use telar::{BorderRadius, Paint};

    telar::set_theme(Scheme {
        dark: false,
        menus: None,
    });
    let (mut tree, _) = opened();
    route(&mut tree, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    let row = drawn(Role::MenuItem)[0];
    let lit = tree
        .commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Rect { rect, style }
                if rect.width == row.width && rect.height == row.height && style.fill.is_some() =>
            {
                Some(**style)
            }
            _ => None,
        })
        .expect("the highlighted row is painted");
    assert_eq!(lit.fill, Some(Paint::Solid(crate::shared::hover_wash())));
    assert_eq!(lit.radius, BorderRadius::all(crate::shared::radius_item()));
    assert_eq!(
        row.height,
        ListTokens::current().row_height(ControlSize::Regular)
    );
}

/// The theme's menu tokens set every menu's geometry, its colors are the theme's roles, and one menu's `style` amends its panel's paint last.
#[test]
fn the_theme_s_tokens_set_a_menu_s_geometry_and_its_style_amends_the_panel() {
    use telar::{BorderRadius, Paint, ShapeStyle};

    let blue = Color::rgba(0.1, 0.1, 0.9, 1.0);
    telar::set_theme(Scheme {
        dark: false,
        menus: Some(MenuTokens {
            radius: Some(3.0),
            row_height: Some(36.0),
            ..MenuTokens::default()
        }),
    });
    fresh_layout_runtime();
    let said: Said = Rc::default();
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(crate::MenuPlace::At((0.0, 0.0))))
            .within(WINDOW)
            .style(Rc::new(move |style: RectStyle, _: telar::Rect| RectStyle {
                border: None,
                ..style.with_fill(blue)
            }))
            .children(written(vec![Line::Row("copiar")], &said))
            .build(),
    )
    .unwrap();
    lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
    let tree = ComponentList::new(menu);
    settle(&tree);
    let panel = tree
        .commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Rect { style, .. } if style.fill.is_some() => Some(**style),
            _ => None,
        })
        .expect("the panel is painted");
    assert_eq!(panel.fill, Some(Paint::Solid(blue)), "the caller's fill");
    assert_eq!(panel.radius, BorderRadius::all(3.0), "the theme's radius");
    assert_eq!(panel.border, None, "and the caller's amendment last");
    assert_eq!(drawn(Role::MenuItem)[0].height, 36.0);
}

/// A panel is as wide as its widest row, so a long label and the detail beside it are both said in full, and never narrower than its tokens' width.
#[test]
fn a_panel_widens_to_its_widest_row() {
    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let tree = scoped(|| {
        let menu = context_menu(
            ContextMenuProps::props()
                .target(crate::test_support::asked(crate::MenuPlace::At((0.0, 0.0))))
                .within(WINDOW)
                .children(written(
                    vec![Line::Detailed(
                        "a rather long label here",
                        "and a long detail too",
                    )],
                    &said,
                ))
                .build(),
        )
        .unwrap();
        lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
        ComponentList::new(menu)
    });
    settle(&tree);
    let width_of = |needle: &str| {
        tree.commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Text { text, rect, .. } if text.as_ref() == needle => {
                    Some(rect.width)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{needle:?} is drawn"))
    };
    let label = width_of("a rather long label here");
    let measured = telar::measure_text(
        "a rather long label here",
        None,
        f32::INFINITY,
        &telar::Inherited::initial().text,
    )
    .0;
    assert!(
        label >= measured - 0.5,
        "the label is whole: {label} of {measured}"
    );
    assert!(panels()[0].width > MenuTokens::current().width(ControlSize::Regular));
    drop(tree);

    let (_tree, _) = opened_at((40.0, 30.0), rows(2));
    assert_eq!(
        panels()[0].width,
        120.0 - crate::shared::panel_pad(telar::ControlSize::Regular) * 2.0,
        "short rows keep the least width"
    );
}

/// "Modo" (plain) · "Reducir" (a switch bound to the returned signal, flipped by its own `on_press`) · "Reglas" (ticked), as a menu with the given number of ticked rows.
fn switching(ticked: bool) -> (Scoped<ComponentList>, RwSignal<bool>, Said) {
    switching_at(ControlSize::Regular, ticked)
}

fn switching_at(size: ControlSize, ticked: bool) -> (Scoped<ComponentList>, RwSignal<bool>, Said) {
    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let closing = said.clone();
    let on = signal(false);
    let tree = scoped(|| {
        let rulers = telar::signal(true);
        let rows = markup(move |rows| {
            MarkupCall::call(
                rows,
                ItemProps::props().label("Modo").size(size).build(),
                item,
            )?;
            let reduce = ItemProps::props()
                .label("Reducir")
                .size(size)
                .selected(on)
                .switch(true)
                .build();
            MarkupCall::call(rows, reduce, item)?;
            if ticked {
                let ruled = ItemProps::props().label("Reglas").selected(rulers).build();
                MarkupCall::call(rows, ruled, item)?;
            }
            Ok(())
        });
        let menu = context_menu(
            ContextMenuProps::props()
                .target(crate::test_support::asked(crate::MenuPlace::At((
                    40.0, 30.0,
                ))))
                .on_close(move || closing.borrow_mut().push("cerrar".into()))
                .panel_width(160.0)
                .within(WINDOW)
                .children(rows)
                .build(),
        )
        .unwrap();
        lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
        ComponentList::new(menu)
    });
    settle(&tree);
    (tree, on, said)
}

fn text_rect(tree: &ComponentList, needle: &str) -> Rect {
    let mut found = None;
    telar::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Text { text, rect, .. } = command
            && text.as_ref() == needle
        {
            found.get_or_insert(telar::transform_clip_rect(matrix, *rect));
        }
    });
    found.unwrap_or_else(|| panic!("{needle:?} is drawn"))
}

/// The switch's track: the one box drawn at the size a row's switch is.
fn track_rect(tree: &ComponentList, size: ControlSize) -> Rect {
    let size = crate::controls::switch::switch::SwitchSize::row(size);
    let (width, height) = (
        size.knob * 2.0 + size.inset * 2.0,
        size.knob + size.inset * 2.0,
    );
    let mut found = None;
    telar::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, .. } = command
            && (rect.width - width).abs() < 0.01
            && (rect.height - height).abs() < 0.01
        {
            found.get_or_insert(telar::transform_clip_rect(matrix, *rect));
        }
    });
    found.expect("the switch is drawn")
}

fn switch_row(tree: &ComponentList) -> Rect {
    let _ = tree;
    exposed_named_by(Role::MenuItemCheckBox)
}

fn exposed_named_by(role: Role) -> Rect {
    let exposed = focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role)
        .expect("the row is exposed");
    telar::visible_rect(exposed.node).expect("the row is laid out")
}

/// A switch stands where a tick would not: the labels of a panel with one keep the x they have without.
#[test]
fn a_switch_row_leaves_the_tick_column_unclaimed() {
    let (tree, _, _) = switching(false);
    let flush = text_rect(&tree, "Modo").x;
    assert_eq!(flush, text_rect(&tree, "Reducir").x, "the labels are flush");
    drop(tree);
    let (ticked, _, _) = switching(true);
    assert!(
        text_rect(&ticked, "Modo").x > flush,
        "a tick still reserves its column: {} vs {}",
        text_rect(&ticked, "Modo").x,
        flush
    );
}

/// The switch sits at the end of the row, inside it, and is not a control of its own.
#[test]
fn a_switch_row_draws_its_switch_at_the_end_and_names_it_once() {
    let (tree, _, _) = switching(false);
    let row = switch_row(&tree);
    let track = track_rect(&tree, ControlSize::Regular);
    assert!(track.x + track.width <= row.x + row.width);
    assert!(
        track.x > text_rect(&tree, "Reducir").x,
        "the switch follows the label"
    );
    let checkboxes: Vec<_> = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::MenuItemCheckBox)
        .collect();
    assert_eq!(checkboxes.len(), 1);
    assert_eq!(checkboxes[0].toggled, Some(telar::Toggle::Off));
    assert!(
        focus::exposed()
            .iter()
            .all(|exposed| exposed.role != Role::Switch),
        "the drawn switch is hidden from readers"
    );
}

/// Click, Enter and Space each flip the setting, and none of them shuts the panel: it is a setting, not an action.
#[test]
fn a_switch_row_toggles_without_closing_the_panel() {
    let (mut tree, on, said) = switching(false);
    let (x, y) = center(switch_row(&tree));
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settle(&tree);
    assert!(on.get(), "a click switches it on");
    route(&mut tree, &moved(x, y));
    settle(&tree);

    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert!(!on.get(), "Enter switches it off");

    route(&mut tree, &named(NamedKey::Space));
    settle(&tree);
    assert!(on.get(), "Space switches it on");

    assert!(
        said.borrow().is_empty(),
        "the panel was never asked to close: {:?}",
        said.borrow()
    );
    assert_eq!(panels().len(), 1);
    let checkbox = focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::MenuItemCheckBox)
        .expect("the row is exposed");
    assert_eq!(checkbox.toggled, Some(telar::Toggle::On));

    route(&mut tree, &named(NamedKey::Escape));
    assert_eq!(*said.borrow(), vec!["cerrar"], "Escape still closes it");
}

/// A menu of `count` switches bound to no state, which each keep their own.
fn unbound_switches(count: usize) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    focus::clear();
    let tree = scoped(|| {
        let rows = markup(move |rows| {
            for index in 0..count {
                let row = ItemProps::props()
                    .label(format!("fila {index}"))
                    .switch(true)
                    .build();
                MarkupCall::call(rows, row, item)?;
            }
            Ok(())
        });
        let menu = context_menu(
            ContextMenuProps::props()
                .target(crate::test_support::asked(crate::MenuPlace::At((
                    40.0, 30.0,
                ))))
                .on_close(|| {})
                .within(WINDOW)
                .children(rows)
                .build(),
        )
        .unwrap();
        lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
        ComponentList::new(menu)
    });
    settle(&tree);
    tree
}

/// How many of the rows built are on.
fn rows_on() -> usize {
    focus::exposed()
        .iter()
        .filter(|exposed| exposed.toggled == Some(telar::Toggle::On))
        .count()
}

/// A menu builds only the rows its scroll shows, so the row whose state the menu keeps is built again as it is scrolled back to.
#[test]
fn a_row_that_keeps_its_own_state_has_it_still_when_scrolled_back_to() {
    let mut tree = unbound_switches(30);
    route(&mut tree, &named(NamedKey::Home));
    route(&mut tree, &named(NamedKey::Space));
    settle(&tree);
    assert_eq!(rows_on(), 1);

    route(&mut tree, &named(NamedKey::End));
    settle(&tree);
    assert!(!shows(&tree, "fila 0"), "the first row is no longer built");
    assert_eq!(rows_on(), 0);

    route(&mut tree, &named(NamedKey::Home));
    settle(&tree);
    assert!(shows(&tree, "fila 0"), "the first row is built again");
    assert_eq!(rows_on(), 1);
}

/// The track and knob follow the row's own size, as a standalone switch's follow its own.
#[test]
fn a_switch_row_scales_with_the_row_s_size() {
    let (tree, _, _) = switching(false);
    let regular = track_rect(&tree, ControlSize::Regular);
    drop(tree);
    let (tree, _, _) = switching_at(ControlSize::Large, false);
    let large = track_rect(&tree, ControlSize::Large);
    let scale = ControlSize::Large.scale();
    assert_eq!(
        (large.width, large.height),
        (regular.width * scale, regular.height * scale)
    );
}

/// A context menu's panel is padded at the menu's own size, and a submenu's row stands at the submenu's.
#[test]
fn a_context_menu_s_panel_and_a_submenu_s_row_stand_at_their_sizes() {
    for size in [ControlSize::Small, ControlSize::Large] {
        fresh_layout_runtime();
        focus::clear();
        let tree = scoped(|| {
            let rows = markup(move |rows| {
                let one = markup(move |rows| {
                    let one = ItemProps::props().label("Uno").size(size).build();
                    MarkupCall::call(rows, one, item)
                });
                let more = SubmenuProps::props().label("Más").size(size).children(one);
                MarkupCall::call(rows, more.build(), submenu)
            });
            let menu = context_menu(
                ContextMenuProps::props()
                    .target(crate::test_support::asked(crate::MenuPlace::At((
                        40.0, 30.0,
                    ))))
                    .size(size)
                    .within(WINDOW)
                    .children(rows)
                    .build(),
            )
            .unwrap();
            lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
            ComponentList::new(menu)
        });
        settle(&tree);
        let row = crate::test_support::drawn(Role::MenuItem)[0];
        assert_eq!(row.height, crate::metrics::row_height(size), "{size:?}");
        assert_eq!(row.y, 30.0 + crate::metrics::panel_pad(size), "{size:?}");
    }
}

/// In a right-to-left region the switch is at the row's left edge, its logical end.
#[test]
fn a_switch_row_puts_its_switch_at_the_logical_end_in_a_right_to_left_region() {
    telar::set_direction(telar::Direction::Rtl);
    let (tree, _, _) = switching(false);
    let row = switch_row(&tree);
    let track = track_rect(&tree, ControlSize::Regular);
    assert!(track.x < row.x + row.width / 2.0, "{track:?} in {row:?}");
    assert!(
        text_rect(&tree, "Reducir").x >= track.x + track.width,
        "the label is on the switch's right"
    );
    telar::set_direction(telar::Direction::Ltr);
}

/// The theme and the rulers after committing the row `steps` down a panel of a ticked row bound to the rulers and two choices bound to the theme, starting from the rulers on and the first choice chosen.
fn committed(steps: usize) -> (usize, bool) {
    fresh_layout_runtime();
    focus::clear();
    let (theme, rulers) = (signal(0usize), signal(true));
    let rows = markup(move |rows| {
        let ruled = ItemProps::props().label("Reglas").selected(rulers).build();
        MarkupCall::call(rows, ruled, item)?;
        for (at, name) in ["Claro", "Oscuro"].into_iter().enumerate() {
            let choice = ItemProps::props()
                .label(name)
                .selected(theme.is(at))
                .radio(true);
            MarkupCall::call(rows, choice.build(), item)?;
        }
        Ok(())
    });
    let mut tree = scoped(|| {
        let menu = context_menu(
            ContextMenuProps::props()
                .target(crate::test_support::asked(crate::MenuPlace::At((0.0, 0.0))))
                .within(WINDOW)
                .children(rows)
                .build(),
        )
        .unwrap();
        lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
        ComponentList::new(menu)
    });
    settle(&tree);
    for _ in 0..steps {
        route(&mut tree, &named(NamedKey::ArrowDown));
    }
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    (theme.get(), rulers.get())
}

/// A ticked row flips the state it is bound to, and a row of a set of choices chooses its value, staying chosen when committed again.
#[test]
fn a_committed_row_writes_the_state_it_is_bound_to() {
    assert_eq!(committed(1), (0, false), "the ticked row flips the rulers");
    assert_eq!(committed(3), (1, true), "the second choice is chosen");
    assert_eq!(committed(2), (0, true), "the first choice stays chosen");
}

/// In a right-to-left region the leftward arrow opens a submenu and the rightward one closes it, as each points the way a line reads on or back.
#[test]
fn right_to_left_the_arrows_open_and_close_a_submenu_the_other_way() {
    telar::set_direction(telar::Direction::Rtl);
    let (mut tree, said) = opened();
    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    assert!(!shows(&tree, "hondo"), "the rightward arrow points back");
    route(&mut tree, &named(NamedKey::ArrowLeft));
    settle(&tree);
    assert!(shows(&tree, "hondo"), "the leftward arrow opens it");
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    assert!(!shows(&tree, "hondo"), "and the rightward one closes it");
    assert!(shows(&tree, "copiar"), "leaving the menu open");
    assert!(said.borrow().is_empty());
    telar::set_direction(telar::Direction::Ltr);
}

/// A context menu of `rows`, asked for at a point in [`WINDOW`], laid out and drawn.
fn opened_with(rows: Rows<NoKey>) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    focus::clear();
    let tree = scoped(|| {
        let menu = context_menu(
            ContextMenuProps::props()
                .target(crate::test_support::asked(crate::MenuPlace::At((
                    40.0, 30.0,
                ))))
                .within(WINDOW)
                .children(rows)
                .build(),
        )
        .unwrap();
        lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
        ComponentList::new(menu)
    });
    settle(&tree);
    tree
}

fn icon() -> Children {
    Children::one(|| {
        crate::shared::glyph(
            crate::shared::GlyphProps::props()
                .shape(crate::shared::Mark::Check)
                .build(),
        )
    })
}

/// Once one row of a panel has something before its label, every row keeps that column, so the labels line up whether or not their row has an icon.
#[test]
fn the_labels_line_up_when_one_row_has_an_icon() {
    let tree = opened_with(markup(|rows| {
        let copy = ItemProps::props().label("Copiar").leading(icon()).build();
        MarkupCall::call(rows, copy, item)?;
        MarkupCall::call(rows, ItemProps::props().label("Pegar").build(), item)?;
        let share = SubmenuProps::props().label("Compartir").build();
        MarkupCall::call(rows, share, submenu)
    }));
    let copy = text_rect(&tree, "Copiar");
    assert_eq!(text_rect(&tree, "Pegar").x, copy.x);
    assert_eq!(text_rect(&tree, "Compartir").x, copy.x);
}

/// A row in the danger tone draws its label in the theme's danger color, as what cannot be undone does.
#[test]
fn a_row_in_the_danger_tone_is_drawn_in_it() {
    let tree = opened_with(markup(|rows| {
        let erase = ItemProps::props()
            .label("Borrar")
            .tone(telar::Tone::Danger)
            .build();
        MarkupCall::call(rows, erase, item)
    }));
    let danger = telar::Tone::Danger.color(telar::use_theme_tokens().ink());
    let mut color = None;
    for command in tree.commands().iter() {
        if let telar::DrawCommand::Text { text, style, .. } = command
            && text.as_ref() == "Borrar"
        {
            color = Some(style.color);
        }
    }
    assert_eq!(color, Some(danger.into()));
}

/// A group's heading is drawn over its rows and heard as the name of a group around them, never as a row of its own, and each row is counted among the group's alone.
#[test]
fn a_group_s_heading_is_heard_as_the_name_of_a_group_around_its_rows() {
    let tree = opened_with(markup(|rows| {
        MarkupCall::call(rows, ItemProps::props().label("Deshacer").build(), item)?;
        let clipboard = markup(|rows| {
            MarkupCall::call(rows, ItemProps::props().label("Cortar").build(), item)?;
            MarkupCall::call(rows, ItemProps::props().label("Copiar").build(), item)
        });
        let clipboard = GroupProps::props()
            .label("Portapapeles")
            .children(clipboard)
            .build();
        MarkupCall::call(rows, clipboard, group)
    }));
    assert!(shows(&tree, "Portapapeles"), "the heading is drawn");
    let nodes = telar::inspect::snapshot(&tree.commands());
    let rows: Vec<(&str, Option<&str>, Option<(u32, u32)>)> = nodes
        .iter()
        .filter(|node| node.role == Role::MenuItem)
        .map(|node| {
            let group = node
                .parent
                .map(|parent| &nodes[parent])
                .filter(|parent| parent.role == Role::NamedGroup)
                .map(|group| group.name.as_str());
            let place = node
                .position
                .map(|place| (place.position.get(), place.size.get()));
            (node.name.as_str(), group, place)
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Deshacer", None, Some((1, 1))),
            ("Cortar", Some("Portapapeles"), Some((1, 2))),
            ("Copiar", Some("Portapapeles"), Some((2, 2))),
        ]
    );
    let menu = nodes
        .iter()
        .position(|node| node.role == Role::Menu)
        .expect("the menu is read");
    let heard: Vec<(Role, &str)> = nodes
        .iter()
        .filter(|node| node.parent == Some(menu))
        .map(|node| (node.role.clone(), node.name.as_str()))
        .collect();
    assert_eq!(
        heard,
        [
            (Role::MenuItem, "Deshacer"),
            (Role::NamedGroup, "Portapapeles")
        ],
        "the heading is not said as a node of its own"
    );
    assert!(
        nodes.iter().all(|node| node.description.is_none()),
        "the heading describes no row"
    );
}

/// Opened from the keyboard, a menu rings the row its cursor is on; once the pointer rests on another row it moves the cursor there and the ring goes, as the keyboard is no longer what moves it, and the next key brings it back.
#[test]
fn the_pointer_resting_on_a_row_takes_the_ring_away_until_a_key() {
    fresh_layout_runtime();
    focus::clear();
    let said: Said = Rc::default();
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(crate::MenuPlace::FromKeyboard(
                Rect::new(40.0, 50.0, 100.0, 30.0),
            )))
            .within(WINDOW)
            .children(written(rows(3), &said))
            .build(),
    )
    .unwrap();
    lay_out(menu.layout_node(), WINDOW.width, WINDOW.height);
    let mut tree = ComponentList::new(menu);
    settle(&tree);
    assert!(ringed(&tree) > 0, "opened from the keyboard");
    let (x, y) = center(drawn(Role::MenuItem)[2]);
    route(&mut tree, &moved(x, y));
    settle(&tree);
    assert_eq!(ringed(&tree), 0, "the pointer moved the cursor");
    route(&mut tree, &named(NamedKey::ArrowUp));
    settle(&tree);
    assert!(ringed(&tree) > 0, "a key brings the ring back");
}
