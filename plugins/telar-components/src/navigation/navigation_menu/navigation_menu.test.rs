use std::time::Duration;

use telar::testing::{Drawn, drawn_text, play_motion, settle_motion};
use telar::{
    AvailableSpace, BorderRadius, Children, ComponentList, DrawCommand, LayoutStyle, RwSignal,
    compute_layout, new_container, relayout_if_dirty, signal, use_theme_tokens,
};

use crate::test_support::text_body;
use crate::{
    NavigationMenuItemProps, NavigationMenuProps, NavigationMenuTokens, navigation_menu,
    navigation_menu_item,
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
    telar::set_surface_size(telar::Size::new(800.0, 400.0));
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
