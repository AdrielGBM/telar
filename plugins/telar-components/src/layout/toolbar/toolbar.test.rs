use std::cell::Cell;
use std::rc::Rc;

use crate::button;
use crate::layout::toolbar::toolbar::{ToolbarProps, toolbar};
use crate::test_support::{docs, followed};
use telar::focus::{self, Role};
use telar::testing::{Scoped, center, named, press, release, route};
use telar::{
    AvailableSpace, Axis, Children, ComponentList, ConsumedKeys, Container, Direction, DrawCommand,
    Event, LayoutError, LayoutItem, LayoutStyle, NamedKey, Rect, RwSignal, WindowRoot, box_item,
    compute_layout, signal,
};

struct Bar {
    tree: Scoped<ComponentList>,
    fired: Rc<[Cell<u32>]>,
}

fn bar(fired: Rc<[Cell<u32>]>, children: Children) -> Bar {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let tree = telar::testing::scoped(|| {
        let bar = toolbar(
            ToolbarProps::props()
                .label("Tools")
                .children(children)
                .build(),
        )
        .unwrap();
        let root = Container::new(
            LayoutStyle::new().flex_row().width(400.0).height(100.0),
            vec![bar],
        )
        .unwrap();
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
        ComponentList::new(box_item(root))
    });
    let _ = tree.commands();
    Bar { tree, fired }
}

fn counting_bar(disabled: [bool; 3]) -> Bar {
    let (fired, children) = counting_items(disabled);
    bar(fired, children)
}

/// Three items, `Item 0` to `Item 2`, those `disabled` says disabled, each counting its presses in its own cell of what this answers beside them.
fn counting_items(disabled: [bool; 3]) -> (Rc<[Cell<u32>]>, Children) {
    let fired: Rc<[Cell<u32>]> = (0..3).map(|_| Cell::new(0)).collect();
    let items = fired.clone();
    let children = Children::new(move || {
        let mut built = Vec::new();
        for (index, off) in disabled.into_iter().enumerate() {
            let sink = items.clone();
            let item = button(
                crate::test_support::ghost_ink_button()
                    .icon("lucide:search")
                    .label(format!("Item {index}"))
                    .disabled(off)
                    .on_press(move |_| sink[index].set(sink[index].get() + 1))
                    .build(),
            )
            .unwrap();
            built.push(item);
        }
        Ok(built)
    });
    (fired, children)
}

/// Enter on an item keeps the ring of the toolbar holding focus, a tap on one of its items hides it, and the next arrow brings it back.
#[test]
fn the_ring_follows_the_input_that_pressed_an_item() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let (fired, children) = counting_items([false; 3]);
    let built = toolbar(
        ToolbarProps::props()
            .label("Tools")
            .children(children)
            .build(),
    )
    .unwrap();
    let mut tree = ComponentList::new(WindowRoot::new(built));
    tree.on_event(&Event::WindowResized {
        width: 400,
        height: 100,
    });
    let _ = tree.commands();

    route(&mut tree, &named(NamedKey::Tab));
    let held = focus::current().expect("Tab enters the toolbar");
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(fired[0].get(), 1);
    assert!(focus::is_focus_visible(held), "Enter keeps the ring");

    let item = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.name == "Item 1")
        .expect("the second item is drawn");
    let (x, y) = center(item.rect);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    assert_eq!(fired[1].get(), 1);
    assert_eq!(focus::current(), Some(held), "the toolbar keeps focus");
    assert!(!focus::is_focus_visible(held), "a tap hides the ring");

    route(&mut tree, &named(NamedKey::ArrowRight));
    assert!(focus::is_focus_visible(held), "an arrow brings it back");
}

impl Bar {
    fn press(&mut self, key: NamedKey) {
        self.tree.on_event(&named(key));
    }

    fn activated(&mut self) -> usize {
        self.press(NamedKey::Enter);
        let at = self.fired.iter().position(|count| count.get() > 0);
        self.fired.iter().for_each(|count| count.set(0));
        at.expect("an item fired")
    }

    /// The name of the item a focused toolbar points a reader at, or `None` when it points at none.
    fn pointed(&self) -> Option<String> {
        let nodes = telar::inspect::snapshot(&self.tree.commands());
        let toolbar = nodes
            .iter()
            .find(|node| node.role == Role::Toolbar && node.focused)?;
        let item = toolbar.active_descendant?;
        nodes
            .iter()
            .find(|node| node.id == Some(item))
            .map(|node| node.name.clone())
    }
}

#[test]
fn the_whole_toolbar_is_one_tab_stop() {
    let _bar = counting_bar([false; 3]);

    focus::focus_next();
    let entered = focus::current().expect("Tab enters the toolbar");
    focus::focus_next();
    assert_eq!(
        focus::current(),
        Some(entered),
        "and there is no second stop to reach"
    );
}

#[test]
fn the_toolbar_is_exposed_once_with_its_axis() {
    let _bar = counting_bar([false; 3]);

    let toolbars: Vec<_> = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Toolbar)
        .collect();
    assert_eq!(toolbars.len(), 1);
    assert_eq!(toolbars[0].orientation, Some(Axis::Horizontal));
}

#[test]
fn enter_presses_the_first_item_on_arrival() {
    let mut bar = counting_bar([false; 3]);

    focus::focus_next();
    assert_eq!(bar.activated(), 0);
}

#[test]
fn the_arrows_move_between_items_and_wrap() {
    let mut bar = counting_bar([false; 3]);
    focus::focus_next();

    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.activated(), 1);
    bar.press(NamedKey::ArrowRight);
    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.activated(), 0);
    bar.press(NamedKey::ArrowLeft);
    assert_eq!(bar.activated(), 2);
}

