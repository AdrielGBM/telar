use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::__markup::{MarkupCall, MarkupFlow, markup};
use telar::backend::dispatch_overlays;
use telar::testing::{named, press, release, route};
use telar::{
    AvailableSpace, ComponentList, Delivery, Event, KeyPress, LayoutStyle, compute_layout,
    relayout_if_dirty,
};

use telar::{
    Children, CloseCause, ControlSize, LayoutItem, NamedKey, Reactive, Rect, RwSignal,
    layout_signal, signal,
};

use crate::collections::list::item::{GroupProps, ItemProps, group, item};
use crate::overlays::menu::context_menu::*;
use crate::overlays::menu::menu::*;
use crate::overlays::menu::menu_panel::{SubmenuProps, submenu};
use crate::shared::declared_rows::{NoKey, Rows};
use crate::shared::dropdown;
use crate::shared::panel_pad;
use crate::test_support::{Does, Done, doing, menu_trigger};
use crate::{TextInputProps, text_input};

fn panel_width() -> f32 {
    dropdown::width(ControlSize::Regular, None)
}

/// A row keyed by its label, which is what the menu's `on_activate` reports of it, disabled where `disabled` says.
fn row(label: &'static str, disabled: bool) -> ItemProps<&'static str> {
    ItemProps::props()
        .key(label)
        .label(label)
        .disabled(disabled)
        .build()
}

/// A row per label, each keyed by its label.
fn rows(labels: &'static [&'static str]) -> Rows<&'static str> {
    markup(move |rows| {
        for label in labels {
            MarkupCall::call(rows, row(label, false), item)?;
        }
        Ok(())
    })
}

/// A row named by where it stands, as a row of a menu that tells no `on_activate` is.
fn unkeyed(label: &'static str) -> ItemProps {
    ItemProps::props().label(label).build()
}

/// A row per label, each named by where it stands. Enough for the tests that care about the trigger and the panel rather than about what a row reports.
fn labelled(labels: &'static [&'static str]) -> Rows<NoKey> {
    markup(move |rows| {
        for label in labels {
            MarkupCall::call(rows, unkeyed(label), item)?;
        }
        Ok(())
    })
}

/// A row per label and whether it is disabled, each keyed by its label.
fn rows_disabled(labels: &'static [(&'static str, bool)]) -> Rows<&'static str> {
    markup(move |rows| {
        for (label, disabled) in labels {
            MarkupCall::call(rows, row(label, *disabled), item)?;
        }
        Ok(())
    })
}

/// A menu of `rows` under a button called "Actions", telling `seen` the key of each row committed, laid out in a 400px square.
fn reporting(
    rows: Rows<&'static str>,
    seen: RwSignal<Option<&'static str>>,
) -> Box<dyn LayoutItem> {
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("Actions"))
            .on_activate(move |key| seen.set(Some(key)))
            .children(rows)
            .build(),
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        item.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    item
}

/// A compact trigger does not squeeze the panel. The panel is at least as wide as the trigger its call places, and taking that width outright turned a `File` button into a 40px sheet with one character per line — every item wrapped down its own column.
#[test]
fn a_narrow_filled_trigger_still_opens_a_readable_panel() {
    crate::test_support::fresh_layout_runtime();
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("File"))
            .children(labelled(&["New", "Open…", "Save", "Import STEP…"]))
            .build(),
    )
    .unwrap();
    telar::place_item(item.layout_node(), |style| {
        style.width(telar::SizeDimension::Percent(1.0))
    })
    .unwrap();
    let root_node = item.layout_node();
    let row = telar::new_container(
        LayoutStyle::new().flex_row().width(44.0).height(400.0),
        &[root_node],
    )
    .unwrap();
    let window = telar::new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[row],
    )
    .unwrap();
    let mut tree = ComponentList::new(item);
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        window,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let _ = tree.commands();

    route(&mut tree, &press(20.0, 18.0));
    route(&mut tree, &release(20.0, 18.0));
    relayout_if_dirty();
    let _ = tree.commands();

    let widths: Vec<f32> = tree
        .commands()
        .iter()
        .filter_map(|c| match c {
            telar::DrawCommand::Rect { rect, .. } => Some(rect.width),
            _ => None,
        })
        .collect();
    assert!(
        widths
            .iter()
            .any(|w| *w >= panel_width() - panel_pad(telar::ControlSize::Regular) * 2.0 - 0.5),
        "the open panel should be at least {}px wide, got {widths:?}",
        panel_width()
    );
}

#[test]
fn a_width_the_call_places_is_the_triggers_and_the_panel_opens_as_wide() {
    crate::test_support::fresh_layout_runtime();
    let item = menu(
        MenuProps::props()
            .trigger(Children::one(|| {
                crate::button(
                    crate::ButtonProps::props()
                        .label("File")
                        .variant(telar::Variant::Outline)
                        .build(),
                )
            }))
            .children(labelled(&["New", "Open…"]))
            .build(),
    )
    .unwrap();
    telar::place_item(item.layout_node(), |style| style.width(300.0)).unwrap();
    let root_node = item.layout_node();
    let window = telar::new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[root_node],
    )
    .unwrap();
    let mut tree = ComponentList::new(item);
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        window,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let widths = |tree: &mut ComponentList| -> Vec<f32> {
        tree.commands()
            .iter()
            .filter_map(|c| match c {
                telar::DrawCommand::Rect { rect, .. } => Some(rect.width),
                _ => None,
            })
            .collect()
    };
    let closed = widths(&mut tree);
    assert!(
        closed.contains(&300.0),
        "the trigger takes the placed width: {closed:?}"
    );

    route(&mut tree, &press(20.0, 18.0));
    route(&mut tree, &release(20.0, 18.0));
    relayout_if_dirty();
    let _ = tree.commands();
    let wide = |widths: &[f32]| {
        let least = 300.0 - panel_pad(telar::ControlSize::Regular) * 2.0 - 0.5;
        widths.iter().filter(|w| **w >= least).count()
    };
    let open = widths(&mut tree);
    assert!(
        wide(&open) > wide(&closed),
        "the panel opens at least as wide as the trigger: {open:?}"
    );
}

#[test]
fn builds_and_lays_out() {
    crate::test_support::fresh_layout_runtime();
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("Actions"))
            .children(labelled(&["Rename", "Duplicate", "Delete"]))
            .build(),
    )
    .unwrap();
    let root_node = item.layout_node();
    let root_rect = layout_signal(root_node).unwrap();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        root_node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    assert!(
        root_rect.get().height >= crate::shared::control_height(telar::ControlSize::Regular) - 0.5,
        "closed menu is at least the trigger tall: {:?}",
        root_rect.get()
    );
    let tree = ComponentList::new(item);
    let _ = tree.commands();
}

/// A menu was reachable by mouse and by nothing else: the trigger took no focus, so Tab passed it by, and the panel answered to no key at all. A menu is expected to answer the arrows, Home/End and Escape; here every one of them was absent, which is the difference between a control a keyboard user can operate and one they cannot.
#[test]
fn a_menu_can_be_opened_and_driven_from_the_keyboard() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let seen = signal(None::<&'static str>);
    let mut tree = ComponentList::new(reporting(rows(&["Rename", "Duplicate", "Delete"]), seen));

    telar::focus::focus_next();
    assert!(
        telar::focus::current().is_some(),
        "the trigger joined the tab order"
    );

    route(&mut tree, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(
        seen.get(),
        Some("Duplicate"),
        "the highlighted row is what commits"
    );
}

#[test]
fn enter_of_the_keypad_opens_a_menu_and_chooses_its_row() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let seen = signal(None::<&'static str>);
    let mut tree = ComponentList::new(reporting(rows(&["Rename", "Duplicate"]), seen));
    let enter = crate::test_support::on_the_keypad(telar::Key::Named(NamedKey::Enter));
    telar::focus::focus_next();
    route(&mut tree, &enter);
    relayout_if_dirty();
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &enter);
    assert_eq!(seen.get(), Some("Rename"));
}

/// Escape closes it even though the trigger holds focus: only a focused field gets Escape before the dismiss stack, and a trigger is the control the menu belongs to.
#[test]
fn escape_closes_a_menu_whose_trigger_holds_focus() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let seen = signal(None::<&'static str>);
    let mut tree = ComponentList::new(reporting(rows(&["Rename", "Duplicate"]), seen));

    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    route(&mut tree, &named(NamedKey::Escape));
    relayout_if_dirty();

    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(seen.get(), None, "Escape shut it before Enter could pick");
}

