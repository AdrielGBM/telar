use telar::testing::{Scoped, center, named, press, release, route};
use telar::{
    AvailableSpace, ComponentList, Container, LayoutItem, LayoutStyle, NamedKey, Role, Toggled,
    compute_layout, relayout_if_dirty, signal,
};

use super::*;
use crate::controls::select::select::{SelectProps, select};
use crate::shared::{panel_pad, row_height};
use crate::test_support::{drawn, fresh_layout_runtime, options};

const WINDOW_WIDTH: f32 = 800.0;
const WINDOW_HEIGHT: f32 = 300.0;

fn rows(count: usize) -> crate::Rows<usize> {
    options((0..count).map(|n| (n, format!("Row {n}"))))
}

fn settle(tree: &ComponentList) {
    telar::testing::settle_motion();
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// A select of `count` rows whose trigger stands `top` px down the window, opened from the keyboard.
fn opened(count: usize, top: f32) -> (Scoped<ComponentList>, RwSignal<Option<usize>>) {
    fresh_layout_runtime();
    let picked = signal(Some(0usize));
    let mut tree = telar::testing::scoped(|| {
        let field = select(
            SelectProps::props()
                .label("Choice")
                .label_hidden(true)
                .value(picked)
                .children(rows(count))
                .build(),
        )
        .unwrap();
        let root =
            Container::new(LayoutStyle::new().flex_column().pad_top(top), vec![field]).unwrap();
        telar::backend::set_surface_size(telar::Size::new(WINDOW_WIDTH, WINDOW_HEIGHT));
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(WINDOW_WIDTH),
            AvailableSpace::Definite(WINDOW_HEIGHT),
        )
        .unwrap();
        ComponentList::new(root)
    });
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    (tree, picked)
}

fn list() -> Rect {
    let lists = drawn(Role::ListBox);
    assert_eq!(lists.len(), 1, "one open list: {lists:?}");
    lists[0]
}

fn bottom(rect: Rect) -> f32 {
    rect.y + rect.height
}

#[test]
fn a_short_list_is_as_tall_as_its_rows() {
    let (_tree, _) = opened(3, 0.0);
    let list = list();
    assert_eq!(list.height, 3.0 * row_height(telar::ControlSize::Regular));
    assert_eq!(
        list.y,
        crate::shared::control_height(telar::ControlSize::Regular)
            + crate::shared::popup_offset(telar::ControlSize::Regular)
            + panel_pad(telar::ControlSize::Regular),
        "under its trigger"
    );
}

/// Forty rows are 1280px; in a 300px window the list used to open at its full height and run off the bottom of the surface.
#[test]
fn a_long_list_is_capped_to_the_window_and_scrolls_to_the_cursor() {
    let (mut tree, picked) = opened(40, 0.0);
    let list = list();
    assert!(
        bottom(list) + panel_pad(telar::ControlSize::Regular) <= WINDOW_HEIGHT,
        "inside the window: {list:?}"
    );
    assert!(
        list.height < 40.0 * row_height(telar::ControlSize::Regular),
        "cut to the room: {list:?}"
    );

    route(&mut tree, &named(NamedKey::End));
    settle(&tree);
    let last = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Option && node.name == "Row 39")
        .expect("the cursor's row is announced")
        .rect;
    assert!(
        last.y >= list.y - 0.5 && bottom(last) <= bottom(list) + 0.5,
        "the cursor's row is scrolled into the list: {last:?} in {list:?}"
    );

    let (x, y) = center(last);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    assert_eq!(
        picked.get(),
        Some(39),
        "and the row drawn there is the one pressed"
    );
}

#[test]
fn a_dropdown_near_the_bottom_opens_above_its_trigger() {
    let top = 220.0;
    let (mut tree, picked) = opened(5, top);
    let list = list();
    assert_eq!(
        list.height,
        5.0 * row_height(telar::ControlSize::Regular),
        "whole, since it fits above"
    );
    assert!(
        bottom(list) + panel_pad(telar::ControlSize::Regular) <= top,
        "above the trigger: {list:?}"
    );

    let first = drawn(Role::Option)[0];
    let (x, y) = center(first);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    assert_eq!(
        picked.get(),
        Some(0),
        "a flipped list answers where it is drawn"
    );
}