#[test]
fn home_and_end_jump_to_the_ends() {
    let mut bar = counting_bar([false; 3]);
    focus::focus_next();

    bar.press(NamedKey::End);
    assert_eq!(bar.activated(), 2);
    bar.press(NamedKey::Home);
    assert_eq!(bar.activated(), 0);
}

#[test]
fn a_disabled_item_is_stepped_over() {
    let mut bar = counting_bar([false, true, false]);
    focus::focus_next();

    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.activated(), 2);
}

#[test]
fn a_disabled_first_item_hands_the_cursor_to_the_first_enabled_one() {
    let mut bar = counting_bar([true, false, false]);
    focus::focus_next();

    assert_eq!(bar.activated(), 1);
    bar.press(NamedKey::Home);
    assert_eq!(bar.activated(), 1);
}

#[test]
fn space_presses_the_current_item_like_enter() {
    let mut bar = counting_bar([false; 3]);
    focus::focus_next();

    bar.press(NamedKey::ArrowRight);
    bar.press(NamedKey::Space);
    assert_eq!(bar.fired[1].get(), 1);
}

#[test]
fn keys_the_toolbar_does_not_keep_are_left_alone() {
    let mut bar = counting_bar([false; 3]);
    focus::focus_next();

    bar.press(NamedKey::ArrowDown);
    assert!(bar.fired.iter().all(|count| count.get() == 0));
}

#[test]
fn a_reader_is_pointed_at_the_item_the_cursor_is_on() {
    let mut bar = counting_bar([false, true, false]);
    focus::focus_next();

    assert_eq!(bar.pointed().as_deref(), Some("Item 0"));
    bar.press(NamedKey::ArrowRight);
    assert_eq!(
        bar.pointed().as_deref(),
        Some("Item 2"),
        "the disabled item the cursor stepped over is not pointed at"
    );
    bar.press(NamedKey::Home);
    assert_eq!(bar.pointed().as_deref(), Some("Item 0"));
}

/// An item's hint shows while the toolbar's cursor rests on it, as it shows for a focused control, and goes once the cursor moves on.
#[test]
fn an_item_s_hint_shows_while_the_toolbar_s_cursor_rests_on_it() {
    let mut bar = counting_bar([false; 3]);
    let shows = |bar: &Bar, name: &str| {
        for _ in 0..4 {
            telar::relayout_if_dirty();
            let _ = bar.tree.commands();
        }
        crate::test_support::find_text(&bar.tree.commands(), name)
    };
    assert!(!shows(&bar, "Item 0"));
    focus::focus_next();
    assert!(
        shows(&bar, "Item 0"),
        "the cursor resting on it shows its hint"
    );
    bar.press(NamedKey::ArrowRight);
    assert!(!shows(&bar, "Item 0"), "the cursor moving on hides it");
    assert!(shows(&bar, "Item 1"), "and shows the next item's");
}

/// Where the hint of a toolbar's first item is drawn, and where that item is, with the toolbar running along `orientation` in the middle of a surface reading `direction` and its cursor on the item.
fn hint_and_first_item(orientation: Axis, direction: Direction) -> (Rect, Rect) {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    telar::set_direction(direction);
    let (_, children) = counting_items([false; 3]);
    let tree = telar::testing::scoped(|| {
        let bar = toolbar(
            ToolbarProps::props()
                .label("Tools")
                .orientation(orientation)
                .children(children)
                .build(),
        )
        .unwrap();
        let root = Container::new(
            LayoutStyle::new()
                .flex_row()
                .width(400.0)
                .height(400.0)
                .pad_x(150.0)
                .pad_y(150.0),
            vec![bar],
        )
        .unwrap();
        telar::testing::lay_out(root.layout_node(), 400.0, 400.0);
        ComponentList::new(box_item(root))
    });
    let _ = tree.commands();
    focus::focus_next();
    for _ in 0..4 {
        telar::relayout_if_dirty();
        let _ = tree.commands();
    }
    let mut hint = None;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let DrawCommand::Text { text, rect, .. } = command
            && text.as_ref() == "Item 0"
        {
            hint.get_or_insert(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    let item = crate::test_support::drawn(Role::Button)[0];
    telar::set_direction(Direction::Ltr);
    (hint.expect("the item's hint shows"), item)
}

#[test]
fn a_horizontal_toolbar_shows_an_item_s_hint_below_it() {
    let (hint, item) = hint_and_first_item(Axis::Horizontal, Direction::Ltr);
    assert!(hint.y >= item.y + item.height, "{hint:?} below {item:?}");
}

/// Below an item of a column the hint would cover the next item, so it stands beside it, at the end the surface reads toward.
#[test]
fn a_vertical_toolbar_shows_an_item_s_hint_beside_it_toward_the_end() {
    let (hint, item) = hint_and_first_item(Axis::Vertical, Direction::Ltr);
    assert!(hint.x >= item.x + item.width, "{hint:?} after {item:?}");
    assert!(
        hint.y < item.y + item.height && hint.y + hint.height > item.y,
        "{hint:?} level with {item:?}"
    );
    let (hint, item) = hint_and_first_item(Axis::Vertical, Direction::Rtl);
    assert!(
        hint.x + hint.width <= item.x,
        "{hint:?} before {item:?} in a right-to-left surface"
    );
}

#[test]
fn an_item_is_announced_as_a_button_and_is_no_tab_stop_of_its_own() {
    let _bar = counting_bar([false; 3]);

    let items: Vec<_> = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Button)
        .collect();
    assert_eq!(items.len(), 3);
    focus::focus_next();
    let toolbar = focus::current();
    focus::focus_next();
    assert_eq!(focus::current(), toolbar, "Tab never stops on an item");
}

#[test]
fn right_to_left_swaps_which_arrow_moves_forward() {
    let mut bar = counting_bar([false; 3]);
    focus::focus_next();

    telar::set_direction(Direction::Rtl);
    bar.press(NamedKey::ArrowLeft);
    let forward = bar.activated();
    bar.press(NamedKey::ArrowRight);
    let back = bar.activated();
    telar::set_direction(Direction::Ltr);
    assert_eq!(
        forward, 1,
        "left moves forward when the toolbar reads right to left"
    );
    assert_eq!(back, 0, "and right moves back");
}

#[test]
fn a_vertical_toolbar_keeps_up_and_down_whatever_the_direction() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let fired: Rc<[Cell<u32>; 2]> = Rc::new(Default::default());
    let items = fired.clone();
    let children = Children::new(move || {
        let mut built = Vec::new();
        for index in 0..2 {
            let sink = items.clone();
            let item = button(
                crate::test_support::ghost_ink_button()
                    .icon("lucide:search")
                    .label(format!("Item {index}"))
                    .on_press(move |_| sink[index].set(sink[index].get() + 1))
                    .build(),
            )
            .unwrap();
            built.push(item);
        }
        Ok(built)
    });
    let item = toolbar(
        ToolbarProps::props()
            .label("Tools")
            .orientation(telar::Axis::Vertical)
            .children(children)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 100.0, 400.0);
    let mut tree = ComponentList::new(item);
    let _ = tree.commands();
    focus::focus_next();

    telar::set_direction(Direction::Rtl);
    tree.on_event(&named(NamedKey::ArrowDown));
    tree.on_event(&named(NamedKey::Enter));
    telar::set_direction(Direction::Ltr);
    assert_eq!(fired[1].get(), 1, "down still moves forward");
}