#[test]
fn a_menu_that_is_the_layout_root_opens_a_panel_whose_rows_take_a_press() {
    crate::test_support::fresh_layout_runtime();
    let seen = signal(None::<&'static str>);
    let mut tree = ComponentList::new(reporting(rows(&["Rename", "Duplicate", "Delete"]), seen));
    let _ = tree.commands();

    let tx = (panel_width() / 2.0) as f64;
    let ty = (crate::shared::control_height(telar::ControlSize::Regular) / 2.0) as f64;
    route(&mut tree, &press(tx, ty));
    route(&mut tree, &release(tx, ty));
    settle(&tree);

    let duplicate = crate::test_support::drawn(telar::focus::Role::MenuItem)[1];
    let (ox, oy) = telar::testing::center(duplicate);
    route(&mut tree, &press(ox, oy));
    route(&mut tree, &release(ox, oy));
    assert_eq!(seen.get(), Some("Duplicate"));
}

#[test]
fn committing_a_row_tells_on_activate_its_key_and_closes() {
    crate::test_support::fresh_layout_runtime();
    let seen = signal(None::<&'static str>);
    let item = reporting(rows(&["Rename", "Duplicate", "Delete"]), seen);
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    let _ = tree.commands();

    let tx = (panel_width() / 2.0) as f64;
    let ty = (crate::shared::control_height(telar::ControlSize::Regular) / 2.0) as f64;
    route(&mut tree, &press(tx, ty));
    route(&mut tree, &release(tx, ty));
    relayout_if_dirty();
    settle(&tree);

    let duplicate = crate::test_support::drawn(telar::focus::Role::MenuItem)[1];
    let (ox, oy) = telar::testing::center(duplicate);
    route(&mut tree, &press(ox, oy));
    route(&mut tree, &release(ox, oy));

    assert_eq!(seen.get(), Some("Duplicate"));
    assert!(
        !dispatch_overlays(&press(ox, oy)),
        "the menu closes after a pick"
    );
}

/// A row given no key runs its own `on_press` and tells `on_activate` nothing, since it has nothing to be told by.
#[test]
fn a_row_given_no_key_runs_its_on_press_alone() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let (seen, pressed) = (signal(None::<&'static str>), signal(0));
    let rows = markup(move |rows| {
        let rename = ItemProps::props()
            .label("Rename")
            .on_press(move |_| pressed.update(|count| *count += 1))
            .build();
        MarkupCall::call(rows, rename, item)
    });
    let mut tree = ComponentList::new(reporting(rows, seen));
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(pressed.get(), 1);
    assert_eq!(seen.get(), None);
}

/// A row that opens a file closes the menu before the file is read, and what it read still arrives.
#[test]
fn work_a_row_starts_arrives_though_the_menu_closed_as_the_row_was_pressed() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let opened = signal(None);
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("File"))
            .children(markup(move |rows| {
                let open_file = ItemProps::props()
                    .label("Open file…")
                    .on_press(move |_| {
                        telar::spawn_task(|| "poster.svg", move |name| opened.set(Some(name)));
                    })
                    .build();
                MarkupCall::call(rows, open_file, item)
            }))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    let closed = telar::inspect::snapshot(&tree.commands())
        .iter()
        .all(|node| node.role != telar::focus::Role::MenuItem);
    assert!(closed, "the menu closes as the row is pressed");

    let deadline = web_time::Instant::now() + std::time::Duration::from_secs(5);
    while opened.get().is_none() {
        assert!(
            web_time::Instant::now() < deadline,
            "the result never arrived"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
        telar::backend::drain_tasks();
    }
    assert_eq!(opened.get(), Some("poster.svg"));
}

/// What a menu could not say before, said end to end: a disabled row, a separator, and a heading are all *in* the list and none of them is a place the keyboard stops.
#[test]
fn the_keyboard_steps_over_what_it_cannot_commit() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let seen = signal(None::<&'static str>);
    let structured = markup(|rows| {
        MarkupCall::call(rows, row("Rename", false), item)?;
        MarkupCall::call(rows, row("Duplicate", true), item)?;
        MarkupCall::call(
            rows,
            crate::SeparatorProps::props().build(),
            crate::separator,
        )?;
        let danger = GroupProps::props()
            .label("Danger")
            .children(markup(|rows| {
                MarkupCall::call(rows, row("Delete", false), item)
            }))
            .build();
        MarkupCall::call(rows, danger, group)
    });
    let mut tree = ComponentList::new(reporting(structured, seen));

    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(
        seen.get(),
        Some("Delete"),
        "the disabled row, the rule and the heading are passed over"
    );
}

/// A disabled row does not commit when it is clicked either, which is the half a keyboard test cannot see.
#[test]
fn a_disabled_row_does_not_commit_on_a_tap() {
    crate::test_support::fresh_layout_runtime();
    let seen = signal(None::<&'static str>);
    let item = reporting(
        rows_disabled(&[("Rename", false), ("Duplicate", true)]),
        seen,
    );
    let mut tree = ComponentList::new(item);
    let _ = tree.commands();

    let tx = (panel_width() / 2.0) as f64;
    let ty = (crate::shared::control_height(telar::ControlSize::Regular) / 2.0) as f64;
    route(&mut tree, &press(tx, ty));
    route(&mut tree, &release(tx, ty));
    relayout_if_dirty();
    settle(&tree);

    let duplicate = crate::test_support::drawn(telar::focus::Role::MenuItem)[1];
    let (x, y) = telar::testing::center(duplicate);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    assert_eq!(seen.get(), None, "a disabled row commits nothing");
}

fn char_key(c: char) -> Event {
    Event::KeyPressed(KeyPress::typed(telar::Key::Char(c)))
}

/// Rename · Duplicate · Delete · [disabled] Deploy. Three rows share a first letter and the fourth is out of reach, which is the whole of what type-ahead has to tell apart.
fn typeahead_menu(seen: RwSignal<Option<&'static str>>) -> Box<dyn LayoutItem> {
    reporting(
        rows_disabled(&[
            ("Rename", false),
            ("Duplicate", false),
            ("Delete", false),
            ("Deploy", true),
        ]),
        seen,
    )
}

/// Opens a menu from the keyboard, types `typed`, commits, and reports the key of the row that committed.
fn typed_pick(typed: &str) -> Option<&'static str> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::testing::reset_keyboard();
    let seen = signal(None::<&'static str>);

    let mut tree = telar::testing::scoped(|| ComponentList::new(typeahead_menu(seen)));

    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    // The rows are built on this flush, so nothing can be searched until it has run.
    relayout_if_dirty();
    for c in typed.chars() {
        route(&mut tree, &char_key(c));
    }
    route(&mut tree, &named(NamedKey::Enter));

    let picked = seen.get();
    drop(tree);
    picked
}

/// The plain case, and the one a list of more than a screenful is unusable without: a letter takes the cursor to the row that starts with it instead of making the user arrow there.
#[test]
fn a_typed_letter_moves_the_cursor_to_the_row_it_names() {
    assert_eq!(typed_pick("d"), Some("Duplicate"), "`d` lands on Duplicate");
}

/// Refining holds still. `de` after `d` narrows toward a row rather than asking for the next one, which is why a multi-character query does not skip where the cursor already is.
#[test]
fn a_longer_query_narrows_instead_of_advancing() {
    assert_eq!(
        typed_pick("de"),
        Some("Delete"),
        "`de` narrows past Duplicate"
    );
}

/// A repeated letter cycles. `ddd` is not a query — no label could match it — it is "the next row starting with d", and it is the only way to reach the second of two rows sharing a first letter. The third press wraps back around, stepping over the disabled `Deploy` on the way: a row the keyboard may not stop on is not a search result either.
#[test]
fn a_repeated_letter_cycles_through_the_rows_that_share_it() {
    assert_eq!(
        typed_pick("dd"),
        Some("Delete"),
        "the second `d` advances to Delete"
    );
    assert_eq!(
        typed_pick("ddd"),
        Some("Duplicate"),
        "the third wraps past the disabled Deploy, back to Duplicate"
    );
}

/// A chord is a command, not a query. Without this, an application-level `Ctrl+S` reaching an open menu would silently walk its cursor to the first row starting with `s`.
#[test]
fn a_modified_character_is_not_a_search() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::testing::reset_keyboard();
    let seen = signal(None::<&'static str>);
    let mut tree = ComponentList::new(typeahead_menu(seen));

    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    route(
        &mut tree,
        &telar::testing::key_with(
            telar::Key::Char('d'),
            telar::ModifiersState {
                is_ctrl: true,
                ..Default::default()
            },
        ),
    );
    route(&mut tree, &named(NamedKey::Enter));
    telar::testing::reset_keyboard();

    assert_eq!(
        seen.get(),
        Some("Rename"),
        "the cursor stayed on Rename, where opening put it"
    );
}

/// A menu of three rows in a 400px square, laid out and drawn, with nothing focused.
fn mounted_menu() -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("Actions"))
            .children(labelled(&["Rename", "Duplicate", "Delete"]))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let tree = ComponentList::new(item);
    settle(&tree);
    tree
}

/// Lays `menu` out at the top of a 400px window, which is the room its panel opens in.
fn lay_out_in_window(menu: telar::NodeId) {
    let window = telar::new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[menu],
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    compute_layout(
        window,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
}

fn settle(tree: &ComponentList) {
    telar::testing::settle_motion();
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

fn exposed(role: telar::focus::Role) -> Option<telar::focus::FocusId> {
    telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role)
        .map(|exposed| exposed.id)
}

/// A menu button hands the keyboard to the menu it opens, which points a reader at the row its cursor is on; the trigger names that menu as what it controls.
#[test]
fn an_open_menu_takes_the_keyboard_into_its_list() {
    use telar::NamedKey;

    let mut tree = mounted_menu();
    telar::focus::focus_next();
    let trigger = telar::focus::current().expect("the trigger is a stop");
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);

    let list = exposed(telar::focus::Role::Menu).expect("the list is open");
    assert_eq!(telar::focus::current(), Some(list));
    assert_eq!(telar::focus::controls_state(trigger), Some(list));
    assert!(
        telar::focus::exposed()
            .iter()
            .all(|row| row.role != telar::focus::Role::Option
                && row.role != telar::focus::Role::ListBox),
        "a menu's rows are actions, not options of a list box"
    );
    assert!(
        telar::focus::active_descendant_state(list).is_some(),
        "the list points at the row its cursor is on"
    );
}

/// A window holding `menu` between a button called "Before" and one called "After".
fn beside_buttons(menu: Box<dyn LayoutItem>) -> ComponentList {
    let around = |label: &'static str| {
        crate::button(crate::ButtonProps::props().label(label).build()).unwrap()
    };
    let window = telar::Container::column(vec![around("Before"), menu, around("After")]).unwrap();
    lay_out_in_window(window.layout_node());
    let tree = ComponentList::new(window);
    settle(&tree);
    tree
}

fn focused_name(tree: &ComponentList) -> Option<String> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.focused)
        .map(|node| node.name)
}

/// Tab in an open menu, from a submenu as from its first panel, shuts all of it and goes on from the button it dropped from; Shift+Tab goes back.
#[test]
fn tab_shuts_a_menu_with_its_submenus_and_moves_on_from_its_button() {
    for (shift, in_submenu, lands) in [
        (false, false, "After"),
        (true, false, "Before"),
        (false, true, "After"),
        (true, true, "Before"),
    ] {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let open = signal(false);
        let rows = markup(|rows| {
            let export = SubmenuProps::props()
                .label("Export as")
                .children(labelled(&["PNG", "SVG"]))
                .build();
            MarkupCall::call(rows, export, submenu)
        });
        let mut tree = telar::testing::scoped(|| {
            beside_buttons(
                menu(
                    MenuProps::props()
                        .open(telar::OverlayOpen::from(open))
                        .trigger(crate::test_support::menu_trigger("File"))
                        .children(rows)
                        .build(),
                )
                .unwrap(),
            )
        });
        telar::focus::focus_next();
        telar::focus::focus_next();
        route(&mut tree, &named(NamedKey::ArrowDown));
        settle(&tree);
        if in_submenu {
            route(&mut tree, &named(NamedKey::ArrowRight));
            settle(&tree);
        }
        let tab = telar::testing::key_with(
            telar::Key::Named(NamedKey::Tab),
            telar::ModifiersState {
                is_shift: shift,
                ..Default::default()
            },
        );
        route(&mut tree, &tab);
        settle(&tree);
        assert!(!open.get());
        assert_eq!(
            focused_name(&tree).as_deref(),
            Some(lands),
            "shift {shift}, in a submenu {in_submenu}"
        );
    }
}