#[test]
fn a_long_list_near_the_bottom_is_capped_to_the_room_above() {
    let top = 220.0;
    let (_tree, _) = opened(40, top);
    let list = list();
    assert!(
        bottom(list) + panel_pad(telar::ControlSize::Regular) <= top,
        "above the trigger: {list:?}"
    );
    assert!(
        list.y - panel_pad(telar::ControlSize::Regular) >= 0.0,
        "inside the window: {list:?}"
    );
}

#[test]
fn a_dropdown_with_more_room_below_stays_below_however_long_it_is() {
    let top = 100.0;
    let (_tree, _) = opened(40, top);
    let list = list();
    assert!(
        list.y >= top + crate::shared::control_height(telar::ControlSize::Regular),
        "below the trigger: {list:?}"
    );
    assert!(bottom(list) <= WINDOW_HEIGHT, "inside the window: {list:?}");
}

fn exposed(role: Role) -> telar::focus::Exposed {
    telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role)
        .unwrap_or_else(|| panic!("a {role:?} is exposed"))
}

/// A select is a combobox whose list is only ever pointed into: the keyboard stays on the trigger, which names the list it opened and the row its cursor is on, and Tab finds no stop in the list.
#[test]
fn an_open_select_keeps_the_keyboard_and_points_into_its_list() {
    let (_tree, _) = opened(3, 0.0);
    let trigger = exposed(Role::ComboBox).id;
    let list = exposed(Role::ListBox).id;
    assert_eq!(telar::focus::current(), Some(trigger));
    assert_eq!(telar::focus::controls_state(trigger), Some(list));
    let first_row = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Option)
        .expect("the rows are announced")
        .id;
    assert_eq!(
        telar::focus::active_descendant_state(trigger),
        Some(first_row),
        "the cursor starts on what is chosen"
    );
    assert!(
        telar::focus::tab_order().iter().all(|stop| stop.id != list),
        "the list is no Tab stop"
    );
    telar::focus::focus_next();
    assert_eq!(telar::focus::current(), Some(trigger), "Tab stays put");
}

/// Whichever way an open select is closed, the keyboard is on it afterwards: Escape and a pick leave it there, and a press away — which the runner answers by clearing focus before the press arrives — gives it back.
#[test]
fn every_way_of_closing_a_select_leaves_the_keyboard_on_it() {
    let (mut tree, picked) = opened(3, 0.0);
    let trigger = exposed(Role::ComboBox).id;
    route(&mut tree, &named(NamedKey::Escape));
    settle(&tree);
    assert_eq!(telar::focus::current(), Some(trigger), "after Escape");
    assert_eq!(telar::focus::controls_state(trigger), None, "shut");

    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    let (x, y) = center(drawn(Role::Option)[2]);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settle(&tree);
    assert_eq!(picked.get(), Some(2));
    assert_eq!(telar::focus::current(), Some(trigger), "after a pick");

    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    let (x, y) = (WINDOW_WIDTH as f64 - 10.0, WINDOW_HEIGHT as f64 - 10.0);
    telar::focus::blur_from_pointer(x as f32, y as f32);
    assert_eq!(telar::focus::current(), None, "a press away clears focus");
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settle(&tree);
    assert_eq!(
        telar::focus::current(),
        Some(trigger),
        "and closing gives it back"
    );
    assert!(
        !telar::focus::is_focus_visible(trigger),
        "as the press away left it, without a ring"
    );
}