/// A toolbar whose first item is a button and whose second is a button that goes to [`docs`], each counting its presses, with Tab already on the toolbar.
fn bar_with_a_link() -> Bar {
    let pressed: Rc<[Cell<u32>]> = (0..2).map(|_| Cell::new(0)).collect();
    let sink = pressed.clone();
    let children = Children::new(move || {
        let (bold, docs_press) = (sink.clone(), sink.clone());
        Ok(vec![
            button(
                crate::test_support::ghost_ink_button()
                    .icon("lucide:bold")
                    .label("Bold")
                    .on_press(move |_| bold[0].set(bold[0].get() + 1))
                    .build(),
            )?,
            button(
                crate::test_support::ghost_ink_button()
                    .icon("lucide:book")
                    .label("Docs")
                    .to(docs())
                    .on_press(move |_| docs_press[1].set(docs_press[1].get() + 1))
                    .build(),
            )?,
        ])
    });
    let bar = bar(pressed, children);
    telar::backend::receive_location_history(vec![telar::Location::root()]);
    focus::focus_next();
    bar
}

/// A button with a destination is one of the toolbar's items announced as a link: no Tab stop of its own, reached with the arrows, and followed by Enter once its press has run.
#[test]
fn an_item_that_goes_somewhere_is_reached_with_the_arrows_and_followed_on_enter() {
    let mut bar = bar_with_a_link();
    let toolbar = focus::current().expect("Tab enters the toolbar");

    let links = focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role.link().is_some())
        .count();
    assert_eq!(links, 1);
    focus::focus_next();
    assert_eq!(focus::current(), Some(toolbar), "the link is no Tab stop");

    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.pointed().as_deref(), Some("Docs"));
    bar.press(NamedKey::Enter);
    assert_eq!(followed(), 1);
    assert_eq!(bar.fired[1].get(), 1);
    assert_eq!(bar.fired[0].get(), 0);
}

/// Space presses a button item but leaves a link item alone, as it leaves a link.
#[test]
fn space_presses_a_button_item_and_leaves_a_link_item_alone() {
    let mut bar = bar_with_a_link();

    bar.press(NamedKey::Space);
    assert_eq!(bar.fired[0].get(), 1);
    bar.press(NamedKey::ArrowRight);
    bar.press(NamedKey::Space);
    assert_eq!(followed(), 0);
    assert_eq!(bar.fired[1].get(), 0);
}

/// The toolbar keeps Space from its host only while its cursor is on an item Space presses, so on a link it is left to scroll the page, and keeps Enter on every item.
#[test]
fn the_toolbar_keeps_space_only_while_its_cursor_is_on_an_item_space_presses() {
    let kept = |steps: usize| {
        let keys = crate::test_support::declared_keys(Role::Toolbar, || {
            let mut bar = bar_with_a_link();
            for _ in 0..steps {
                bar.press(NamedKey::ArrowRight);
            }
            bar.tree
        });
        keys[0]
    };
    let on_button = kept(0);
    assert!(
        on_button.contains(ConsumedKeys::ACTIVATION),
        "{on_button:?}"
    );
    let on_link = kept(1);
    assert!(on_link.contains(ConsumedKeys::ENTER), "{on_link:?}");
    assert!(!on_link.contains(ConsumedKeys::SPACE), "{on_link:?}");
}

fn labeled(label: &'static str, on_press: impl Fn(telar::Press) + 'static) -> crate::ButtonProps {
    crate::test_support::ghost_ink_button()
        .icon("lucide:search")
        .label(label)
        .on_press(on_press)
        .build()
}