/// A menu is called what the button opening it is and a submenu what its row is, and while a submenu shows it holds the menu's keyboard.
#[test]
fn a_menu_is_named_by_its_button_and_a_submenu_by_its_row_the_deepest_holding_the_keyboard() {
    use telar::focus::Role;

    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let rows = markup(|rows| {
        let formats = markup(|rows| {
            for format in ["PNG", "SVG"] {
                MarkupCall::call(rows, ItemProps::props().label(format).build(), item)?;
            }
            Ok(())
        });
        let export = SubmenuProps::props()
            .label("Export as")
            .children(formats)
            .build();
        MarkupCall::call(rows, export, submenu)?;
        MarkupCall::call(rows, ItemProps::props().label("Close").build(), item)
    });
    let built = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("File"))
            .children(rows)
            .build(),
    )
    .unwrap();
    lay_out_in_window(built.layout_node());
    let mut tree = ComponentList::new(built);
    settle(&tree);
    let held = |tree: &ComponentList| {
        let nodes = telar::inspect::snapshot(&tree.commands());
        let held = nodes.iter().find(|node| node.focused).cloned()?;
        let cursor = nodes
            .iter()
            .find(|node| node.id.is_some() && node.id == held.active_descendant)?;
        Some((held.role, held.name, cursor.name.clone()))
    };

    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    assert_eq!(
        held(&tree),
        Some((Role::Menu, "File".to_string(), "Export as".to_string()))
    );
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    let in_submenu = Some((Role::Menu, "Export as".to_string(), "PNG".to_string()));
    assert_eq!(held(&tree), in_submenu);
    route(&mut tree, &named(NamedKey::ArrowLeft));
    settle(&tree);
    assert_eq!(
        held(&tree),
        Some((Role::Menu, "File".to_string(), "Export as".to_string())),
        "with the submenu shut, the menu holds it again"
    );
}

/// The menu `mounted_menu` builds, with a search field over its rows.
fn mounted_searched_menu() -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::testing::reset_keyboard();
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("Actions"))
            .search(true)
            .children(labelled(&["Rename", "Duplicate", "Delete"]))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let tree = ComponentList::new(item);
    settle(&tree);
    tree
}

/// Searched, a menu opened from the keyboard keeps it in its field while the arrows walk the rows: the field keeps its ring and points a reader at the row the cursor is on, and that row wears the cursor's highlight rather than a ring of its own.
#[test]
fn a_searched_menu_keeps_the_ring_in_its_field_while_the_arrows_walk_the_rows() {
    let mut tree = mounted_searched_menu();
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    crate::test_support::assert_walked_from_beside(
        &tree,
        telar::focus::Role::TextInput,
        telar::focus::Role::MenuItem,
        "Duplicate",
    );
}

/// Searched, a menu opened by a press and walked with the pointer rings none of its rows.
#[test]
fn a_searched_menu_walked_with_the_pointer_rings_no_row() {
    let mut tree = mounted_searched_menu();
    let (x, y) = telar::testing::center(crate::test_support::drawn(telar::focus::Role::Button)[0]);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settle(&tree);
    let delete = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::focus::Role::MenuItem && node.name == "Delete")
        .expect("the menu is open");
    let (x, y) = telar::testing::center(delete.rect);
    route(&mut tree, &telar::testing::moved(x, y));
    settle(&tree);
    assert_eq!(
        crate::test_support::ringed_rows(&tree, telar::focus::Role::MenuItem),
        Vec::<String>::new()
    );
}

/// With no search the keyboard is on the menu's rows themselves, so the row the arrows reach wears the ring.
#[test]
fn a_menu_with_no_search_rings_the_row_the_arrows_reach() {
    let mut tree = mounted_menu();
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    let nodes = telar::inspect::snapshot(&tree.commands());
    let list = nodes
        .iter()
        .find(|node| node.focused)
        .expect("a control holds the keyboard");
    assert_eq!(list.role, telar::focus::Role::Menu);
    let duplicate = nodes
        .iter()
        .find(|node| node.role == telar::focus::Role::MenuItem && node.name == "Duplicate")
        .expect("the row is shown");
    assert_eq!(list.active_descendant, duplicate.id);
    assert_eq!(
        crate::test_support::ringed_rows(&tree, telar::focus::Role::MenuItem),
        ["Duplicate"]
    );
}

/// However the menu goes — Escape, a pick, a press away — the keyboard comes back to the trigger, which is where it was before the menu took it.
#[test]
fn every_way_of_closing_a_menu_gives_the_keyboard_back_to_its_trigger() {
    use telar::NamedKey;

    let mut tree = mounted_menu();
    telar::focus::focus_next();
    let trigger = telar::focus::current().expect("the trigger is a stop");

    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    route(&mut tree, &named(NamedKey::Escape));
    settle(&tree);
    assert_eq!(telar::focus::current(), Some(trigger), "after Escape");
    assert!(telar::focus::is_focus_visible(trigger));
    assert_eq!(telar::focus::controls_state(trigger), None, "shut");

    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert_eq!(telar::focus::current(), Some(trigger), "after a pick");

    let (tx, ty) = (
        (panel_width() / 2.0) as f64,
        (crate::shared::control_height(telar::ControlSize::Regular) / 2.0) as f64,
    );
    route(&mut tree, &press(tx, ty));
    route(&mut tree, &release(tx, ty));
    settle(&tree);
    assert_eq!(
        telar::focus::current(),
        exposed(telar::focus::Role::Menu),
        "a menu opened by a press takes the keyboard too"
    );
    let away = (390.0, 390.0);
    telar::focus::blur_from_pointer(away.0 as f32, away.1 as f32);
    route(&mut tree, &press(away.0, away.1));
    route(&mut tree, &release(away.0, away.1));
    settle(&tree);
    assert_eq!(telar::focus::current(), Some(trigger), "after a press away");
    assert!(
        !telar::focus::is_focus_visible(trigger),
        "and without a ring, as the press that opened it left it"
    );
}

/// A key closing a menu a press opened is the keyboard taking over, though the menu's layer took the key: Escape, or Enter on the row the pointer rests on, gives the trigger back with its ring.
#[test]
fn a_key_closing_a_menu_a_press_opened_gives_the_trigger_back_with_its_ring() {
    let mut tree = mounted_menu();
    telar::focus::focus_next();
    let trigger = telar::focus::current().expect("the trigger is a stop");
    let (tx, ty) = (
        (panel_width() / 2.0) as f64,
        (crate::shared::control_height(telar::ControlSize::Regular) / 2.0) as f64,
    );
    for closing in [NamedKey::Escape, NamedKey::Enter] {
        route(&mut tree, &press(tx, ty));
        route(&mut tree, &release(tx, ty));
        settle(&tree);
        let menu = exposed(telar::focus::Role::Menu).expect("the press opened it");
        assert!(!telar::focus::is_focus_visible(menu), "opened by a press");
        if closing == NamedKey::Enter {
            let (x, y) =
                telar::testing::center(crate::test_support::drawn(telar::focus::Role::MenuItem)[1]);
            route(&mut tree, &telar::testing::moved(x, y));
            settle(&tree);
        }
        route(&mut tree, &named(closing.clone()));
        settle(&tree);
        assert_eq!(
            exposed(telar::focus::Role::Menu),
            None,
            "{closing:?} closed it"
        );
        assert_eq!(telar::focus::current(), Some(trigger), "{closing:?}");
        assert!(telar::focus::is_focus_visible(trigger), "{closing:?}");
    }
}

/// A context menu over a button the keyboard is on, opened with the context-menu key, and that button.
fn context_menu_opened_from_the_key() -> (ComponentList, telar::focus::FocusId) {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let target = Children::one(|| {
        crate::controls::button::button::button(
            crate::controls::button::button::ButtonProps::props()
                .label("Document")
                .on_press(|_| {})
                .build(),
        )
    });
    let item = context_menu(
        ContextMenuProps::props()
            .target(target)
            .children(labelled(&["Cut", "Copy"]))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(telar::WindowRoot::new(item));
    settle(&tree);
    telar::focus::focus_next();
    let holder = telar::focus::current().expect("the button is a stop");
    route(&mut tree, &named(NamedKey::ContextMenu));
    settle(&tree);
    let menu = exposed(telar::focus::Role::Menu).expect("the key opened the menu");
    assert!(
        telar::focus::is_focus_visible(menu),
        "opened from the keyboard"
    );
    (tree, holder)
}

/// A context menu is opened by no control, so a reader hears it unnamed rather than called what its target is.
#[test]
fn a_context_menu_is_not_named_by_its_target() {
    let (tree, _) = context_menu_opened_from_the_key();
    let nodes = telar::inspect::snapshot(&tree.commands());
    let held = nodes
        .iter()
        .find(|node| node.focused)
        .expect("the menu holds the keyboard");
    assert_eq!(
        (&held.role, held.name.as_str()),
        (&telar::focus::Role::Menu, "")
    );
}

/// A row picked with the pointer from a menu the keyboard opened gives the keyboard back as the press left it: the press is the last word on focus, though the menu's layer took it, so no ring.
#[test]
fn a_row_picked_with_the_pointer_gives_the_keyboard_back_without_a_ring() {
    let (mut tree, holder) = context_menu_opened_from_the_key();
    let (x, y) =
        telar::testing::center(crate::test_support::drawn(telar::focus::Role::MenuItem)[1]);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settle(&tree);
    assert_eq!(
        exposed(telar::focus::Role::Menu),
        None,
        "the pick closed it"
    );
    assert_eq!(telar::focus::current(), Some(holder));
    assert!(!telar::focus::is_focus_visible(holder));
}

/// Keyboard all the way through: a row picked with the keys gives the keyboard back ring and all.
#[test]
fn a_row_picked_with_the_keys_gives_the_keyboard_back_with_its_ring() {
    let (mut tree, holder) = context_menu_opened_from_the_key();
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert_eq!(
        exposed(telar::focus::Role::Menu),
        None,
        "the pick closed it"
    );
    assert_eq!(telar::focus::current(), Some(holder));
    assert!(telar::focus::is_focus_visible(holder));
}

/// A menu of three rows whose trigger stands `top` px down a 400 × 300 window, opened from the keyboard, with the trigger's box and the panel's list.
fn opened_under(top: f32, size: ControlSize) -> (telar::Rect, telar::Rect, f32, f32) {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let (offset, pad) = (crate::shared::popup_offset(size), panel_pad(size));
    let mut tree = telar::testing::scoped(|| {
        let item = menu(
            MenuProps::props()
                .trigger(crate::test_support::menu_trigger("File"))
                .size(size)
                .children(labelled(&["New", "Open", "Close"]))
                .build(),
        )
        .unwrap();
        let root = telar::Container::new(
            LayoutStyle::new().flex_column().pad_top(top),
            vec![telar::box_item(item)],
        )
        .unwrap();
        telar::backend::set_surface_size(telar::Size::new(800.0, 300.0));
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(300.0),
        )
        .unwrap();
        ComponentList::new(root)
    });
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(telar::NamedKey::Enter));
    settle(&tree);
    let trigger = crate::test_support::drawn(telar::focus::Role::Button)[0];
    let list = crate::test_support::drawn(telar::focus::Role::Menu)[0];
    (trigger, list, offset, pad)
}

