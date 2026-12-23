use telar::focus::{self, Role};
use telar::testing::{key_with, named, route};
use telar::{
    AvailableSpace, Children, ComponentList, Key, LayoutStyle, ModifiersState, NamedKey,
    OverlayControl, RwSignal, compute_layout, relayout_if_dirty, signal,
};

use crate::test_support::{ghost_ink_button, menu_items};
use crate::{ButtonProps, MenuProps, MenubarProps, button, menu, menubar};

/// A bar's menu called `label`, its trigger disabled where `disabled` says, open while `open` reads true.
fn bar_menu(
    label: &'static str,
    disabled: bool,
    open: RwSignal<bool>,
) -> Result<Box<dyn telar::LayoutItem>, telar::LayoutError> {
    menu(
        MenuProps::props()
            .control(OverlayControl::from(open))
            .trigger(Children::one(move || {
                button(ghost_ink_button().label(label).disabled(disabled).build())
            }))
            .children(menu_items(&["New file", "Open…"]))
            .build(),
    )
}

/// A bar of File, Edit and View, Edit disabled where `edit_disabled` says, each open while its signal reads true, and after it a "Canvas" button, laid out in a 600px window.
fn mounted(edit_disabled: bool, open: [RwSignal<bool>; 3]) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let menus = Children::new(move || {
        Ok(vec![
            bar_menu("File", false, open[0])?,
            bar_menu("Edit", edit_disabled, open[1])?,
            bar_menu("View", false, open[2])?,
        ])
    });
    let bar = menubar(
        MenubarProps::props()
            .label("Editor")
            .children(menus)
            .build(),
    )
    .unwrap();
    let after = button(ButtonProps::props().label("Canvas").build()).unwrap();
    let window = telar::Container::new(
        LayoutStyle::new().flex_column().width(600.0).height(400.0),
        vec![bar, after],
    )
    .unwrap();
    telar::set_surface_size(telar::Size::new(600.0, 400.0));
    compute_layout(
        telar::LayoutItem::layout_node(&window),
        AvailableSpace::Definite(600.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let tree = ComponentList::new(telar::box_item(window));
    settle(&tree);
    tree
}

fn settle(tree: &ComponentList) {
    telar::testing::settle_motion();
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

fn press(tree: &mut ComponentList, key: NamedKey) {
    route(tree, &named(key));
    settle(tree);
}

/// The name of what holds focus, or of the item a focused bar points a reader at.
fn focused(tree: &ComponentList) -> Option<(Role, String)> {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let held = nodes.iter().find(|node| node.focused)?;
    let pointed = held
        .active_descendant
        .filter(|_| held.role == Role::MenuBar)
        .and_then(|item| nodes.iter().find(|node| node.id == Some(item)));
    let at = pointed.unwrap_or(held);
    Some((at.role.clone(), at.name.clone()))
}

fn signals() -> [RwSignal<bool>; 3] {
    [signal(false), signal(false), signal(false)]
}

/// Tab from a menu of the bar goes on past the bar, as from the bar itself, and the menu shuts as the keyboard leaves it.
#[test]
fn tab_from_an_open_menu_shuts_it_and_goes_on_past_the_bar() {
    let open = signals();
    let mut tree = mounted(false, open);
    focus::focus_next();
    press(&mut tree, NamedKey::ArrowDown);
    assert!(open[0].get(), "Down opens the menu under the cursor");

    focus::focus_next();
    settle(&tree);
    assert!(!open[0].get(), "the keyboard leaving the menu shuts it");
    assert_eq!(
        focused(&tree),
        Some((Role::Button, "Canvas".to_string())),
        "Tab goes on to what follows the bar"
    );
}

/// F10 brings the keyboard to the bar's first menu from anywhere on the surface, shutting the one open; Shift+F10 is the context menu's, and the bar leaves it.
#[test]
fn f10_brings_the_keyboard_to_the_first_menu_from_anywhere() {
    let open = signals();
    let mut tree = mounted(false, open);
    focus::focus_next();
    focus::focus_next();
    assert_eq!(focused(&tree), Some((Role::Button, "Canvas".to_string())));

    let shifted = ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    };
    route(&mut tree, &key_with(Key::Named(NamedKey::F10), shifted));
    settle(&tree);
    assert_eq!(focused(&tree), Some((Role::Button, "Canvas".to_string())));

    open[2].set(true);
    settle(&tree);
    press(&mut tree, NamedKey::F10);
    assert!(!open[2].get(), "F10 shuts the menu open");
    assert_eq!(
        focused(&tree),
        Some((Role::MenuItem, "File".to_string())),
        "the bar holds the keyboard, its cursor on the first menu"
    );
}

/// The arrows along the bar pass over a disabled menu, from the bar and from inside an open menu alike.
#[test]
fn the_arrows_pass_over_a_disabled_menu() {
    let open = signals();
    let mut tree = mounted(true, open);
    focus::focus_next();
    press(&mut tree, NamedKey::ArrowRight);
    assert_eq!(focused(&tree), Some((Role::MenuItem, "View".to_string())));

    press(&mut tree, NamedKey::ArrowRight);
    press(&mut tree, NamedKey::ArrowDown);
    assert!(open[0].get());
    assert_eq!(
        focused(&tree),
        Some((Role::Menu, "File".to_string())),
        "a bar's menu is called what its item is"
    );
    press(&mut tree, NamedKey::ArrowRight);
    assert!(!open[0].get() && !open[1].get(), "Edit is passed over");
    assert!(open[2].get(), "View opens in File's place");
    assert_eq!(focused(&tree), Some((Role::Menu, "View".to_string())));
}

/// A menu of the bar opened from outside, through its `control`, shuts the one showing: one shows at a time however each was opened.
#[test]
fn one_menu_shows_at_a_time_however_it_was_opened() {
    let open = signals();
    let tree = mounted(false, open);
    open[0].set(true);
    settle(&tree);
    open[1].set(true);
    settle(&tree);
    assert!(!open[0].get(), "File shuts as Edit opens");
    assert!(open[1].get());
}