/// The children `if $shown { button label }` lowers to, between the items before and after it.
fn shown_while(
    shown: RwSignal<bool>,
    props: impl Fn() -> crate::ButtonProps + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let region = telar::fragment(
        move || if shown.get() { vec![()] } else { Vec::new() },
        |_| (),
        move |_| Ok(vec![button(props())?]),
        0.0,
    );
    Ok(box_item(Container::from_slots(
        LayoutStyle::row(),
        vec![region],
    )?))
}

#[test]
fn pressing_an_item_that_leaves_the_toolbar_moves_the_cursor_to_one_still_there() {
    let can_undo = signal(true);
    let children = Children::new(move || {
        Ok(vec![
            shown_while(can_undo, move || {
                labeled("Undo", move |_| can_undo.set(false))
            })?,
            button(labeled("Redo", |_| {}))?,
        ])
    });
    let mut bar = bar(Rc::new([]), children);
    focus::focus_next();
    assert_eq!(bar.pointed().as_deref(), Some("Undo"));

    bar.press(NamedKey::Enter);
    telar::relayout_if_dirty();
    assert_eq!(bar.pointed().as_deref(), Some("Redo"));
}

#[test]
fn an_item_added_between_two_others_is_reached_where_it_is_drawn() {
    let show = signal(false);
    let children = Children::new(move || {
        Ok(vec![
            button(labeled("Bold", |_| {}))?,
            shown_while(show, || labeled("Link", |_| {}))?,
            button(labeled("Italic", |_| {}))?,
        ])
    });
    let mut bar = bar(Rc::new([]), children);
    show.set(true);
    telar::relayout_if_dirty();
    focus::focus_next();

    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.pointed().as_deref(), Some("Link"));
    bar.press(NamedKey::End);
    assert_eq!(bar.pointed().as_deref(), Some("Italic"));
    bar.press(NamedKey::ArrowLeft);
    assert_eq!(bar.pointed().as_deref(), Some("Link"));
}

#[test]
fn a_hidden_item_is_skipped_by_the_arrows() {
    let shown = signal(false);
    let children = Children::new(move || {
        let hidden = button(labeled("Strike", |_| {}))?;
        telar::place_item(hidden.layout_node(), move |style| style.shown(shown.get())).unwrap();
        Ok(vec![
            button(labeled("Bold", |_| {}))?,
            hidden,
            button(labeled("Italic", |_| {}))?,
        ])
    });
    let mut bar = bar(Rc::new([]), children);
    focus::focus_next();

    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.pointed().as_deref(), Some("Italic"));

    shown.set(true);
    telar::relayout_if_dirty();
    bar.press(NamedKey::ArrowLeft);
    assert_eq!(bar.pointed().as_deref(), Some("Strike"));
}

#[test]
fn a_button_in_an_overlay_opened_from_an_item_is_no_item_of_the_toolbar() {
    let children = Children::new(|| {
        let opened = telar::Overlay::click_through(LayoutStyle::new(), || {
            Ok(vec![button(labeled("Inside", |_| {}))?])
        })?;
        let trigger = Container::new(
            LayoutStyle::row(),
            vec![button(labeled("More", |_| {}))?, box_item(opened)],
        )?;
        Ok(vec![button(labeled("Bold", |_| {}))?, box_item(trigger)])
    });
    let mut bar = bar(Rc::new([]), children);
    focus::focus_next();

    bar.press(NamedKey::End);
    assert_eq!(bar.pointed().as_deref(), Some("More"));
    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.pointed().as_deref(), Some("Bold"));
}

#[test]
fn a_button_in_a_layer_declared_inside_the_toolbar_is_no_item_of_it() {
    let children = Children::new(|| {
        let pinned = telar::FixedLayer::new(LayoutStyle::new(), || {
            Ok(vec![button(labeled("Pinned", |_| {}))?])
        })?;
        let holder = Container::new(
            LayoutStyle::row(),
            vec![button(labeled("More", |_| {}))?, box_item(pinned)],
        )?;
        Ok(vec![button(labeled("Bold", |_| {}))?, box_item(holder)])
    });
    let mut bar = bar(Rc::new([]), children);
    focus::focus_next();

    bar.press(NamedKey::End);
    assert_eq!(bar.pointed().as_deref(), Some("More"));
    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.pointed().as_deref(), Some("Bold"));
}

#[test]
fn a_press_on_an_item_brings_the_keyboard_to_the_toolbar_without_a_ring() {
    let mut bar = counting_bar([false; 3]);
    let rect = telar::inspect::snapshot(&bar.tree.commands())
        .into_iter()
        .find(|node| node.name == "Item 1")
        .expect("an item")
        .rect;
    let (x, y) = (
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    );
    bar.tree.on_event(&telar::testing::press(x, y));
    bar.tree.on_event(&telar::testing::release(x, y));

    let held = focus::current().expect("the press brings the keyboard to the toolbar");
    assert!(!focus::is_focus_visible(held));
}

/// A rule between groups of tools runs across the toolbar, as tall as the controls beside it, is told to a reader as a separator, and is no item the arrows stop on.
#[test]
fn a_separator_parts_the_tools_across_the_toolbar_and_the_arrows_pass_it() {
    let fired: Rc<[Cell<u32>]> = (0..2).map(|_| Cell::new(0)).collect();
    let items = fired.clone();
    let children = Children::new(move || {
        let tool = |index: usize| {
            let sink = items.clone();
            button(
                crate::test_support::ghost_ink_button()
                    .icon("lucide:search")
                    .label(format!("Item {index}"))
                    .on_press(move |_| sink[index].set(sink[index].get() + 1))
                    .build(),
            )
        };
        Ok(vec![
            tool(0)?,
            crate::separator(crate::SeparatorProps::props().build())?,
            tool(1)?,
        ])
    });
    let mut bar = bar(fired, children);
    focus::focus_next();
    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.pointed().as_deref(), Some("Item 1"));

    let nodes = telar::inspect::snapshot(&bar.tree.commands());
    let rule = nodes
        .iter()
        .find(|node| node.role == Role::Separator)
        .expect("a reader is told of the rule");
    assert_eq!(rule.orientation, Some(Axis::Vertical));
    let item = nodes
        .iter()
        .find(|node| node.role == Role::Button)
        .expect("an item");
    assert_eq!(
        rule.rect.height, item.rect.height,
        "as tall as the controls beside it"
    );
}