/// The panel stands the theme's popup offset away from its trigger — under it, or over it once it flips — so it reads as a surface the button opened rather than one grown out of it.
#[test]
fn the_panel_keeps_the_popup_offset_from_its_trigger_on_either_side() {
    let offset = crate::shared::popup_offset(telar::ControlSize::Regular);
    assert!(offset > 0.0);
    let (trigger, list, _, _) = opened_under(0.0, ControlSize::Regular);
    assert_eq!(
        list.y - panel_pad(telar::ControlSize::Regular),
        trigger.y + trigger.height + offset,
        "under it"
    );

    let (trigger, list, _, _) = opened_under(240.0, ControlSize::Regular);
    assert_eq!(
        list.y + list.height + panel_pad(telar::ControlSize::Regular),
        trigger.y - offset,
        "over it, flipped"
    );
}

/// The panel of a menu on `side` of a trigger standing `top` px down an 800 × 600 window the system keeps `kept` of, opened from the keyboard.
fn opened_with_bars(top: f32, side: telar::Side, kept: telar::Insets) -> Rect {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::backend::set_safe_area_insets(kept);
    let mut tree = telar::testing::mount(
        move || {
            let item = menu(
                MenuProps::props()
                    .trigger(crate::test_support::menu_trigger("File"))
                    .side(side)
                    .children(labelled(&["New", "Open", "Close"]))
                    .build(),
            )
            .unwrap();
            telar::Container::new(
                LayoutStyle::new().flex_column().pad_top(top),
                vec![telar::box_item(item)],
            )
            .unwrap()
        },
        800,
        600,
    );
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(telar::NamedKey::Enter));
    settle(&tree);
    let list = crate::test_support::drawn(telar::focus::Role::Menu)[0];
    let pad = panel_pad(ControlSize::Regular);
    Rect::new(
        list.x - pad,
        list.y - pad,
        list.width + pad * 2.0,
        list.height + pad * 2.0,
    )
}

/// A menu whose trigger reaches up under a tall status bar opens below the bar rather than under it.
#[test]
fn a_menu_under_a_trigger_reaching_under_the_bar_opens_below_the_bar() {
    use crate::test_support::{inside, safe_area};
    let kept = telar::Insets::new(80.0, 24.0, 34.0, 16.0);
    let safe = safe_area(800.0, 600.0, kept);
    for top in [0.0, 20.0] {
        let panel = opened_with_bars(top, telar::Side::Below, kept);
        assert!(inside(panel, safe), "{top}: {panel:?} in {safe:?}");
    }
}

/// A menu that would open above a trigger near the top opens there only while it clears the bar, and flips below the trigger otherwise.
#[test]
fn a_menu_above_a_trigger_near_the_top_never_runs_under_the_bar() {
    use crate::test_support::{KEPT, inside, safe_area};
    let safe = safe_area(800.0, 600.0, KEPT);
    let mut flipped = false;
    for top in (0..=12).map(|step| KEPT.top + step as f32 * 20.0) {
        let panel = opened_with_bars(top, telar::Side::Above, KEPT);
        assert!(inside(panel, safe), "{top}: {panel:?} in {safe:?}");
        flipped |= panel.y > top;
    }
    assert!(flipped, "the nearest triggers flip their menu below them");
}

/// The offset is a length of the menu's own size, and the theme's menu tokens name one of their own at the regular size, scaled with it.
#[test]
fn the_popup_offset_scales_with_the_menu_s_size_and_follows_the_tokens() {
    let gap = |size: ControlSize| {
        let (trigger, list, offset, pad) = opened_under(0.0, size);
        (list.y - pad - (trigger.y + trigger.height), offset)
    };
    let (large, offset) = gap(ControlSize::Large);
    assert_eq!(large, offset, "the offset at the menu's size");
    assert!(large > gap(ControlSize::Regular).0);
    telar::set_theme(crate::test_support::TokensTheme {
        role: 4.0,
        tokens: Some(MenuTokens {
            offset: Some(20.0),
            ..MenuTokens::default()
        }),
    });
    assert_eq!(gap(ControlSize::Regular).0, 20.0);
    assert_eq!(gap(ControlSize::Small).0, 20.0 * ControlSize::Small.scale());
}

/// A menu's `style` amends the paint of its panel, over the theme's surface and edge.
#[test]
fn a_menu_s_style_amends_its_panel() {
    use telar::{Color, DrawCommand, Paint, RectStyle, ShapeStyle};

    let blue = Color::rgba(0.1, 0.1, 0.9, 1.0);
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let mut tree = telar::testing::scoped(|| {
        let item = menu(
            MenuProps::props()
                .trigger(crate::test_support::menu_trigger("File"))
                .style(move |paint: RectStyle, _: telar::Rect| paint.with_fill(blue))
                .children(labelled(&["New", "Open"]))
                .build(),
        )
        .unwrap();
        let root = telar::Container::new(
            LayoutStyle::new().flex_column(),
            vec![telar::box_item(item)],
        )
        .unwrap();
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(300.0),
        )
        .unwrap();
        ComponentList::new(root)
    });
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(telar::NamedKey::Enter));
    settle(&tree);
    let panel = tree
        .commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { style, .. } if style.fill == Some(Paint::Solid(blue)) => {
                Some(**style)
            }
            _ => None,
        })
        .expect("the panel takes the caller's fill");
    assert!(panel.border.is_some(), "and keeps the theme's edge");
}

/// A menu open over rows whose commands have keys, one of them a sequence, under `convention`.
fn open_over_commands(
    convention: telar::KeyboardConvention,
) -> telar::testing::Scoped<ComponentList> {
    use telar::NamedKey;

    crate::test_support::fresh_layout_runtime();
    crate::test_support::keyboard(convention);
    telar::focus::clear();
    let mut tree = telar::testing::scoped(|| {
        let item = menu(
            MenuProps::props()
                .trigger(crate::test_support::menu_trigger("Edit"))
                .children(markup(|rows| {
                    for command in [
                        Does("Undo", "Mod+Z"),
                        Does("Redo", "Mod+Shift+Z"),
                        Does("Format", "Mod+K F"),
                    ] {
                        let row = ItemProps::props().command(command).build();
                        MarkupCall::call(rows, row, item)?;
                    }
                    Ok(())
                }))
                .build(),
        )
        .unwrap();
        telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
        compute_layout(
            item.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(item)
    });
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    tree
}

/// A row's shortcut is written once, portably, and shown the way the platform writes it: on a PC, `Mod` is Ctrl and the keys are words joined with `+`. A sequence is shown step after step, and a reader is told no keys for it, since the form a reader takes has none for a sequence.
#[test]
fn a_row_s_shortcut_shows_as_the_platform_writes_it() {
    use telar::{DrawCommand, KeyboardConvention};

    let open_with = |convention: KeyboardConvention| {
        let tree = open_over_commands(convention);
        let drawn: Vec<String> = tree
            .commands()
            .iter()
            .filter_map(|c| match c {
                DrawCommand::Text { text, .. } => Some(text.to_string()),
                _ => None,
            })
            .collect();
        let rows: Vec<_> = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .filter(|node| node.role == telar::Role::MenuItem)
            .collect();
        let read: Vec<String> = rows.iter().map(|node| node.name.clone()).collect();
        let keys: Vec<Option<String>> = rows
            .into_iter()
            .map(|node| node.keyboard_shortcut)
            .collect();
        (drawn, read, keys)
    };

    let (drawn, read, keys) = open_with(KeyboardConvention::Pc);
    for shown in ["Ctrl+Z", "Ctrl+Shift+Z", "Ctrl+K, then F"] {
        assert!(drawn.iter().any(|text| text == shown), "{shown}: {drawn:?}");
    }
    assert!(
        read.iter().any(|name| name.contains("Ctrl+Z")),
        "a reader hears the shortcut as it is shown: {read:?}"
    );
    assert_eq!(
        keys,
        [
            Some("Control+Z".to_string()),
            Some("Control+Shift+Z".to_string()),
            None
        ],
        "and is told the keys in the form a reader takes"
    );

    let (drawn, _, keys) = open_with(KeyboardConvention::Mac);
    for shown in ["⌘Z", "⇧⌘Z", "⌘K, then F"] {
        assert!(drawn.iter().any(|text| text == shown), "{shown}: {drawn:?}");
    }
    assert_eq!(
        keys,
        [
            Some("Meta+Z".to_string()),
            Some("Shift+Meta+Z".to_string()),
            None
        ],
        "a Mac names Command, not Control"
    );
}

/// The keys of a Mac open with symbols of no direction, which a right-to-left paragraph would move past the letter: `⌘Z` stays so in one.
#[test]
fn a_row_s_keys_read_left_to_right_on_a_right_to_left_page() {
    crate::test_support::fresh_layout_runtime();
    telar::set_direction(telar::Direction::Rtl);
    let tree = open_over_commands(telar::KeyboardConvention::Mac);
    let read_in = |words: &str| {
        tree.commands().iter().find_map(|c| match c {
            telar::DrawCommand::Text { text, style, .. } if &**text == words => {
                Some(style.direction)
            }
            _ => None,
        })
    };
    assert_eq!(read_in("⌘Z"), Some(telar::Direction::Ltr));
    assert_eq!(read_in("Undo"), Some(telar::Direction::Rtl));
    telar::set_direction(telar::Direction::Ltr);
}

/// A row can come and go while its menu is open, declared under an `if` that reads what it acts on: gone, it takes no room and the keyboard passes over it; back, it is there without the menu opening again.
#[test]
fn a_row_comes_and_goes_with_what_it_acts_on_while_the_menu_is_open() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let shown = signal(false);
    let seen = signal(None::<&'static str>);
    let structured = markup(move |rows| {
        MarkupCall::call(rows, row("Rename", false), item)?;
        MarkupFlow::branch(
            rows,
            move || (shown.get(), ()),
            move |rows, _| match shown.get() {
                true => {
                    MarkupCall::call(
                        rows,
                        crate::SeparatorProps::props().build(),
                        crate::separator,
                    )?;
                    MarkupCall::call(rows, row("Restore", false), item)
                }
                false => Ok(()),
            },
        )?;
        MarkupCall::call(rows, row("Delete", false), item)
    });
    let item = reporting(structured, seen);
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    let delete_top = |tree: &ComponentList| {
        let mut top = None;
        telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
            if let telar::DrawCommand::Text { text, rect, .. } = command
                && text.as_ref() == "Delete"
            {
                top = Some(telar::backend::transform_clip_rect(matrix, *rect).y);
            }
        });
        top.expect("the last row is drawn")
    };
    assert_eq!(shown_rows(), 2, "a reader meets only the rows declared");
    let closed_up = delete_top(&tree);

    shown.set(true);
    settle(&tree);
    assert_eq!(shown_rows(), 3, "declared without opening the menu again");
    assert!(
        delete_top(&tree) > closed_up,
        "the row declared takes its room above the last one"
    );
    shown.set(false);
    settle(&tree);
    assert_eq!(shown_rows(), 2);
    assert_eq!(delete_top(&tree), closed_up, "gone, it takes no room");
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(
        seen.get(),
        Some("Delete"),
        "the rule and row gone are passed over"
    );
}

