use telar::LayoutItem;
use telar::testing::{drawn_text, named, play_motion, route, settle_motion};
use telar::{
    AvailableSpace, ComponentList, LayoutStyle, MarkupCall, compute_layout, markup,
    relayout_if_dirty, use_theme_tokens,
};

use crate::layout::list::list::{ItemProps, item};
use crate::overlays::menu::menu::*;

/// A menu of two rows under its trigger at the top of a 400 × 300 window, opened from the keyboard.
fn opened() -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let mut tree = telar::testing::scoped(|| {
        let rows = markup(|rows| {
            for label in ["New", "Open"] {
                MarkupCall::call(
                    rows,
                    ItemProps::props()
                        .key(label.to_string())
                        .label(label)
                        .build(),
                    item,
                )?;
            }
            Ok(())
        });
        let item = menu(
            MenuProps::props()
                .trigger(crate::test_support::menu_trigger("File"))
                .children(rows)
                .build(),
        )
        .unwrap();
        let root = telar::Container::new(
            LayoutStyle::new().flex_column(),
            vec![telar::box_item(item)],
        )
        .unwrap();
        telar::set_surface_size(telar::Size::new(800.0, 300.0));
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(300.0),
        )
        .unwrap();
        ComponentList::new(root)
    });
    relayout_if_dirty();
    telar::focus::focus_next();
    route(&mut tree, &named(telar::NamedKey::Enter));
    relayout_if_dirty();
    tree
}

/// A menu's panel, as every list dropped beside its control, fades in a little out of its trigger, and is whole where it stands once in.
#[test]
fn a_menu_panel_emerges_out_of_its_trigger() {
    let tree = opened();
    play_motion(use_theme_tokens().motion_short() / 2);
    relayout_if_dirty();
    let midway = drawn_text(&tree, "Open").expect("drawn as it enters");
    settle_motion();
    relayout_if_dirty();
    let rest = drawn_text(&tree, "Open").expect("drawn once in");

    assert!(midway.opacity > 0.0 && midway.opacity < 1.0, "{midway:?}");
    assert!(midway.rect.y < rest.rect.y, "nearer the trigger above it");
    assert_eq!(rest.opacity, 1.0);
}