/// An item that opens a menu opens it on the downward arrow while the cursor rests on it, as it does holding focus of its own; the cursor on any other item leaves the arrow alone.
#[test]
fn an_item_that_opens_a_menu_opens_it_on_the_downward_arrow() {
    let open = signal(false);
    let children = Children::new(move || {
        let more = crate::menu(
            crate::MenuProps::props()
                .open(telar::OverlayOpen::from(open))
                .trigger(crate::test_support::menu_trigger("More"))
                .children(crate::test_support::menu_items(&["Duplicate"]))
                .build(),
        )?;
        Ok(vec![button(labeled("Bold", |_| {}))?, more])
    });
    let mut bar = bar(Rc::new([]), children);
    focus::focus_next();

    bar.press(NamedKey::ArrowDown);
    assert!(!open.get(), "Bold opens nothing");
    bar.press(NamedKey::ArrowRight);
    assert_eq!(bar.pointed().as_deref(), Some("More"));
    bar.press(NamedKey::ArrowDown);
    assert!(
        open.get(),
        "the arrow opens the menu of the item under the cursor"
    );
}

/// What `mixed_bar` binds: a switch, the options of a toggle group, a select's choice and a field's text.
#[derive(Clone, Copy)]
struct Mixed {
    snaps: RwSignal<bool>,
    marks: RwSignal<Vec<&'static str>>,
    zoom: RwSignal<Option<u32>>,
    query: RwSignal<String>,
}

/// A toolbar 900 wide between two buttons, holding one of each kind of control: a button, a group of two toggles, a link, a switch, a select, a field and a button that opens a menu.
fn mixed_bar() -> (Scoped<ComponentList>, Mixed) {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let bound = Mixed {
        snaps: signal(false),
        marks: signal(Vec::new()),
        zoom: signal(None),
        query: signal(String::new()),
    };
    let children = Children::new(move || {
        let marks = crate::toggle_group(
            crate::ToggleGroupProps::props()
                .label("Marks")
                .label_hidden(true)
                .value(bound.marks)
                .children(Children::new(|| {
                    let item = |value, label: &'static str| {
                        let props = crate::ToggleItemProps::props().value(value).label(label);
                        crate::toggle_item(props.build())
                    };
                    Ok(vec![item("b", "Bold")?, item("i", "Italic")?])
                }))
                .build(),
        )?;
        let zoom = crate::select(
            crate::SelectProps::props()
                .label("Zoom")
                .label_hidden(true)
                .value(bound.zoom)
                .children(telar::__markup::markup(|rows| {
                    for (percent, label) in [(50u32, "Half"), (100, "Full")] {
                        let option = crate::OptionProps::props().value(percent).label(label);
                        telar::__markup::MarkupCall::call(rows, option.build(), crate::option)?;
                    }
                    Ok(())
                }))
                .build(),
        )?;
        Ok(vec![
            button(labeled("Undo", |_| {}))?,
            marks,
            crate::link(crate::LinkProps::props().label("Help").to(docs()).build())?,
            crate::switch(
                crate::SwitchProps::props()
                    .label("Snap")
                    .selected(bound.snaps)
                    .build(),
            )?,
            zoom,
            crate::text_input(
                crate::TextInputProps::props()
                    .label("Find")
                    .label_hidden(true)
                    .value(bound.query)
                    .build(),
            )?,
            crate::menu(
                crate::MenuProps::props()
                    .trigger(crate::test_support::menu_trigger("More"))
                    .children(crate::test_support::menu_items(&["Duplicate"]))
                    .build(),
            )?,
        ])
    });
    telar::backend::set_surface_size(telar::Size::new(1000.0, 600.0));
    let tree = telar::testing::scoped(|| {
        let bar = toolbar(
            ToolbarProps::props()
                .label("Tools")
                .children(children)
                .build(),
        )
        .unwrap();
        let root = Container::new(
            LayoutStyle::new().flex_column().width(1000.0).height(600.0),
            vec![
                button(labeled("Before", |_| {})).unwrap(),
                bar,
                button(labeled("After", |_| {})).unwrap(),
            ],
        )
        .unwrap();
        telar::testing::lay_out(root.layout_node(), 1000.0, 600.0);
        ComponentList::new(WindowRoot::new(box_item(root)))
    });
    settled(&tree);
    (tree, bound)
}

fn settled(tree: &ComponentList) {
    for _ in 0..3 {
        telar::relayout_if_dirty();
        let _ = tree.commands();
    }
}

fn keyed(tree: &mut ComponentList, key: NamedKey) {
    route(tree, &named(key));
    settled(tree);
}

/// The name of what holds the keyboard, or of the item a walking box that holds it points a reader at.
fn at_the_keyboard(tree: &ComponentList) -> String {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let held = nodes
        .iter()
        .find(|node| node.focused)
        .expect("something holds the keyboard");
    match held.active_descendant {
        Some(item) => nodes
            .iter()
            .find(|node| node.id == Some(item))
            .expect("the item pointed at is read")
            .name
            .clone(),
        None => held.name.clone(),
    }
}