/// Opened from the keyboard, the cursor lands on the first row the markup declares now, whatever it declared before.
#[test]
fn a_menu_opened_from_the_keyboard_starts_on_its_first_declared_row() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let restoring = signal(false);
    let seen = signal(None::<&'static str>);
    let structured = markup(move |rows| {
        MarkupFlow::branch(
            rows,
            move || (restoring.get(), ()),
            move |rows, _| match restoring.get() {
                true => MarkupCall::call(rows, row("Restore", false), item),
                false => Ok(()),
            },
        )?;
        MarkupCall::call(rows, row("Rename", false), item)
    });
    let mut tree = ComponentList::new(reporting(structured, seen));
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(seen.get(), Some("Rename"));
}

/// A row of a group given no key under an `if` is refused where its menu is built, since its place can change under it: the group's own rows are declared apart from the branch, which can only refuse an unkeyed row it holds itself at compile time.
#[test]
fn a_groups_row_given_no_key_under_an_if_is_refused() {
    crate::test_support::fresh_layout_runtime();
    let shown = signal(true);
    let structured = markup(move |rows| {
        MarkupFlow::branch(
            rows,
            move || (shown.get(), ()),
            move |rows, _| match shown.get() {
                true => {
                    let undo = markup(|rows| {
                        MarkupCall::call(rows, ItemProps::props().label("Undo").build(), item)
                    });
                    let edit = GroupProps::props().label("Edit").children(undo).build();
                    MarkupCall::call(rows, edit, group)
                }
                false => Ok(()),
            },
        )
    });
    let built = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(MenuPlace::At((20.0, 20.0))))
            .children(structured)
            .build(),
    );
    let Err(refused) = built else {
        panic!("a row whose place can change was declared with no key");
    };
    assert!(
        refused
            .to_string()
            .contains("\"Undo\" stands under an `if`")
    );
}

/// The rows of the open menu a reader meets, by name, and the one its cursor points a reader at.
fn menu_rows(tree: &ComponentList) -> (Vec<String>, Option<String>) {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let rows = nodes
        .iter()
        .filter(|node| node.role == telar::Role::MenuItem)
        .map(|node| node.name.clone())
        .collect();
    let cursor = nodes
        .iter()
        .filter(|node| node.focused)
        .find_map(|node| node.active_descendant)
        .and_then(|row| nodes.iter().find(|node| node.id == Some(row)))
        .map(|node| node.name.clone());
    (rows, cursor)
}

/// A submenu given a `key:` stands under an `if` as an item does: it comes and goes with what the `if` reads while the menu is open, the keyboard walks onto it and into it while it is there, and past it once it is gone.
#[test]
fn a_keyed_submenu_comes_and_goes_under_an_if_while_the_menu_is_open() {
    use crate::overlays::menu::menu_panel::{SubmenuProps, submenu};
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let sharing = signal(false);
    let seen = signal(None::<&'static str>);
    let structured = markup(move |rows| {
        MarkupCall::call(rows, row("Open", false), item)?;
        MarkupFlow::branch(
            rows,
            move || (sharing.get(), ()),
            move |rows, _| match sharing.get() {
                true => {
                    let targets = markup(|rows| MarkupCall::call(rows, row("Mail", false), item));
                    let share = SubmenuProps::props()
                        .key("share")
                        .label("Share")
                        .children(targets)
                        .build();
                    MarkupCall::call(rows, share, submenu)
                }
                false => Ok(()),
            },
        )?;
        MarkupCall::call(rows, row("Close", false), item)
    });
    let item = reporting(structured, seen);
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    let (rows, cursor) = menu_rows(&tree);
    assert_eq!(rows, ["Open", "Close"]);
    assert_eq!(cursor.as_deref(), Some("Open"));

    sharing.set(true);
    settle(&tree);
    let (rows, cursor) = menu_rows(&tree);
    assert_eq!(rows, ["Open", "Share", "Close"], "declared while open");
    assert_eq!(cursor.as_deref(), Some("Open"), "the cursor stays put");
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    assert_eq!(menu_rows(&tree).1.as_deref(), Some("Share"));
    route(&mut tree, &named(NamedKey::ArrowRight));
    settle(&tree);
    assert_eq!(
        menu_rows(&tree).1.as_deref(),
        Some("Mail"),
        "the keyboard goes into the submenu"
    );
    route(&mut tree, &named(NamedKey::ArrowLeft));
    settle(&tree);
    assert_eq!(menu_rows(&tree).1.as_deref(), Some("Share"));

    sharing.set(false);
    settle(&tree);
    let (rows, _) = menu_rows(&tree);
    assert_eq!(rows, ["Open", "Close"], "gone while open");
    route(&mut tree, &named(NamedKey::Home));
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    assert_eq!(
        menu_rows(&tree).1.as_deref(),
        Some("Close"),
        "the keyboard passes from the first row to the last"
    );
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(seen.get(), Some("Close"));
}

type Labels = &'static [&'static str];

struct Asking {
    tree: ComponentList,
    labels: RwSignal<Labels>,
    menu: Rc<RefCell<Option<ContextMenuContext>>>,
    holder: telar::focus::FocusId,
    closed: Rc<std::cell::Cell<usize>>,
}

impl Asking {
    fn menu(&self) -> ContextMenuContext {
        (*self.menu.borrow()).expect("the target is built")
    }

    fn ask(&self, place: MenuPlace, labels: Labels) {
        self.labels.set(labels);
        self.menu().ask(place);
        settle(&self.tree);
    }
}

/// A context menu over a button, whose rows are the labels last asked about.
fn asking() -> Asking {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let labels = signal::<Labels>(&[]);
    let menu: Rc<RefCell<Option<ContextMenuContext>>> = Rc::default();
    let found = Rc::clone(&menu);
    let closed: Rc<std::cell::Cell<usize>> = Rc::default();
    let closing = Rc::clone(&closed);
    let target = Children::one(move || {
        found.replace(telar::use_membership::<ContextMenuContext>());
        crate::controls::button::button::button(
            crate::controls::button::button::ButtonProps::props()
                .label("Document")
                .on_press(|_| {})
                .build(),
        )
    });
    let rows = markup(move |sink| {
        for label in labels.peek() {
            MarkupCall::call(sink, unkeyed(label), item)?;
        }
        Ok(())
    });
    let item = context_menu(
        ContextMenuProps::props()
            .target(target)
            .on_close(move || closing.set(closing.get() + 1))
            .children(rows)
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let tree = ComponentList::new(item);
    settle(&tree);
    telar::focus::focus_next();
    let holder = telar::focus::current().expect("the button is a stop");
    Asking {
        tree,
        labels,
        menu,
        holder,
        closed,
    }
}

fn shown_rows() -> usize {
    telar::focus::exposed()
        .iter()
        .filter(|row| row.role == telar::focus::Role::MenuItem)
        .count()
}

/// The menu is built each time it is asked for, so it holds what was asked about, whether at a point or under a box.
#[test]
fn a_context_menu_shows_the_rows_of_what_was_asked() {
    let mut mounted = asking();
    assert_eq!(shown_rows(), 0, "nothing asked, nothing shown");

    mounted.ask(MenuPlace::At((20.0, 20.0)), &["Cut", "Copy"]);
    assert_eq!(shown_rows(), 2);

    route(&mut mounted.tree, &named(NamedKey::Escape));
    settle(&mounted.tree);
    assert_eq!(shown_rows(), 0);

    let under = Rect::new(10.0, 10.0, 80.0, 24.0);
    mounted.ask(MenuPlace::FromKeyboard(under), &["Rename", "Copy", "Paste"]);
    assert_eq!(shown_rows(), 3);
}

/// Escape and a pick both close the menu, and the keyboard goes back to what held it.
#[test]
fn escape_and_a_pick_close_a_context_menu_and_return_the_keyboard() {
    let mut mounted = asking();
    for key in [NamedKey::Escape, NamedKey::Enter] {
        mounted.ask(MenuPlace::At((20.0, 20.0)), &["Cut", "Copy"]);
        assert_eq!(shown_rows(), 2);
        assert_ne!(telar::focus::current(), Some(mounted.holder));

        route(&mut mounted.tree, &named(NamedKey::ArrowDown));
        route(&mut mounted.tree, &named(key.clone()));
        settle(&mounted.tree);
        assert_eq!(shown_rows(), 0, "{key:?} takes the menu away");
        assert_eq!(telar::focus::current(), Some(mounted.holder), "{key:?}");
    }
}

/// What the target holds may take the menu away, as Escape does: the keyboard goes back and the menu's owner hears it closed, once.
#[test]
fn a_context_menu_is_closed_by_what_its_target_holds() {
    let mounted = asking();
    mounted.menu().close();
    assert_eq!(mounted.closed.get(), 0, "there was none to close");

    mounted.ask(MenuPlace::At((20.0, 20.0)), &["Cut", "Copy"]);
    mounted.menu().close();
    settle(&mounted.tree);
    assert_eq!(shown_rows(), 0);
    assert_eq!(mounted.closed.get(), 1);
    assert_eq!(telar::focus::current(), Some(mounted.holder));
}

#[test]
fn an_open_context_menu_stays_inside_its_pane_as_the_pane_is_resized() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let width = signal(500.0_f32);
    let node: RwSignal<Option<telar::NodeId>> = signal(None);
    let menu = context_menu(
        ContextMenuProps::props()
            .target(crate::test_support::asked(MenuPlace::At((480.0, 20.0))))
            .within(node)
            .children(markup(|rows| MarkupCall::call(rows, unkeyed("Cut"), item)))
            .build(),
    )
    .unwrap();
    let sized = move || {
        telar::LayoutStyle::column()
            .width(width.get())
            .height(200.0)
    };
    let pane = telar::Container::new(sized(), vec![menu])
        .unwrap()
        .styled_by(sized);
    node.set(Some(pane.layout_node()));
    let window =
        telar::Container::new(telar::LayoutStyle::row(), vec![telar::box_item(pane)]).unwrap();
    lay_out_in_window(window.layout_node());
    let tree = ComponentList::new(window);
    settle(&tree);
    let right = || {
        let panel = crate::test_support::drawn(telar::focus::Role::Menu)[0];
        panel.x + panel.width
    };
    assert!(right() <= 500.0, "{}", right());
    let before = right();

    for resized in [400.0, 300.0, 500.0] {
        width.set(resized);
        settle(&tree);
        assert_eq!(shown_rows(), 1, "it stays open");
        assert!(right() <= resized, "{} in {resized}", right());
    }
    assert_eq!(right(), before);
}