/// An option picked with the pointer from a select the keyboard opened leaves the trigger as the press left it: the press is the last word on focus, though the list's layer took it, so no ring.
#[test]
fn an_option_picked_with_the_pointer_leaves_the_trigger_without_a_ring() {
    let (mut tree, picked) = opened(3, 0.0);
    let trigger = exposed(Role::ComboBox).id;
    assert!(
        telar::focus::is_focus_visible(trigger),
        "opened from the keyboard"
    );
    let (x, y) = center(drawn(Role::Option)[2]);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settle(&tree);
    assert_eq!(picked.get(), Some(2));
    assert_eq!(telar::focus::current(), Some(trigger));
    assert!(!telar::focus::is_focus_visible(trigger));
}

/// A key closing a select a press opened is the keyboard taking over, though the list's layer took the key: Escape, or Enter confirming the option the cursor is on, leaves the trigger with its ring.
#[test]
fn a_key_closing_a_select_a_press_opened_leaves_the_trigger_with_its_ring() {
    let (mut tree, _) = opened(3, 0.0);
    let trigger = exposed(Role::ComboBox).id;
    route(&mut tree, &named(NamedKey::Escape));
    settle(&tree);
    let (tx, ty) = center(drawn(Role::ComboBox)[0]);
    for closing in [NamedKey::Escape, NamedKey::Enter] {
        route(&mut tree, &press(tx, ty));
        route(&mut tree, &release(tx, ty));
        settle(&tree);
        assert!(
            telar::focus::controls_state(trigger).is_some(),
            "the press opened it"
        );
        assert!(
            !telar::focus::is_focus_visible(trigger),
            "opened by a press"
        );
        route(&mut tree, &named(closing.clone()));
        settle(&tree);
        assert_eq!(
            telar::focus::controls_state(trigger),
            None,
            "{closing:?} shut it"
        );
        assert_eq!(telar::focus::current(), Some(trigger), "{closing:?}");
        assert!(telar::focus::is_focus_visible(trigger), "{closing:?}");
    }
}

/// Keyboard all the way through: an option picked with the keys leaves the trigger ring and all.
#[test]
fn an_option_picked_with_the_keys_leaves_the_trigger_with_its_ring() {
    let (mut tree, picked) = opened(3, 0.0);
    let trigger = exposed(Role::ComboBox).id;
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert_eq!(picked.get(), Some(1));
    assert_eq!(telar::focus::current(), Some(trigger));
    assert!(telar::focus::is_focus_visible(trigger));
}

/// Enter and Space on an open select confirm the row the cursor is on and shut the list, rather than pressing the trigger that would shut it with nothing chosen; on a shut one they open it again.
#[test]
fn enter_and_space_on_an_open_select_confirm_the_highlighted_row() {
    let (mut tree, picked) = opened(3, 0.0);
    let trigger = exposed(Role::ComboBox).id;
    let is_open = || telar::focus::controls_state(trigger).is_some();

    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert_eq!(picked.get(), Some(1));
    assert!(!is_open(), "the pick shut the list");

    route(&mut tree, &named(NamedKey::Space));
    settle(&tree);
    assert!(is_open(), "Space opens a shut select");
    route(&mut tree, &named(NamedKey::ArrowDown));
    route(&mut tree, &named(NamedKey::Space));
    settle(&tree);
    assert_eq!(picked.get(), Some(2));
    assert!(!is_open());
}

/// A select's list is a list box of options, each saying whether it is the bound choice: the one picked, not the one the cursor is on.
#[test]
fn a_select_s_rows_are_options_that_say_which_one_is_chosen() {
    let (mut tree, picked) = opened(3, 0.0);
    let selection = || -> Vec<Option<Toggled>> {
        telar::focus::exposed()
            .into_iter()
            .filter(|exposed| exposed.role == Role::Option)
            .map(|exposed| exposed.toggled)
            .collect()
    };
    assert_eq!(
        selection(),
        [Some(Toggled::On), Some(Toggled::Off), Some(Toggled::Off)]
    );
    assert!(
        telar::focus::exposed()
            .iter()
            .all(|exposed| exposed.role != Role::MenuItem && exposed.role != Role::Menu),
        "nothing in a select is announced as a menu"
    );

    route(&mut tree, &named(NamedKey::ArrowDown));
    settle(&tree);
    assert_eq!(
        selection(),
        [Some(Toggled::On), Some(Toggled::Off), Some(Toggled::Off)],
        "moving the cursor chooses nothing"
    );

    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert_eq!(picked.get(), Some(1));
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    assert_eq!(
        selection(),
        [Some(Toggled::Off), Some(Toggled::On), Some(Toggled::Off)]
    );
}