/// The keyboard on the item of `mixed_bar` called `name`, reached with the arrows.
fn walked_to(tree: &mut ComponentList, name: &str) {
    focus::focus_next();
    focus::focus_next();
    settled(tree);
    for _ in 0..8 {
        if at_the_keyboard(tree) == name {
            return;
        }
        keyed(tree, NamedKey::ArrowRight);
    }
    panic!("no item called {name}");
}

#[test]
fn every_kind_of_control_in_a_toolbar_is_an_item_of_its_one_tab_stop() {
    let (mut tree, bound) = mixed_bar();
    focus::focus_next();
    focus::focus_next();
    settled(&tree);
    let mut walked = vec![at_the_keyboard(&tree)];
    for _ in 0..7 {
        keyed(&mut tree, NamedKey::ArrowRight);
        walked.push(at_the_keyboard(&tree));
    }
    assert_eq!(
        walked,
        [
            "Undo", "Bold", "Italic", "Help", "Snap", "Zoom", "Find", "More"
        ]
    );
    keyed(&mut tree, NamedKey::ArrowRight);
    assert_eq!(at_the_keyboard(&tree), "Undo", "and round to the first");

    keyed(&mut tree, NamedKey::ArrowRight);
    keyed(&mut tree, NamedKey::Enter);
    assert_eq!(bound.marks.get(), ["b"]);

    focus::focus_next();
    settled(&tree);
    assert_eq!(at_the_keyboard(&tree), "After");
    focus::focus_previous();
    settled(&tree);
    assert_eq!(
        at_the_keyboard(&tree),
        "Bold",
        "back where the cursor rested"
    );
}

#[test]
fn a_press_on_any_item_of_a_toolbar_leaves_the_cursor_there() {
    let (mut tree, bound) = mixed_bar();
    let snap = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Switch)
        .expect("the switch");
    let (x, y) = center(snap.rect);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settled(&tree);
    assert!(bound.snaps.get());
    assert_eq!(at_the_keyboard(&tree), "Snap");
    keyed(&mut tree, NamedKey::ArrowLeft);
    assert_eq!(at_the_keyboard(&tree), "Help");
}

/// Enter hands a field the keyboard, its arrows with it; Escape brings it back to the toolbar with the cursor on the field, and Tab from the field leaves the toolbar.
#[test]
fn a_field_in_a_toolbar_keeps_the_arrows_while_it_is_typed_into() {
    let (mut tree, bound) = mixed_bar();
    walked_to(&mut tree, "Find");
    route(
        &mut tree,
        &telar::testing::key_with(telar::Key::Char('x'), Default::default()),
    );
    assert_eq!(bound.query.get(), "", "the cursor rests on it, no more");

    keyed(&mut tree, NamedKey::Enter);
    for c in ['a', 'b'] {
        route(
            &mut tree,
            &telar::testing::key_with(telar::Key::Char(c), Default::default()),
        );
    }
    keyed(&mut tree, NamedKey::ArrowLeft);
    route(
        &mut tree,
        &telar::testing::key_with(telar::Key::Char('c'), Default::default()),
    );
    settled(&tree);
    assert_eq!(bound.query.get(), "acb", "the arrow moved the caret");

    keyed(&mut tree, NamedKey::Escape);
    assert_eq!(at_the_keyboard(&tree), "Find");
    keyed(&mut tree, NamedKey::ArrowRight);
    assert_eq!(at_the_keyboard(&tree), "More", "the toolbar walks again");

    keyed(&mut tree, NamedKey::ArrowLeft);
    keyed(&mut tree, NamedKey::Enter);
    keyed(&mut tree, NamedKey::Tab);
    assert_eq!(at_the_keyboard(&tree), "After");
}

/// Enter opens a select from the toolbar; the arrows walk its list while it shows, and along the toolbar again once it is shut.
#[test]
fn a_select_in_a_toolbar_opens_from_it_and_the_arrows_walk_on_from_it() {
    let (mut tree, bound) = mixed_bar();
    walked_to(&mut tree, "Zoom");
    keyed(&mut tree, NamedKey::Enter);
    keyed(&mut tree, NamedKey::ArrowRight);
    keyed(&mut tree, NamedKey::End);
    keyed(&mut tree, NamedKey::Enter);
    telar::testing::settle_motion();
    settled(&tree);
    assert_eq!(bound.zoom.get(), Some(100));
    keyed(&mut tree, NamedKey::ArrowRight);
    assert_eq!(at_the_keyboard(&tree), "Find");
}

/// A toolbar holding `Undo`, what `build` builds and `Redo`, between a button before it and one after it.
fn bar_around(
    build: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    telar::backend::set_surface_size(telar::Size::new(1600.0, 900.0));
    let children = Children::new(move || {
        Ok(vec![
            button(labeled("Undo", |_| {}))?,
            build()?,
            button(labeled("Redo", |_| {}))?,
        ])
    });
    let tree = telar::testing::scoped(|| {
        let bar = toolbar(
            ToolbarProps::props()
                .label("Tools")
                .children(children)
                .build(),
        )
        .unwrap();
        let root = Container::new(
            LayoutStyle::new().flex_column().width(1600.0).height(900.0),
            vec![
                button(labeled("Before", |_| {})).unwrap(),
                bar,
                button(labeled("After", |_| {})).unwrap(),
            ],
        )
        .unwrap();
        telar::testing::lay_out(root.layout_node(), 1600.0, 900.0);
        ComponentList::new(WindowRoot::new(box_item(root)))
    });
    settled(&tree);
    tree
}