/// A menu opened with a press and walked with the pointer takes the keyboard into the panel it is on, as its keys need, and shows no ring there: a ring says where the keyboard is to someone using it.
#[test]
fn a_menu_opened_and_walked_with_the_pointer_shows_no_ring() {
    use crate::overlays::menu::menu_panel::{SubmenuProps, submenu};
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("Actions"))
            .children(markup(|rows| {
                MarkupCall::call(rows, ItemProps::props().label("Rename").build(), item)?;
                let dark = markup(|rows| {
                    MarkupCall::call(rows, ItemProps::props().label("Dark").build(), item)
                });
                let theme = SubmenuProps::props().label("Theme").children(dark).build();
                MarkupCall::call(rows, theme, submenu)
            }))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    settle(&tree);
    route(&mut tree, &press(20.0, 16.0));
    route(&mut tree, &release(20.0, 16.0));
    settle(&tree);
    let opened = telar::focus::current().expect("the open menu holds the keyboard");
    assert_eq!(exposed(telar::focus::Role::Menu), Some(opened));
    assert!(!telar::focus::is_focus_visible(opened), "opened by a press");
    let row = telar::focus::exposed()
        .into_iter()
        .find(|e| e.role == telar::focus::Role::MenuItem && e.expanded.is_some())
        .expect("theme row");
    let laid = layout_signal(row.node).unwrap();
    let r = telar::anchor_rect(row.node, &laid);
    route(
        &mut tree,
        &telar::testing::moved(r.x + 10.0, r.y + r.height / 2.0),
    );
    telar::testing::advance_time(crate::HoverTokens::current().submenu_delay());
    settle(&tree);
    let walked = telar::focus::current().expect("the submenu holds the keyboard");
    assert_ne!(
        walked, opened,
        "the keyboard follows into the submenu the pointer opened"
    );
    assert!(
        !telar::focus::is_focus_visible(walked),
        "opened by the pointer"
    );
}

/// The context-menu key asks for a target's menu only while the keyboard is inside the target: elsewhere in the window it is another control's to answer.
#[test]
fn the_context_menu_key_outside_the_target_opens_nothing() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let button = |label: &'static str| {
        crate::controls::button::button::button(
            crate::controls::button::button::ButtonProps::props()
                .label(label)
                .on_press(|_| {})
                .build(),
        )
    };
    let outside = button("Elsewhere").unwrap();
    let target = Children::one(move || button("Document"));
    let menu = context_menu(
        ContextMenuProps::props()
            .target(target)
            .children(labelled(&["Cut", "Copy"]))
            .build(),
    )
    .unwrap();
    let column = telar::Container::column(telar::children![outside, menu]).unwrap();
    lay_out_in_window(column.layout_node());
    let mut tree = ComponentList::new(telar::WindowRoot::new(telar::box_item(column)));
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ContextMenu));
    settle(&tree);
    assert_eq!(shown_rows(), 0, "asked from outside the target");
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ContextMenu));
    settle(&tree);
    assert_eq!(shown_rows(), 2, "asked from inside it");
}

/// Shift+F10 also asks the page for its own menu, so the target keeps it from the page while the keyboard is inside it, and only then.
#[test]
fn the_target_keeps_shift_f10_from_the_host_only_while_the_keyboard_is_inside() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let button = |label: &'static str| {
        crate::controls::button::button::button(
            crate::controls::button::button::ButtonProps::props()
                .label(label)
                .on_press(|_| {})
                .build(),
        )
    };
    let outside = button("Elsewhere").unwrap();
    let target = Children::one(move || button("Document"));
    let menu = context_menu(
        ContextMenuProps::props()
            .target(target)
            .children(labelled(&["Cut", "Copy"]))
            .build(),
    )
    .unwrap();
    let column = telar::Container::column(telar::children![outside, menu]).unwrap();
    lay_out_in_window(column.layout_node());
    let tree = ComponentList::new(telar::WindowRoot::new(telar::box_item(column)));
    settle(&tree);
    let shift_f10 = telar::ConsumedKeys::function_key(10).chord(telar::ChordModifiers::SHIFT);
    telar::focus::focus_next();
    assert!(
        !telar::peek_command_keys().intersects(shift_f10),
        "the keyboard is outside"
    );
    telar::focus::focus_next();
    assert!(
        telar::peek_command_keys().contains(shift_f10),
        "the keyboard is inside"
    );
}

/// A button drawn as an icon names itself in a tooltip, which goes while the menu it opens is open: the menu stands where the hint would, and is what the person is looking at.
#[test]
fn a_trigger_s_tooltip_goes_while_its_menu_is_open() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let trigger = Children::one(|| {
        crate::button(
            crate::ButtonProps::props()
                .label("More actions")
                .icon("lucide:menu")
                .build(),
        )
    });
    let item = menu(
        MenuProps::props()
            .trigger(trigger)
            .children(labelled(&["Duplicate"]))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    settle(&tree);
    let names = |tree: &ComponentList| telar::testing::texts(tree);
    route(&mut tree, &telar::testing::moved(10.0, 10.0));
    telar::testing::advance_time(crate::HoverTokens::current().open_delay());
    settle(&tree);
    assert!(
        names(&tree).iter().any(|text| text == "More actions"),
        "the hint shows on hover"
    );
    route(&mut tree, &press(10.0, 10.0));
    route(&mut tree, &release(10.0, 10.0));
    settle(&tree);
    assert!(shown_rows() > 0, "the menu is open");
    assert!(
        !names(&tree).iter().any(|text| text == "More actions"),
        "and the hint is gone"
    );
}

/// A menu of two rows opened from a button centered in a row of the window, lined up with `align`: the button's rect and the menu's list's.
fn opened_lined_up(align: telar::Align) -> (Rect, Rect) {
    use telar::focus::Role;
    {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let item = menu(
            MenuProps::props()
                .trigger(crate::test_support::menu_trigger("File"))
                .align(align)
                .children(labelled(&["New", "Open"]))
                .build(),
        )
        .unwrap();
        let row = telar::Container::new(
            LayoutStyle::row().justify(telar::JustifyContent::CENTER),
            vec![item],
        )
        .unwrap();
        lay_out_in_window(row.layout_node());
        let mut tree = ComponentList::new(row);
        settle(&tree);
        let button = crate::test_support::drawn(Role::Button)[0];
        let (x, y) = telar::testing::center(button);
        route(&mut tree, &press(x, y));
        route(&mut tree, &release(x, y));
        settle(&tree);
        (button, crate::test_support::drawn(Role::Menu)[0])
    }
}

/// A menu lined up with its button's end ends where the button ends, as one dropped from the end of a toolbar does.
#[test]
fn a_menu_lined_up_with_its_button_s_end_ends_where_it_ends() {
    let (button, list) = opened_lined_up(telar::Align::End);
    let pad = panel_pad(ControlSize::Regular);
    assert_eq!(list.x + list.width + pad, button.x + button.width);
}

/// By default a menu starts where its button starts.
#[test]
fn a_menu_starts_where_its_button_starts() {
    let (button, list) = opened_lined_up(telar::Align::Start);
    assert_eq!(list.x - panel_pad(ControlSize::Regular), button.x);
}

/// Searched, a menu shows every row its query finds at any depth in one panel: a row found inside a submenu led by the submenu's label, the heading of a group only while it holds a row found, and a rule only where it divides rows shown.
#[test]
fn a_searched_menu_shows_the_rows_it_finds_at_any_depth() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::testing::reset_keyboard();
    let structured = markup(|rows| {
        MarkupCall::call(rows, row("Export", false), item)?;
        MarkupCall::call(
            rows,
            crate::SeparatorProps::props().build(),
            crate::separator,
        )?;
        let file = GroupProps::props()
            .label("File")
            .children(markup(|rows| {
                MarkupCall::call(rows, row("Export as", false), item)
            }))
            .build();
        MarkupCall::call(rows, file, group)?;
        MarkupCall::call(
            rows,
            crate::SeparatorProps::props().build(),
            crate::separator,
        )?;
        let edit = GroupProps::props()
            .label("Edit")
            .children(markup(|rows| {
                MarkupCall::call(rows, row("Delete", false), item)
            }))
            .build();
        MarkupCall::call(rows, edit, group)?;
        let share = crate::SubmenuProps::props()
            .label("Share")
            .children(markup(|rows| {
                MarkupCall::call(rows, row("Export link", false), item)
            }))
            .build();
        MarkupCall::call(rows, share, crate::submenu)
    });
    let seen = signal(None::<&'static str>);
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("Actions"))
            .search(true)
            .on_activate(move |key| seen.set(Some(key)))
            .children(structured)
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    for c in "export".chars() {
        route(&mut tree, &char_key(c));
        settle(&tree);
    }
    let nodes = telar::inspect::snapshot(&tree.commands());
    let rows: Vec<&str> = nodes
        .iter()
        .filter(|node| node.role == telar::Role::MenuItem)
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(
        rows[2].contains("Share ›") && rows[2].contains("Export link"),
        "{rows:?}"
    );
    let texts = telar::testing::texts(&tree);
    assert!(
        texts.iter().any(|text| text == "File"),
        "the group holding a row found"
    );
    assert!(
        !texts.iter().any(|text| text == "Edit"),
        "no group holding none"
    );
    let rules = nodes
        .iter()
        .filter(|node| node.role == telar::Role::Separator)
        .count();
    assert_eq!(rules, 1, "a rule only between the rows shown at the top");
    route(&mut tree, &named(NamedKey::End));
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(seen.get(), Some("Export link"));
}

