use std::time::Duration;

use telar::testing::{Drawn, drawn_text, hold, key_with, play_motion, route, settle_motion};
use telar::{
    AvailableSpace, BorderRadius, Children, ComponentList, DrawCommand, Key, LayoutStyle, Location,
    NamedKey, RwSignal, compute_layout, new_container, relayout_if_dirty, signal, use_theme_tokens,
};

use crate::test_support::text_body;
use crate::{
    NavigationMenuItemProps, NavigationMenuLinkProps, NavigationMenuProps, NavigationMenuTokens,
    navigation_menu, navigation_menu_item, navigation_menu_link,
};

#[derive(Clone, Default)]
struct Themed {
    menus: Option<NavigationMenuTokens>,
}

impl telar::ThemeTokens for Themed {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(menus) = &self.menus {
            extensions.insert(menus.clone());
        }
    }
}

/// A bar of two items, "Product" holding "Design" and "Resources" holding "Docs", each held open while its signal reads true, at the top of a window 800 px wide.
fn mounted(product: RwSignal<bool>, resources: RwSignal<bool>) -> ComponentList {
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    let items = Children::new(move || {
        Ok(vec![
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Product")
                    .open(product)
                    .children(text_body("Design"))
                    .build(),
            )?,
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Resources")
                    .open(resources)
                    .children(text_body("Docs"))
                    .build(),
            )?,
        ])
    });
    let menu = navigation_menu(
        NavigationMenuProps::props()
            .label("Main")
            .children(items)
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(800.0).height(400.0),
        &[menu.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    ComponentList::new(menu)
}

fn drawn(tree: &ComponentList, words: &str) -> Option<Drawn> {
    relayout_if_dirty();
    drawn_text(tree, words)
}

fn halfway() -> Duration {
    use_theme_tokens().motion_medium() / 2
}

/// The panel moving to the next item takes what that item holds in from that item's side, fading in as it comes, and comes to rest where the panel holds it; moving back takes the first item's in from the other side.
#[test]
fn what_the_panel_holds_slides_in_from_the_side_of_the_item_it_moved_to() {
    crate::test_support::fresh_layout_runtime();
    let (product, resources) = (signal(true), signal(false));
    let tree = mounted(product, resources);
    drawn(&tree, "Design").expect("the first item's panel shows");
    settle_motion();

    resources.set(true);
    relayout_if_dirty();
    play_motion(halfway());
    let coming = drawn(&tree, "Docs").expect("drawn as it comes in");
    settle_motion();
    let resting = drawn(&tree, "Docs").expect("drawn at rest");
    assert!(!product.get(), "the first item lets go of its panel");
    assert!(coming.opacity > 0.0 && coming.opacity < 1.0, "{coming:?}");
    assert!(
        coming.rect.x > resting.rect.x,
        "in from the end, where Resources stands"
    );
    assert_eq!(resting.opacity, 1.0);

    product.set(true);
    relayout_if_dirty();
    play_motion(halfway());
    let back = drawn(&tree, "Design").expect("drawn as it comes back");
    settle_motion();
    let home = drawn(&tree, "Design").expect("drawn at rest");
    assert!(
        back.rect.x < home.rect.x,
        "in from the start, where Product stands"
    );
}

/// Under reduced motion what the next item holds is drawn at rest the moment the panel moves to it.
#[test]
fn with_reduced_motion_the_panel_moves_to_the_next_item_at_once() {
    crate::test_support::fresh_layout_runtime();
    telar::set_reduced_motion_override(Some(true));
    let (product, resources) = (signal(true), signal(false));
    let tree = mounted(product, resources);
    drawn(&tree, "Design");
    resources.set(true);
    let moved = drawn(&tree, "Docs");
    settle_motion();
    let rested = drawn(&tree, "Docs");
    telar::set_reduced_motion_override(None);

    assert_eq!(moved.as_ref().map(|drawn| drawn.opacity), Some(1.0));
    assert_eq!(moved, rested);
}

fn framed_corners(tree: &ComponentList) -> Vec<BorderRadius> {
    relayout_if_dirty();
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { style, .. } if style.border.is_some() => Some(style.radius),
            _ => None,
        })
        .collect()
}

/// The panel is rounded as the theme rounds its surfaces.
#[test]
fn the_panel_is_rounded_as_a_surface() {
    crate::test_support::fresh_layout_runtime();
    let tree = mounted(signal(true), signal(false));
    assert!(framed_corners(&tree).contains(&BorderRadius::all(crate::metrics::radius_surface())));
}

/// The panel takes its corners from the tokens where they name them.
#[test]
fn the_panel_s_corners_follow_the_tokens() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Themed {
        menus: Some(NavigationMenuTokens {
            radius: Some(13.0),
            ..NavigationMenuTokens::default()
        }),
    });
    let tree = mounted(signal(true), signal(false));
    assert!(framed_corners(&tree).contains(&BorderRadius::all(13.0)));
}

/// An item built outside a navigation menu has no bar to stand in, and is refused as it builds.
#[test]
fn an_item_outside_a_navigation_menu_is_refused() {
    crate::test_support::fresh_layout_runtime();
    let refused = navigation_menu_item(NavigationMenuItemProps::props().label("Product").build())
        .err()
        .expect("refused");
    assert!(refused.to_string().contains("navigation_menu"), "{refused}");
}

fn links(titles: &'static [&'static str]) -> Children {
    Children::new(move || {
        titles
            .iter()
            .map(|title| {
                navigation_menu_link(
                    NavigationMenuLinkProps::props()
                        .label(*title)
                        .to(Location::root().segment(title.to_lowercase()))
                        .build(),
                )
            })
            .collect()
    })
}