fn radios(labels: &'static [&'static str]) -> Children {
    Children::new(move || {
        labels
            .iter()
            .map(|label| {
                crate::radio(
                    crate::RadioProps::props()
                        .value(*label)
                        .label(*label)
                        .build(),
                )
            })
            .collect()
    })
}

/// The names the keyboard rests on along a toolbar holding `Undo`, what `build` builds and `Redo`, from the first item to the last with the arrow that walks on, and the Tab stops met between the button before the toolbar and the one after it.
fn walk_of(build: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static) -> Walk {
    let mut tree = bar_around(build);
    let mut stops = Vec::new();
    focus::focus_next();
    for _ in 0..12 {
        focus::focus_next();
        settled(&tree);
        let at = at_the_keyboard(&tree);
        if at == "After" {
            break;
        }
        stops.push(at);
    }
    focus::clear();
    focus::focus_next();
    focus::focus_next();
    settled(&tree);
    let mut items = vec![at_the_keyboard(&tree)];
    while items.last().is_some_and(|item| item != "Redo") && items.len() < 20 {
        keyed(&mut tree, NamedKey::ArrowRight);
        items.push(at_the_keyboard(&tree));
    }
    Walk { stops, items }
}

#[derive(Debug, PartialEq)]
struct Walk {
    stops: Vec<String>,
    items: Vec<String>,
}

