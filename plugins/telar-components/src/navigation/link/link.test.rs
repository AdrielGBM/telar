use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{Scoped, center, lay_out, named, press, release, route};
use telar::{
    AccessNode, ComponentList, DrawCommand, Link, LinkOpening, LinkTarget, Location, Press, Role,
    external, focus, page_anchor, relayout_if_dirty, signal,
};

use crate::shared;
use crate::{LinkProps, link};

fn mounted(props: LinkProps) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let tree = telar::testing::scoped(|| {
        let item = link(props).unwrap();
        lay_out(item.layout_node(), 400.0, 100.0);
        ComponentList::new(item)
    });
    let _ = tree.commands();
    tree
}

fn the_link(tree: &ComponentList) -> AccessNode {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role.link().is_some())
        .expect("a link")
}

fn drawn_style(tree: &ComponentList, text: &str) -> telar::TextStyle {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { text: t, style, .. } if t.as_ref() == text => {
                Some((**style).clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("`{text}` is drawn"))
}

fn draws_a_mark(tree: &ComponentList) -> bool {
    tree.commands()
        .iter()
        .any(|command| matches!(command, DrawCommand::Path { .. }))
}

#[test]
fn a_link_is_a_link_named_by_its_words_and_told_apart_by_more_than_color() {
    let tree = mounted(
        LinkProps::props()
            .label("Guide")
            .to(Location::root().segment("guide"))
            .build(),
    );
    let node = the_link(&tree);
    assert_eq!(node.name, "Guide");
    assert_eq!(
        node.role,
        Role::Link(Link::to(Location::root().segment("guide").into())),
        "a reader is told where it goes"
    );
    let style = drawn_style(&tree, "Guide");
    assert!(style.decoration.underline);
    let ink = style.color.solid_color();
    assert!(
        shared::surface().contrast_ratio(ink) >= 4.5,
        "the accent is taken toward the ink until it reads on the surface"
    );
    assert!(
        !draws_a_mark(&tree),
        "a link inside the application draws no arrow"
    );
}

#[test]
fn a_link_that_leaves_the_application_says_so_to_the_eye_and_the_ear() {
    let tree = mounted(
        LinkProps::props()
            .label("Source")
            .to(external("https://example.com/telar"))
            .build(),
    );
    assert_eq!(the_link(&tree).name, "Source (external link)");
    assert!(draws_a_mark(&tree), "an arrow follows the words");
}

#[test]
fn the_arrow_follows_where_the_link_goes() {
    let leaves = signal(false);
    let tree = mounted(
        LinkProps::props()
            .label("Docs")
            .to(LinkTarget::of(move || match leaves.get() {
                true => external("https://example.com/docs").ok(),
                false => Some(page_anchor("docs")),
            }))
            .build(),
    );
    assert!(!draws_a_mark(&tree));
    leaves.set(true);
    relayout_if_dirty();
    assert!(draws_a_mark(&tree));
    assert_eq!(the_link(&tree).name, "Docs (external link)");
}

#[test]
fn the_current_link_is_announced_as_current_and_drawn_strong() {
    let tree = mounted(
        LinkProps::props()
            .label("Home")
            .to(Location::root())
            .current(true)
            .build(),
    );
    assert_eq!(the_link(&tree).current, Some(telar::CurrentKind::Page));
    assert_eq!(
        drawn_style(&tree, "Home").font_weight,
        shared::strong_weight()
    );
}

#[test]
fn a_press_runs_its_handler_told_the_link_opens_in_place_and_the_keyboard_reaches_it() {
    let pressed = Rc::new(RefCell::new(Vec::new()));
    let sink = pressed.clone();
    let mut tree = mounted(
        LinkProps::props()
            .label("Settings")
            .to(page_anchor("settings"))
            .on_press(move |press: Press| sink.borrow_mut().push(press.opens))
            .build(),
    );
    let at = center(the_link(&tree).rect);
    route(&mut tree, &press(at.0, at.1));
    route(&mut tree, &release(at.0, at.1));
    assert_eq!(*pressed.borrow(), [Some(LinkOpening::InPlace)]);

    focus::clear();
    focus::focus_next();
    assert_eq!(
        focus::current().map(telar::AccessId::own),
        the_link(&tree).id,
        "Tab reaches it"
    );
    route(&mut tree, &named(telar::NamedKey::Enter));
    assert_eq!(
        *pressed.borrow(),
        [Some(LinkOpening::InPlace), Some(LinkOpening::InPlace)],
        "and Enter presses it"
    );
}

#[test]
fn a_link_with_nowhere_to_go_points_a_reader_nowhere() {
    let tree = mounted(
        LinkProps::props()
            .label("Profile")
            .to(LinkTarget::of(|| None::<Location>))
            .build(),
    );
    assert_eq!(the_link(&tree).role, Role::Link(Link::default()));
}

#[test]
fn a_named_tone_colors_the_words_and_ink_leaves_them_as_the_text_around() {
    let danger = drawn_style(
        &mounted(
            LinkProps::props()
                .label("Delete")
                .to(Location::root())
                .tone(telar::Tone::Danger)
                .build(),
        ),
        "Delete",
    );
    let danger = danger.color.solid_color();
    assert!(shared::surface().contrast_ratio(danger) >= 4.5);
    let accent = drawn_style(
        &mounted(
            LinkProps::props()
                .label("Delete")
                .to(Location::root())
                .build(),
        ),
        "Delete",
    );
    assert_ne!(danger, accent.color.solid_color());

    let plain = drawn_style(
        &mounted(
            LinkProps::props()
                .label("More")
                .to(Location::root())
                .tone(telar::Tone::Ink)
                .build(),
        ),
        "More",
    );
    assert_eq!(
        plain.color.solid_color(),
        telar::Inherited::initial().text.color.solid_color()
    );
    assert!(plain.decoration.underline);
}

#[test]
fn a_link_is_the_size_of_the_text_around_it() {
    let style = drawn_style(
        &mounted(
            LinkProps::props()
                .label("Guide")
                .to(Location::root())
                .build(),
        ),
        "Guide",
    );
    assert_eq!(style.font_size, telar::Inherited::initial().text.font_size);
}

#[test]
fn what_leads_and_trails_stands_either_side_of_the_words() {
    let tree = mounted(
        LinkProps::props()
            .label("Assets")
            .to(Location::root())
            .leading(crate::test_support::text_body("<"))
            .trailing(crate::test_support::text_body("12"))
            .build(),
    );
    let at = |needle: &str| {
        tree.commands()
            .iter()
            .position(|command| matches!(command, DrawCommand::Text { text, .. } if text.as_ref() == needle))
            .unwrap_or_else(|| panic!("{needle} is drawn"))
    };
    assert!(at("<") < at("Assets") && at("Assets") < at("12"));
    assert_eq!(the_link(&tree).name, "Assets", "named by its words alone");
}

fn mounted_in_text(props: LinkProps, font_size: f32) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let tree = telar::testing::scoped(|| {
        let around =
            telar::Container::new(telar::LayoutStyle::row(), vec![link(props).unwrap()]).unwrap();
        let node = telar::LayoutItem::layout_node(&around);
        telar::declare(node, telar::Declared::default().with_font_size(font_size));
        lay_out(node, 400.0, 200.0);
        ComponentList::new(telar::box_item(around))
    });
    let _ = tree.commands();
    relayout_if_dirty();
    let _ = tree.commands();
    tree
}

#[test]
fn its_icon_and_its_arrow_scale_with_the_text_around_it() {
    let body = telar::Inherited::initial().text.font_size;
    let wide = |props: fn() -> LinkProps, font_size: f32| {
        let tree = mounted_in_text(props(), font_size);
        let drawn = tree.commands().iter().find_map(|command| match command {
            DrawCommand::Path { data, .. } => data.bounds(),
            _ => None,
        });
        drawn.expect("a mark is drawn").width
    };
    let icon = || {
        LinkProps::props()
            .label("Done")
            .icon(crate::Mark::Check)
            .to(Location::root())
            .build()
    };
    let leaving = || {
        LinkProps::props()
            .label("Source")
            .to(external("https://example.com/source"))
            .build()
    };
    for (what, props) in [
        ("an icon", icon as fn() -> LinkProps),
        ("the arrow", leaving),
    ] {
        let (at_body, at_twice) = (wide(props, body), wide(props, body * 2.0));
        assert!(
            at_twice >= at_body * 1.8,
            "{what} grows with the text: {at_body} then {at_twice}"
        );
    }
}