/// A bar of "Product", whose panel holds the links "Design" and "Prototype" and is held open while `product` reads true, "Resources", whose panel holds "Docs", and the link "Pricing".
fn bar_of_links(product: RwSignal<bool>) -> ComponentList {
    bar_of_panels(product, links(&["Design", "Prototype"]))
}

/// [`bar_of_links`], the panel of "Product" holding `content`.
fn bar_of_panels(product: RwSignal<bool>, content: Children) -> ComponentList {
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    let items = Children::new(move || {
        Ok(vec![
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Product")
                    .open(product)
                    .children(content)
                    .build(),
            )?,
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Resources")
                    .children(links(&["Docs"]))
                    .build(),
            )?,
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Pricing")
                    .to(Location::root().segment("pricing"))
                    .build(),
            )?,
        ])
    });
    let menu = navigation_menu(
        NavigationMenuProps::props()
            .label("Main")
            .children(items)
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(800.0).height(400.0),
        &[menu.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let tree = ComponentList::new(telar::WindowRoot::new(menu));
    settle(&tree);
    tree
}

fn settle(tree: &ComponentList) {
    settle_motion();
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

fn tab(tree: &mut ComponentList, backwards: bool) {
    let modifiers = hold(backwards, false);
    route(tree, &key_with(Key::Named(NamedKey::Tab), modifiers));
    hold(false, false);
    settle(tree);
}

fn focused_name(tree: &ComponentList) -> Option<String> {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.focused)
        .map(|node| node.name)
}

/// Tab walks an open panel's links right after its item and goes on from the last to the next item; Shift+Tab walks back into the panel from that item, and out of it to its own.
#[test]
fn tab_walks_a_panel_between_its_item_and_the_next_and_shift_tab_walks_it_back() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let product = signal(true);
    let mut tree = bar_of_links(product);

    telar::focus::focus_next();
    settle(&tree);
    assert_eq!(focused_name(&tree).as_deref(), Some("Product"));
    tab(&mut tree, false);
    assert_eq!(focused_name(&tree).as_deref(), Some("Design"));
    tab(&mut tree, false);
    assert_eq!(focused_name(&tree).as_deref(), Some("Prototype"));
    tab(&mut tree, false);
    assert_eq!(
        focused_name(&tree).as_deref(),
        Some("Resources"),
        "past the panel's last link Tab goes on to the next item"
    );
    assert!(
        !product.get(),
        "and the keyboard leaving puts the panel away"
    );

    product.set(true);
    settle(&tree);
    tab(&mut tree, true);
    assert_eq!(
        focused_name(&tree).as_deref(),
        Some("Prototype"),
        "Shift+Tab from the next item walks back into the panel"
    );
    tab(&mut tree, true);
    assert_eq!(focused_name(&tree).as_deref(), Some("Design"));
    tab(&mut tree, true);
    assert_eq!(focused_name(&tree).as_deref(), Some("Product"));
}

/// A submenu's panel is walked right after its own item inside the outer panel, and the outer panel's controls after it go on from there.
#[test]
fn tab_walks_a_submenu_s_panel_right_after_its_item_inside_the_outer_panel() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    let areas = Children::new(|| {
        Ok(vec![
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Design")
                    .open(signal(true))
                    .children(links(&["Auto layout"]))
                    .build(),
            )?,
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Handoff")
                    .to(Location::root().segment("handoff"))
                    .build(),
            )?,
        ])
    });
    let submenu = Children::new(move || {
        Ok(vec![navigation_menu(
            NavigationMenuProps::props()
                .label("Product areas")
                .orientation(telar::Axis::Vertical)
                .children(areas)
                .build(),
        )?])
    });
    let items = Children::new(move || {
        Ok(vec![
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Product")
                    .open(signal(true))
                    .children(submenu)
                    .build(),
            )?,
            navigation_menu_item(
                NavigationMenuItemProps::props()
                    .label("Pricing")
                    .to(Location::root().segment("pricing"))
                    .build(),
            )?,
        ])
    });
    let menu = navigation_menu(
        NavigationMenuProps::props()
            .label("Main")
            .children(items)
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(800.0).height(400.0),
        &[menu.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(telar::WindowRoot::new(menu));
    settle(&tree);

    telar::focus::focus_next();
    settle(&tree);
    let mut walked = vec![focused_name(&tree)];
    for _ in 0..4 {
        tab(&mut tree, false);
        walked.push(focused_name(&tree));
    }
    let walked: Vec<&str> = walked
        .iter()
        .map(|name| name.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(
        walked,
        ["Product", "Design", "Auto layout", "Handoff", "Pricing"]
    );
}

/// A menu opened with the keyboard from inside a panel leaves the panel open under it.
#[test]
fn a_menu_opened_from_inside_a_panel_keeps_the_panel() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let product = signal(true);
    let menu = Children::one(|| {
        crate::menu(
            crate::MenuProps::props()
                .trigger(crate::test_support::menu_trigger("More"))
                .children(crate::test_support::menu_items(&["Archive"]))
                .build(),
        )
    });
    let mut tree = bar_of_panels(product, menu);
    telar::focus::focus_next();
    settle(&tree);
    tab(&mut tree, false);
    assert_eq!(focused_name(&tree).as_deref(), Some("More"));
    route(&mut tree, &telar::testing::named(NamedKey::Enter));
    settle(&tree);
    let shows_row = |tree: &ComponentList| {
        telar::inspect::snapshot(&tree.commands())
            .iter()
            .any(|node| node.role == telar::Role::MenuItem && node.name == "Archive")
    };
    assert!(shows_row(&tree));
    assert!(product.get());
    route(&mut tree, &telar::testing::named(NamedKey::Escape));
    settle(&tree);
    assert!(!shows_row(&tree));
    assert!(product.get());
    assert_eq!(focused_name(&tree).as_deref(), Some("More"));
}
