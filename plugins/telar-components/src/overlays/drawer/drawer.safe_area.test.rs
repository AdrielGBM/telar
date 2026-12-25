use telar::focus::Role;
use telar::testing::{Scoped, press, release, route, settle_motion};
use telar::{
    AccessNode, Accessible, ComponentList, Container, Direction, Insets, LayoutStyle, Rect,
    RwSignal, Side, relayout_if_dirty, signal,
};

use crate::test_support::{KEPT, PanelRole, PanelTheme, inside, safe_area, text_body};
use crate::{DrawerProps, DrawerTokens, drawer};

const WIDTH: f32 = 800.0;
const HEIGHT: f32 = 600.0;

/// A drawer on `side`, open while `open` holds, on an 800 × 600 window the system keeps `kept` of, declared in a box reading `direction`.
fn mounted(
    side: Side,
    direction: Direction,
    kept: Insets,
    open: RwSignal<bool>,
) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_safe_area_insets(kept);
    let tree = telar::testing::mount(
        move || {
            let drawer = drawer(
                DrawerProps::props()
                    .open(open)
                    .title("Filters")
                    .side(side)
                    .children(text_body("Drawer body"))
                    .build(),
            )
            .expect("the drawer builds");
            Container::new(LayoutStyle::new(), vec![drawer])
                .expect("the root builds")
                .dir(direction)
        },
        WIDTH as u32,
        HEIGHT as u32,
    );
    settled();
    tree
}

fn settled() {
    settle_motion();
    relayout_if_dirty();
}

fn node(tree: &ComponentList, role: Role) -> AccessNode {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == role)
        .unwrap_or_else(|| panic!("a {role:?} is drawn"))
}

fn close(tree: &ComponentList) -> Rect {
    let nodes = telar::inspect::snapshot(&tree.commands());
    nodes
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Close")
        .expect("the drawer draws its Close")
        .rect
}

fn tap(tree: &mut ComponentList, at: Rect) {
    let (x, y) = (at.x + at.width / 2.0, at.y + at.height / 2.0);
    route(tree, &press(x, y));
    route(tree, &release(x, y));
    settled();
}

/// Whether the panel reaches the edge of the window it is pinned to on `side` in a box reading `direction`.
fn reaches_its_edge(panel: Rect, side: Side, direction: Direction) -> bool {
    match side.edge(direction) {
        telar::ScaffoldPlace::Top => panel.y == 0.0,
        telar::ScaffoldPlace::Bottom => panel.y + panel.height == HEIGHT,
        telar::ScaffoldPlace::Left => panel.x == 0.0,
        telar::ScaffoldPlace::Right => panel.x + panel.width == WIDTH,
        telar::ScaffoldPlace::Center => unreachable!("a side is an edge"),
    }
}

/// On a window with bars and a notch, a drawer on any edge reaches that edge under the bar, while its Close stands clear of every bar and a press on it closes the drawer.
#[test]
fn a_drawer_on_each_edge_reaches_under_the_bar_and_keeps_its_close_clear_of_it() {
    let safe = safe_area(WIDTH, HEIGHT, KEPT);
    for direction in [Direction::Ltr, Direction::Rtl] {
        for side in [Side::Start, Side::End, Side::Above, Side::Below] {
            let open = signal(true);
            let mut tree = mounted(side, direction, KEPT, open);
            let panel = node(&tree, Role::Dialog).rect;
            assert!(
                reaches_its_edge(panel, side, direction),
                "{side:?} {direction:?}: {panel:?}"
            );
            let close = close(&tree);
            assert!(
                inside(close, safe),
                "{side:?} {direction:?}: {close:?} in {safe:?}"
            );
            tap(&mut tree, close);
            assert!(
                !open.get(),
                "{side:?} {direction:?}: the Close took the press"
            );
        }
    }
}

/// Floated off the window's edges by its tokens, a drawer stands that far inside the bars rather than reaching under them.
#[test]
fn a_floating_drawer_stands_clear_of_the_bars() {
    telar::set_theme(PanelTheme {
        role: PanelRole::Dialog,
        radius: 9.0,
        tokens: Some(DrawerTokens {
            inset: Some(12.0),
            ..DrawerTokens::default()
        }),
    });
    let tree = mounted(Side::Start, Direction::Ltr, KEPT, signal(true));
    let panel = node(&tree, Role::Dialog).rect;
    assert_eq!(
        (panel.x, panel.y, panel.y + panel.height),
        (
            KEPT.left + 12.0,
            KEPT.top + 12.0,
            HEIGHT - KEPT.bottom - 12.0
        ),
        "{panel:?}"
    );
}

/// A bar that shows, hides or moves with a rotation while the drawer is open moves what it holds with it.
#[test]
fn changing_the_bars_moves_an_open_drawer_s_content() {
    let tree = mounted(Side::Start, Direction::Ltr, KEPT, signal(true));
    let before = close(&tree);

    let turned = Insets::new(0.0, 0.0, 20.0, 48.0);
    telar::backend::set_safe_area_insets(turned);
    settled();
    let after = close(&tree);
    let panel = node(&tree, Role::Dialog).rect;
    assert!(
        after.y < before.y && after.x > before.x,
        "up with the bar gone, right with the notch come: {before:?} → {after:?}"
    );
    assert!(inside(after, safe_area(WIDTH, HEIGHT, turned)), "{after:?}");
    assert_eq!(panel.x, 0.0, "the panel still reaches the edge: {panel:?}");
}