#[test]
fn controls_of_every_kind_standing_in_a_row_are_drawn_at_one_height() {
    use crate::{ButtonProps, MenuProps, button, menu};
    use telar::focus::Role;

    fresh_layout_runtime();
    let items = vec![
        button(ButtonProps::props().label("Open").build()).unwrap(),
        button(
            crate::test_support::ghost_ink_button()
                .icon("lucide:search")
                .label("Find")
                .build(),
        )
        .unwrap(),
        menu(
            MenuProps::props()
                .trigger(crate::test_support::menu_trigger("File"))
                .build(),
        )
        .unwrap(),
        select(
            SelectProps::<usize>::props()
                .label("Choice")
                .label_hidden(true)
                .children(rows(1))
                .build(),
        )
        .unwrap(),
    ];
    let root = telar::Container::new(
        telar::LayoutStyle::new()
            .flex_row()
            .align(telar::AlignItems::CENTER)
            .width(WINDOW_WIDTH)
            .height(WINDOW_HEIGHT),
        items,
    )
    .unwrap();
    telar::backend::set_surface_size(telar::Size::new(WINDOW_WIDTH, WINDOW_HEIGHT));
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(WINDOW_WIDTH),
        AvailableSpace::Definite(WINDOW_HEIGHT),
    )
    .unwrap();
    relayout_if_dirty();
    let _tree = ComponentList::new(telar::box_item(root));
    let heights: Vec<f32> = [Role::Button, Role::ComboBox]
        .into_iter()
        .flat_map(drawn)
        .map(|rect| rect.height)
        .collect();
    assert_eq!(heights.len(), 4, "{heights:?}");
    assert!(
        heights
            .iter()
            .all(|height| *height == crate::shared::control_height(telar::ControlSize::Regular)),
        "{heights:?}"
    );
}

/// A select's list keeps the popup offset from its field on whichever side it opens, and its tokens name one of their own.
#[test]
fn a_list_keeps_the_popup_offset_from_its_field_on_either_side() {
    let offset = crate::shared::popup_offset(telar::ControlSize::Regular);
    let (flipped, _) = opened(5, 220.0);
    assert_eq!(
        bottom(list()) + panel_pad(telar::ControlSize::Regular),
        220.0 - offset,
        "over the field, flipped"
    );
    drop(flipped);

    fresh_layout_runtime();
    telar::set_theme(crate::test_support::TokensTheme {
        role: 4.0,
        tokens: Some(crate::SelectTokens {
            offset: Some(20.0),
            ..crate::SelectTokens::default()
        }),
    });
    let picked = signal(Some(0usize));
    let field = select(
        SelectProps::props()
            .label("Choice")
            .label_hidden(true)
            .value(picked)
            .children(rows(3))
            .build(),
    )
    .unwrap();
    let field = Container::new(LayoutStyle::new().flex_column(), vec![field]).unwrap();
    telar::backend::set_surface_size(telar::Size::new(WINDOW_WIDTH, WINDOW_HEIGHT));
    compute_layout(
        field.layout_node(),
        AvailableSpace::Definite(WINDOW_WIDTH),
        AvailableSpace::Definite(WINDOW_HEIGHT),
    )
    .unwrap();
    let mut tree = ComponentList::new(field);
    settle(&tree);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::Enter));
    settle(&tree);
    let shown = list();
    assert_eq!(
        shown.y - panel_pad(telar::ControlSize::Regular),
        crate::shared::control_height(telar::ControlSize::Regular) + 20.0
    );
    telar::set_theme(crate::test_support::TokensTheme::<crate::SelectTokens> {
        role: 4.0,
        tokens: None,
    });
}