/// A menu torn down while open, as a branch rebuilt around it tears it down, leaves nothing that answers for the next one: its trigger, rows and list go with its owner.
#[test]
fn a_menu_torn_down_while_open_leaves_the_next_one_free_to_open() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let seen = signal(None::<&'static str>);
    let mut first = telar::testing::scoped(|| {
        ComponentList::new(reporting(rows(&["Rename", "Duplicate"]), seen))
    });
    telar::focus::focus_next();
    route(&mut first, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    assert!(
        exposed(telar::focus::Role::Menu).is_some(),
        "the first opened"
    );
    drop(first);
    assert!(
        telar::focus::exposed().is_empty(),
        "nothing of the first is left to reach"
    );

    let mut second = telar::testing::scoped(|| {
        ComponentList::new(reporting(rows(&["Rename", "Duplicate"]), seen))
    });
    telar::focus::focus_next();
    route(&mut second, &named(NamedKey::ArrowDown));
    relayout_if_dirty();
    route(&mut second, &named(NamedKey::ArrowDown));
    route(&mut second, &named(NamedKey::Enter));
    assert_eq!(seen.get(), Some("Duplicate"));
}

/// Rows from a loop over `labels` in a menu opened from the keyboard, its cursor walked `down` rows from the first, with `remove` then taken out of the list while it stays open: the key Enter then commits.
fn committed_after_removing(down: usize, remove: &'static str) -> Option<&'static str> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let labels = signal(vec!["Rename", "Duplicate", "Delete"]);
    let seen = signal(None::<&'static str>);
    let structured = markup(move |rows| {
        telar::__markup::MarkupEach::each(
            rows,
            move || labels.get(),
            |label| *label,
            |rows, label| MarkupCall::call(rows, row(label.peek(), false), item),
            0.0,
        )
    });
    let mut tree = telar::testing::scoped(|| ComponentList::new(reporting(structured, seen)));
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    for _ in 0..down {
        route(&mut tree, &named(NamedKey::ArrowDown));
    }
    labels.update(|labels| labels.retain(|label| *label != remove));
    settle(&tree);
    assert_eq!(shown_rows(), 2, "the row is gone from the open menu");
    let list = exposed(telar::focus::Role::Menu).expect("the menu stays open");
    assert!(
        telar::focus::active_descendant_state(list).is_some(),
        "a reader is still pointed at a row"
    );
    route(&mut tree, &named(NamedKey::Enter));
    seen.get()
}

/// The row under the cursor taken away while the menu is open hands the cursor to the row that took its place, so Enter still acts and a reader still hears a row.
#[test]
fn the_cursor_moves_to_the_next_row_when_its_row_is_taken_away() {
    assert_eq!(committed_after_removing(1, "Duplicate"), Some("Delete"));
}

/// The last row taken away leaves the cursor on the one before it, as no row follows.
#[test]
fn the_cursor_moves_back_when_the_last_row_is_taken_away() {
    assert_eq!(committed_after_removing(2, "Delete"), Some("Duplicate"));
}

/// A row taken away elsewhere leaves the cursor where it was.
#[test]
fn the_cursor_stays_when_another_row_is_taken_away() {
    assert_eq!(committed_after_removing(1, "Rename"), Some("Duplicate"));
}

/// A menu's `open` opens and closes it from elsewhere, and every opening, whoever made it, runs `on_open` once as it opens and `on_close` once as it ends.
#[test]
fn a_menu_s_control_opens_and_closes_it_and_each_opening_is_told_once() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let told: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let open = signal(false);
    let mut tree = telar::testing::scoped(|| {
        let (opened, closed) = (Rc::clone(&told), Rc::clone(&told));
        let item = menu(
            MenuProps::props()
                .open(open)
                .on_open(move || opened.borrow_mut().push("open"))
                .on_close(move || closed.borrow_mut().push("close"))
                .trigger(crate::test_support::menu_trigger("File"))
                .children(labelled(&["New", "Open"]))
                .build(),
        )
        .unwrap();
        let root = telar::Container::new(
            LayoutStyle::new().flex_column(),
            vec![telar::box_item(item)],
        )
        .unwrap();
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(300.0),
        )
        .unwrap();
        ComponentList::new(root)
    });
    settle(&tree);
    assert!(
        told.borrow().is_empty(),
        "nothing is told while it stays shut"
    );

    open.set(true);
    settle(&tree);
    assert!(
        exposed(telar::focus::Role::Menu).is_some(),
        "its control opened it"
    );
    open.set(false);
    settle(&tree);
    assert_eq!(exposed(telar::focus::Role::Menu), None, "and closed it");
    assert_eq!(*told.borrow(), ["open", "close"]);

    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert!(open.get(), "the trigger writes the control");
    route(&mut tree, &named(NamedKey::Escape));
    settle(&tree);
    assert!(!open.get(), "and so does Escape");
    assert_eq!(*told.borrow(), ["open", "close", "open", "close"]);
}

/// The strips at the ends of a list too long for its panel are drawn in the panel's paint laid over the box that paint is on, beside the trigger or on a sheet, so a gradient its `style` fills it with runs on under them unbroken.
#[test]
fn the_ends_of_a_long_menu_are_drawn_in_the_gradient_laid_over_its_panel() {
    use telar::{Color, DrawCommand, Gradient, GradientKind, Paint, Point, RectStyle, ShapeStyle};

    const FONTS: &[&str] = &[
        "Atlas", "Marlow", "Ledger", "Tally", "Verso", "Quill", "Fable", "Ember", "Haven",
        "Jasper", "Kestrel", "Lumen", "Morrow", "Nadir", "Orris", "Pallas", "Quarry", "Rowan",
        "Sable", "Thorn", "Umber", "Vesper", "Willow", "Yarrow", "Zephyr", "Alder", "Birch",
        "Cedar", "Dogwood", "Elm",
    ];
    let gradients = |width: u32, height: u32| -> Vec<GradientKind> {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let mut tree = telar::testing::mount(
            || {
                menu(
                    MenuProps::props()
                        .trigger(crate::test_support::menu_trigger("Font"))
                        .style(|paint: RectStyle, r: Rect| {
                            paint.with_fill(Paint::Gradient(Gradient::linear(
                                Point::new(r.x, r.y),
                                Point::new(r.x, r.y + r.height),
                                &[
                                    (0.0, Color::rgb(0.2, 0.3, 0.9)),
                                    (1.0, Color::rgb(0.9, 0.9, 0.9)),
                                ],
                            )))
                        })
                        .children(labelled(FONTS))
                        .build(),
                )
                .unwrap()
            },
            width,
            height,
        );
        settle(&tree);
        telar::focus::focus_next();
        route(&mut tree, &named(telar::NamedKey::Enter));
        telar::testing::settle_motion();
        settle(&tree);
        tree.commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { style, .. } => match &style.fill {
                    Some(Paint::Gradient(gradient)) => Some(gradient.kind),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    };
    for (width, height) in [(800, 300), (360, 640)] {
        let drawn = gradients(width, height);
        assert!(drawn.len() > 1, "the panel and a strip: {drawn:?}");
        assert!(drawn.iter().all(|kind| *kind == drawn[0]), "{drawn:?}");
    }
}

/// A menu of rows named `names`, opened from the keyboard in a window `height` tall, its panel filled with a color of its own.
fn opened_in(height: u32, names: RwSignal<Vec<u32>>) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let rows: Rows<u32> = markup(move |rows| {
        telar::__markup::MarkupEach::each(
            rows,
            move || names.get(),
            |name| *name,
            |rows, named| {
                let label = Reactive::of(move || format!("Row {}", named.get()));
                MarkupCall::call(rows, ItemProps::props().label(label).build(), item)
            },
            0.0,
        )
    });
    let mut tree = telar::testing::mount(
        || {
            menu(
                MenuProps::props()
                    .trigger(crate::test_support::menu_trigger("Rows"))
                    .style(|paint: telar::RectStyle, _| telar::ShapeStyle::with_fill(paint, PANEL))
                    .on_activate(|_: u32| {})
                    .children(rows)
                    .build(),
            )
            .unwrap()
        },
        800,
        height,
    );
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    tree
}

const PANEL: telar::Color = telar::Color::rgb(0.2, 0.3, 0.9);

/// How many strips the open menu shows, each drawn in the panel's fill over the panel.
fn strips(tree: &ComponentList) -> usize {
    let commands = tree.commands();
    let filled = commands.iter().filter(|command| {
        matches!(command, telar::DrawCommand::Rect { style, .. } if style.fill == Some(PANEL.into()))
    });
    filled.count() - 1
}

/// A view is laid out on whole pixels and can lose one to what it holds: a list short of its room by that much fits, with no strip saying there is more of it and nowhere to scroll, and one two pixels short does not.
#[test]
fn a_list_that_fits_but_for_a_rounding_pixel_says_there_is_no_more_of_it_and_does_not_scroll() {
    let names = signal((0..8).collect::<Vec<_>>());
    let list = || crate::test_support::drawn(telar::focus::Role::Menu)[0].height;
    let last = || {
        let rows = crate::test_support::drawn(telar::focus::Role::MenuItem);
        rows.last().expect("a menu open has rows").y
    };
    let whole = {
        let _tree = opened_in(1000, names);
        list()
    };
    let mut seen = Vec::new();
    for height in (whole as u32..whole as u32 + 200).rev() {
        let mut tree = opened_in(height, names);
        let short = whole - list();
        if short > 3.0 {
            break;
        }
        let (at, shown) = (last(), strips(&tree));
        let menu = crate::test_support::drawn(telar::focus::Role::Menu)[0];
        let (x, y) = telar::testing::center(menu);
        route(&mut tree, &telar::testing::moved(x, y));
        route(
            &mut tree,
            &Event::Scrolled {
                delta: telar::ScrollDelta::Pixels { x: 0.0, y: -40.0 },
                x,
                y,
                delivery: Delivery::Direct,
            },
        );
        settle(&tree);
        let moved = last() != at;
        assert_eq!(
            (shown > 0, moved),
            (short > 1.0, short > 1.0),
            "{short} short"
        );
        seen.push(short);
    }
    assert!(seen.contains(&1.0) && seen.contains(&2.0), "{seen:?}");
}