#[test]
fn a_toolbar_is_one_tab_stop_whichever_control_it_holds() {
    type Build = Box<dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>>;
    let held: Vec<(Build, &[&str])> = vec![
        (
            Box::new(|| crate::slider(crate::SliderProps::<f32>::props().label("Zoom").build())),
            &["Zoom"],
        ),
        (
            Box::new(|| {
                crate::slider(
                    crate::SliderProps::<[f32; 2]>::props()
                        .label("Range")
                        .build(),
                )
            }),
            &["Range, 1 of 2", "Range, 2 of 2"],
        ),
        (
            Box::new(move || {
                crate::radio_group(
                    crate::RadioGroupProps::<&str>::props()
                        .label("Align")
                        .children(radios(&["Left", "Center"]))
                        .build(),
                )
            }),
            &["Left", "Center"],
        ),
        (
            Box::new(|| crate::code_input(crate::CodeInputProps::props().label("Code").build())),
            &["Code"],
        ),
        (
            Box::new(|| {
                crate::number_input(crate::NumberInputProps::props().label("Width").build())
            }),
            &["Width"],
        ),
        (
            Box::new(|| crate::date_input(crate::DateInputProps::props().label("Due").build())),
            &["Month"],
        ),
        (
            Box::new(|| crate::time_input(crate::TimeInputProps::props().label("At").build())),
            &["Hour"],
        ),
        (
            Box::new(|| crate::color_input(crate::ColorInputProps::props().label("Ink").build())),
            &["Ink"],
        ),
        (
            Box::new(|| crate::file_input(crate::FileInputProps::props().label("Photo").build())),
            &["Choose file"],
        ),
        (
            Box::new(|| {
                crate::combobox(crate::ComboboxProps::<u32>::props().label("Font").build())
            }),
            &["Font"],
        ),
        (
            Box::new(|| crate::checkbox(crate::CheckboxProps::props().label("Grid").build())),
            &["Grid"],
        ),
        (
            Box::new(|| {
                crate::tag(
                    crate::TagProps::props()
                        .label("Draft")
                        .on_toggle(|_| {})
                        .build(),
                )
            }),
            &["Draft"],
        ),
        (
            Box::new(|| {
                crate::menu(
                    crate::MenuProps::props()
                        .trigger(Children::one(|| {
                            crate::avatar(crate::AvatarProps::props().label("Mira").build())
                        }))
                        .children(crate::test_support::menu_items(&["Sign out"]))
                        .build(),
                )
            }),
            &["Mira"],
        ),
        (
            Box::new(|| crate::pagination(crate::PaginationProps::props().pages(3usize).build())),
            &["Page 1", "Page 2", "Page 3", "Go to next page"],
        ),
        (
            Box::new(|| {
                crate::breadcrumb(
                    crate::BreadcrumbProps::props()
                        .children(Children::new(|| {
                            ["Home", "Files", "Here"]
                                .into_iter()
                                .map(|label| {
                                    let crumb = crate::BreadcrumbItemProps::props().label(label);
                                    crate::breadcrumb_item(crumb.on_press(|_| {}).build())
                                })
                                .collect()
                        }))
                        .build(),
                )
            }),
            &["Home", "Files"],
        ),
        (
            Box::new(|| {
                crate::color_picker(crate::ColorPickerProps::props().label("Fill").build())
            }),
            &["Saturation", "Hue", "Opacity", "Format", "Hex"],
        ),
    ];
    let mut wrong = Vec::new();
    for (build, names) in held {
        let walk = walk_of(build);
        let expected: Vec<&str> = ["Undo"]
            .into_iter()
            .chain(names.iter().copied())
            .chain(["Redo"])
            .collect();
        if walk.stops != ["Undo"] || walk.items != expected {
            wrong.push((expected, walk));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_whole_calendar_is_refused_in_a_toolbar() {
    crate::test_support::fresh_layout_runtime();
    let refused = toolbar(
        ToolbarProps::props()
            .label("Tools")
            .children(Children::one(|| {
                crate::date_picker(crate::DatePickerProps::props().label("Day").build())
            }))
            .build(),
    );
    let error = refused.err().expect("a calendar does not fit").to_string();
    assert!(error.contains("date_input"), "{error}");
}

/// A toolbar holding `Undo`, what `build` builds and `Redo`, the cursor on the first item of what it builds.
fn bar_at(
    build: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Scoped<ComponentList> {
    let mut tree = bar_around(build);
    focus::focus_next();
    focus::focus_next();
    settled(&tree);
    keyed(&mut tree, NamedKey::ArrowRight);
    tree
}

#[test]
fn the_arrows_walk_the_radios_of_a_toolbar_and_enter_or_space_chooses() {
    let side: RwSignal<Option<&'static str>> = signal(None);
    let mut tree = bar_at(move || {
        crate::radio_group(
            crate::RadioGroupProps::props()
                .label("Align")
                .value(side)
                .children(radios(&["Left", "Center", "Right"]))
                .build(),
        )
    });
    keyed(&mut tree, NamedKey::ArrowRight);
    assert_eq!(at_the_keyboard(&tree), "Center");
    assert_eq!(side.get(), None, "passing a radio chooses nothing");
    keyed(&mut tree, NamedKey::Enter);
    assert_eq!(side.get(), Some("Center"));
    keyed(&mut tree, NamedKey::ArrowRight);
    keyed(&mut tree, NamedKey::Space);
    assert_eq!(side.get(), Some("Right"));

    let left = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Radio && node.name == "Left")
        .expect("the radio");
    let (x, y) = center(left.rect);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    settled(&tree);
    assert_eq!(side.get(), Some("Left"));
    keyed(&mut tree, NamedKey::ArrowLeft);
    assert_eq!(
        at_the_keyboard(&tree),
        "Undo",
        "the press left the cursor there"
    );
}

/// Enter hands a slider the keyboard, its arrows with it; Escape brings it back to the toolbar with the cursor on the thumb, and Tab from the thumb leaves the toolbar.
#[test]
fn a_slider_in_a_toolbar_steps_with_the_arrows_once_entered() {
    let zoom = signal(0.5_f32);
    let mut tree = bar_at(move || {
        crate::slider(
            crate::SliderProps::props()
                .label("Zoom")
                .value(zoom)
                .step(0.1)
                .build(),
        )
    });
    assert_eq!(at_the_keyboard(&tree), "Zoom");
    assert_eq!(zoom.get(), 0.5, "the cursor rests on it, no more");
    keyed(&mut tree, NamedKey::Enter);
    keyed(&mut tree, NamedKey::ArrowRight);
    assert!((zoom.get() - 0.6).abs() < 1e-6, "{}", zoom.get());
    keyed(&mut tree, NamedKey::Escape);
    keyed(&mut tree, NamedKey::ArrowRight);
    assert_eq!(at_the_keyboard(&tree), "Redo", "the toolbar walks again");
    assert!((zoom.get() - 0.6).abs() < 1e-6, "{}", zoom.get());

    keyed(&mut tree, NamedKey::ArrowLeft);
    keyed(&mut tree, NamedKey::Enter);
    keyed(&mut tree, NamedKey::Tab);
    assert_eq!(at_the_keyboard(&tree), "After");
}

#[test]
fn a_code_in_a_toolbar_is_typed_into_once_entered() {
    let code = signal(String::new());
    let mut tree = bar_at(move || {
        crate::code_input(
            crate::CodeInputProps::props()
                .label("Code")
                .value(code)
                .build(),
        )
    });
    let digit = || telar::testing::key_with(telar::Key::Char('7'), Default::default());
    route(&mut tree, &digit());
    assert_eq!(code.get(), "", "the cursor rests on it, no more");
    keyed(&mut tree, NamedKey::Enter);
    route(&mut tree, &digit());
    settled(&tree);
    assert_eq!(code.get(), "7");
    keyed(&mut tree, NamedKey::Escape);
    keyed(&mut tree, NamedKey::ArrowRight);
    assert_eq!(at_the_keyboard(&tree), "Redo");
}

#[test]
fn down_opens_the_menu_of_the_avatar_the_cursor_is_on() {
    let open = signal(false);
    let mut tree = bar_at(move || {
        crate::menu(
            crate::MenuProps::props()
                .open(telar::OverlayOpen::from(open))
                .trigger(Children::one(|| {
                    crate::avatar(crate::AvatarProps::props().label("Mira").build())
                }))
                .children(crate::test_support::menu_items(&["Sign out"]))
                .build(),
        )
    });
    assert_eq!(at_the_keyboard(&tree), "Mira");
    assert!(!open.get());
    keyed(&mut tree, NamedKey::ArrowDown);
    assert!(open.get());
}

/// A field typed into hands the keyboard back to its toolbar as it goes, which has nothing to take it once the toolbar goes with it.
#[test]
fn a_toolbar_taken_away_while_a_field_in_it_is_typed_into_leaves_the_keyboard_nowhere() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let shown = signal(true);
    let mut tree = telar::testing::mount(
        move || {
            let region = telar::fragment(
                move || if shown.get() { vec![()] } else { Vec::new() },
                |_| (),
                |_| {
                    let field = Children::one(|| {
                        crate::text_input(
                            crate::TextInputProps::props()
                                .label("Find")
                                .label_hidden(true)
                                .build(),
                        )
                    });
                    Ok(vec![toolbar(
                        ToolbarProps::props().label("Tools").children(field).build(),
                    )?])
                },
                0.0,
            );
            Container::from_slots(
                LayoutStyle::column().width(400.0).height(100.0),
                vec![region],
            )
            .unwrap()
        },
        400,
        100,
    );
    settled(&tree);
    focus::focus_next();
    settled(&tree);
    keyed(&mut tree, NamedKey::Enter);
    route(
        &mut tree,
        &telar::testing::key_with(telar::Key::Char('a'), Default::default()),
    );
    shown.set(false);
    settled(&tree);
    assert_eq!(telar::untrack(focus::current), None);
}
