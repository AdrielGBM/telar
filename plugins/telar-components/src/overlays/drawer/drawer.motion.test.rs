use telar::testing::{Drawn, Scoped, drawn_text, play_motion, settle_motion};
use telar::{
    AvailableSpace, ComponentList, Direction, LayoutStyle, RwSignal, Side, compute_layout,
    new_container, relayout_if_dirty, signal, use_theme_tokens,
};

use crate::test_support::text_body;
use crate::{DrawerProps, drawer};

/// A drawer titled "Filters" on `side` of a 400 px window, bound to `open`.
fn mounted(open: RwSignal<bool>, side: Side) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::testing::scoped(|| {
        let item = drawer(
            DrawerProps::props()
                .control(open)
                .title("Filters")
                .side(side)
                .children(text_body("Drawer body"))
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[item.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(item)
    })
}

fn title(tree: &ComponentList) -> Option<Drawn> {
    relayout_if_dirty();
    drawn_text(tree, "Filters")
}

/// Where the drawer's title is drawn halfway through its entrance, and once it is in.
fn entering(side: Side, direction: Direction) -> (Drawn, Drawn) {
    telar::set_direction(direction);
    let open = signal(false);
    let tree = mounted(open, side);
    open.set(true);
    relayout_if_dirty();
    play_motion(use_theme_tokens().motion_long() / 2);
    let midway = title(&tree).expect("drawn as it enters");
    settle_motion();
    let rest = title(&tree).expect("drawn once in");
    telar::set_direction(Direction::Ltr);
    (midway, rest)
}

/// A drawer crosses in from the edge it is pinned to: the end is the right of a left-to-right surface and the left of a right-to-left one.
#[test]
fn an_opening_drawer_crosses_in_from_its_edge() {
    let (midway, rest) = entering(Side::End, Direction::Ltr);
    assert!(
        midway.rect.x > rest.rect.x,
        "from the right: {midway:?} against {rest:?}"
    );
    assert!(midway.opacity > 0.0 && midway.opacity < 1.0);
    assert_eq!(rest.opacity, 1.0);

    let (midway, rest) = entering(Side::End, Direction::Rtl);
    assert!(
        midway.rect.x < rest.rect.x,
        "from the left: {midway:?} against {rest:?}"
    );

    let (midway, rest) = entering(Side::Below, Direction::Ltr);
    assert!(
        midway.rect.y > rest.rect.y,
        "from the bottom: {midway:?} against {rest:?}"
    );
}

/// Closed, the drawer crosses back out over its edge, unheard meanwhile, and is gone once its exit has played.
#[test]
fn a_closing_drawer_crosses_back_out_unheard() {
    let open = signal(false);
    let tree = mounted(open, Side::End);
    open.set(true);
    relayout_if_dirty();
    settle_motion();
    let rest = title(&tree).expect("open");

    open.set(false);
    relayout_if_dirty();
    play_motion(use_theme_tokens().motion_long() / 2);
    let leaving = title(&tree).expect("still drawn as it leaves");
    assert!(leaving.rect.x > rest.rect.x, "on its way out to the right");
    let heard = telar::inspect::snapshot(&tree.commands())
        .iter()
        .any(|node| node.name == "Filters");
    assert!(!heard, "a reader no longer hears it");

    settle_motion();
    assert_eq!(title(&tree), None, "gone once its exit has played");
}

/// Under reduced motion the drawer stands at its edge the moment it opens.
#[test]
fn with_reduced_motion_a_drawer_opens_in_place() {
    telar::set_reduced_motion_override(Some(true));
    let open = signal(false);
    let tree = mounted(open, Side::End);
    open.set(true);
    let opened = title(&tree);
    settle_motion();
    let rest = title(&tree);
    telar::set_reduced_motion_override(None);
    assert!(opened.is_some());
    assert_eq!(opened, rest);
}