/// Rows arriving under a list scrolled to its end are more of it, though the panel stands as it did.
#[test]
fn rows_arriving_below_the_end_of_a_list_bring_its_strip() {
    let names = signal((0..30).collect::<Vec<_>>());
    let mut tree = opened_in(300, names);
    route(&mut tree, &named(NamedKey::End));
    settle(&tree);
    assert_eq!(strips(&tree), 1, "at its end there is more above alone");
    names.set((0..60).collect());
    settle(&tree);
    assert_eq!(strips(&tree), 2);
}

/// A menu lists its rows again each time it opens, so what it listed the last time goes.
#[test]
fn a_menu_opened_and_closed_a_hundred_times_keeps_nothing_of_the_rows_it_listed() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let names = signal(vec![(1u8, "before"), (2, "second")]);
    let rows: Rows<u8> = markup(move |rows| {
        telar::__markup::MarkupEach::each(
            rows,
            move || names.get(),
            |(key, _)| *key,
            |rows, named| {
                let name = Reactive::of(move || named.get().1.to_string());
                MarkupCall::call(rows, ItemProps::props().label(name).build(), item)
            },
            0.0,
        )
    });
    let item = menu(
        MenuProps::props()
            .on_activate(|_: u8| {})
            .children(rows)
            .trigger(crate::test_support::menu_trigger("Actions"))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let tree = RefCell::new(ComponentList::new(item));
    settle(&tree.borrow());
    telar::focus::focus_next();
    let press = |key| {
        route(&mut tree.borrow_mut(), &named(key));
        settle(&tree.borrow());
    };
    let held: [_; 100] = crate::test_support::held_each_round(|| {
        press(NamedKey::ArrowDown);
        names.set(vec![(1, "after"), (3, "third"), (4, "fourth")]);
        settle(&tree.borrow());
        names.set(vec![(1, "before"), (2, "second")]);
        press(NamedKey::Escape);
        telar::testing::settle_motion();
        settle(&tree.borrow());
    });
    assert_eq!(held[0], held[99], "{held:?}");
}

/// Where the row at `index` of the open menu is drawn, `None` while no menu shows it.
fn row_at(index: usize) -> Option<(f64, f64)> {
    crate::test_support::drawn(telar::focus::Role::MenuItem)
        .get(index)
        .copied()
        .map(telar::testing::center)
}

fn settled(tree: &mut ComponentList, events: &[Event]) {
    for event in events {
        route(tree, event);
        settle(tree);
    }
}

/// Long enough holding the button for letting it go to choose.
const HELD: std::time::Duration = std::time::Duration::from_millis(400);

#[test]
fn a_mouse_opens_a_menu_as_its_button_goes_down_and_chooses_where_it_is_let_go() {
    crate::test_support::fresh_layout_runtime();
    let seen = signal(None);
    let mut tree = ComponentList::new(reporting(rows(&["New", "Open", "Save"]), seen));
    let _ = tree.commands();

    settled(&mut tree, &[press(20.0, 18.0)]);
    let (x, y) = row_at(1).expect("the menu is open before the button is let go");
    telar::testing::advance_time(HELD);
    settled(&mut tree, &[telar::testing::moved(x, y), release(x, y)]);
    assert_eq!(seen.get(), Some("Open"));
    assert_eq!(row_at(1), None, "choosing closed the menu");
}

#[test]
fn a_click_opens_a_menu_and_leaves_it_open_for_another_to_choose() {
    crate::test_support::fresh_layout_runtime();
    let seen = signal(None);
    let mut tree = ComponentList::new(reporting(rows(&["New", "Open", "Save"]), seen));
    let _ = tree.commands();

    settled(&mut tree, &[press(20.0, 18.0)]);
    telar::testing::advance_time(HELD);
    settled(&mut tree, &[release(20.0, 18.0)]);
    let (x, y) = row_at(2).expect("let go on the trigger, however late, it stays open");
    assert_eq!(seen.get(), None);

    settled(&mut tree, &[press(x, y), release(x, y)]);
    assert_eq!(seen.get(), Some("Save"));
}

#[test]
fn a_button_let_go_at_once_over_a_row_chooses_nothing() {
    crate::test_support::fresh_layout_runtime();
    let seen = signal(None);
    let mut tree = ComponentList::new(reporting(rows(&["New", "Open", "Save"]), seen));
    let _ = tree.commands();

    settled(&mut tree, &[press(20.0, 18.0)]);
    let (x, y) = row_at(0).expect("the menu is open");
    settled(&mut tree, &[release(x, y)]);
    assert_eq!(seen.get(), None);
    assert!(row_at(0).is_some(), "the menu stays open");
}

#[test]
fn a_finger_opens_a_menu_once_it_is_lifted() {
    crate::test_support::fresh_layout_runtime();
    let mut tree = ComponentList::new(reporting(rows(&["New", "Open"]), signal(None)));
    let _ = tree.commands();

    let [down, up] = telar::testing::finger_tap(20.0, 18.0);
    settled(&mut tree, &[down]);
    assert_eq!(row_at(0), None);
    settled(&mut tree, &[up]);
    assert!(row_at(0).is_some());
}

const COPY: Does = Does("Copy", "Mod+C");

/// A menu of `COPY` over two fields, each copying what is its own, in a window.
fn over_two_fields(done: &Done) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let field = |label: &'static str| {
        let props = TextInputProps::props()
            .label(label)
            .value(signal(String::new()));
        doing(
            label,
            &[COPY],
            done,
            vec![text_input(props.build()).unwrap()],
        )
    };
    let rows =
        markup(|rows| MarkupCall::call(rows, ItemProps::props().command(COPY).build(), item));
    let menu = menu(
        MenuProps::props()
            .trigger(menu_trigger("Edit"))
            .children(rows)
            .build(),
    )
    .unwrap();
    let window = telar::Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(300.0),
        vec![menu, field("Title"), field("Notes")],
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(400.0, 300.0));
    compute_layout(
        window.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();
    let tree = ComponentList::new(telar::WindowRoot::new(telar::box_item(window)));
    settle(&tree);
    tree
}

/// The control of `role` a reader meets after `before` others of it.
fn control(role: telar::Role, before: usize) -> telar::focus::Exposed {
    telar::focus::exposed()
        .into_iter()
        .filter(|control| control.role == role)
        .nth(before)
        .unwrap_or_else(|| panic!("{role:?} {before} is on the surface"))
}

/// A row acts on the field the keyboard was in before the menu opened, and gives it the keyboard back.
#[test]
fn a_row_s_command_acts_on_the_field_the_menu_was_opened_from() {
    let done = Done::default();
    let mut tree = over_two_fields(&done);
    for (at, name) in [(1, "Notes"), (0, "Title")] {
        let field = control(telar::Role::TextInput, at).id;
        telar::focus::request(field);
        telar::focus::request(control(telar::Role::Button, 0).id);
        route(&mut tree, &named(NamedKey::ArrowDown));
        settle(&tree);
        assert!(control(telar::Role::MenuItem, 0).enabled, "{name}");
        route(&mut tree, &named(NamedKey::Enter));
        settle(&tree);
        assert_eq!(done.take(), [format!("{name}: Copy")]);
        assert_eq!(telar::focus::current(), Some(field), "{name}");
    }
}

/// A command finds the menu that ran it gone, so one that goes back leaves the page instead of closing the menu again.
#[test]
fn a_command_that_goes_back_goes_back_from_the_page_and_not_from_the_menu() {
    crate::test_support::fresh_layout_runtime();
    let back = || telar::dismiss_top(CloseCause::Back);
    let closed_something = Rc::new(Cell::new(None));
    let told = closed_something.clone();
    let rows = markup(|rows| {
        let row = ItemProps::props().command(Does("Back", "Alt+Left"));
        MarkupCall::call(rows, row.build(), item)
    });
    let menu = menu(
        MenuProps::props()
            .trigger(menu_trigger("Go"))
            .children(rows)
            .build(),
    )
    .unwrap();
    let page = telar::StyledContainer::new(
        LayoutStyle::new().width(400.0).height(300.0),
        |_| telar::RectStyle::default(),
        vec![menu],
    )
    .unwrap()
    .commands(telar::commands_from(
        telar::CommandScope::Surface,
        || vec![Does("Back", "Alt+Left")],
        move |_: Does| told.set(Some(back())),
    ));
    compute_layout(
        page.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(telar::WindowRoot::new(telar::box_item(page)));
    settle(&tree);
    settled(&mut tree, &[press(20.0, 18.0), release(20.0, 18.0)]);
    let (x, y) = row_at(0).expect("the menu is open");
    telar::batch(|| {
        route(&mut tree, &press(x, y));
        route(&mut tree, &release(x, y));
    });
    assert_eq!(closed_something.get(), Some(false));
}

/// A row is grayed while nothing the menu acts on binds its command.
#[test]
fn a_row_whose_command_nothing_can_answer_is_disabled() {
    let done = Done::default();
    let mut tree = over_two_fields(&done);
    telar::focus::request(control(telar::Role::Button, 0).id);
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    assert!(!control(telar::Role::MenuItem, 0).enabled);
}

#[test]
fn an_open_menu_shows_the_keys_a_person_gives_a_command_as_they_are_given() {
    let tree = open_over_commands(telar::KeyboardConvention::Pc);
    let undo = telar::AnyCommand::from(Does("Undo", "Mod+Z"));
    let shows = |keys: &str| telar::testing::texts(&tree).iter().any(|text| text == keys);
    telar::rebind_command(&undo, vec![telar::keys!("Alt+Backspace")]);
    settle(&tree);
    assert!(shows("Alt+Backspace") && !shows("Ctrl+Z"));
    telar::rebind_command(&undo, vec![]);
    settle(&tree);
    assert!(!shows("Alt+Backspace"));
    telar::restore_command_keys(&undo);
    settle(&tree);
    assert!(shows("Ctrl+Z"));
}

#[test]
fn a_row_wider_than_the_window_ends_in_an_ellipsis() {
    const LONG: &str = "A row of a menu that says more than the whole window has room for, as a name somebody else wrote can, all of it on the one line every row of a menu is drawn on, however long it goes on for";
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = menu(
        MenuProps::props()
            .trigger(crate::test_support::menu_trigger("Actions"))
            .children(labelled(&[LONG]))
            .build(),
    )
    .unwrap();
    lay_out_in_window(item.layout_node());
    let mut tree = ComponentList::new(item);
    settle(&tree);
    let trigger = exposed(telar::focus::Role::Button).expect("the trigger");
    telar::focus::request(trigger);
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert!(crate::test_support::cut_with_an_ellipsis(
        &tree.commands(),
        LONG,
        800.0
    ));
}
