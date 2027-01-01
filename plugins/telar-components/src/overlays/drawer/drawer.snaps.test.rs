use std::cell::Cell;
use std::rc::Rc;

use telar::focus::AccessAction;
use telar::testing::{drawn_text, named, play_motion, press, release, route, settle_motion};
use telar::{
    AccessNode, Axis, Children, ComponentList, NamedKey, Role, RwSignal, Side, relayout_if_dirty,
    signal, use_theme_tokens,
};

use super::drawer_swipe_test::{Hand, Pace, at, hold, let_go, opened, swipe, title, wheel};
use crate::test_support::{tall_body, text_body};
use crate::{DrawerProps, DrawerSnap, drawer};

const QUARTER: DrawerSnap = DrawerSnap::Fraction(0.25);
const THREE_QUARTERS: DrawerSnap = DrawerSnap::Fraction(0.75);

/// An open drawer below a 400 px window, resting at `snaps` with a handle, bound to `open`.
fn below(snaps: Vec<DrawerSnap>, open: RwSignal<bool>) -> telar::testing::Scoped<ComponentList> {
    on_side(Side::Below, snaps, open)
}

fn on_side(
    side: Side,
    snaps: Vec<DrawerSnap>,
    open: RwSignal<bool>,
) -> telar::testing::Scoped<ComponentList> {
    opened(
        DrawerProps::props()
            .title("Layers")
            .side(side)
            .snaps(snaps)
            .handle(true)
            .build(),
        text_body("Drawer body"),
        open,
        Rc::new(Cell::new(0)),
    )
}

/// The handle as a reader finds it.
fn handle(tree: &ComponentList) -> AccessNode {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Splitter)
        .expect("the drawer has a handle")
}

/// How much of the window the drawer covers, as its handle reads it out of 100.
fn covers(tree: &ComponentList) -> f64 {
    handle(tree)
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .expect("the handle holds a value")
        .now()
}

fn key(tree: &mut ComponentList, key: NamedKey) {
    route(tree, &named(key));
    relayout_if_dirty();
    let _ = tree.commands();
}

/// Tabs onto the handle, the first control a drawer below holds.
fn onto_handle(tree: &mut ComponentList) {
    key(tree, NamedKey::Tab);
    assert!(handle(tree).focused, "the handle holds the keyboard");
}

#[test]
fn a_drawer_opens_at_its_first_snap_point() {
    let tree = below(vec![QUARTER, THREE_QUARTERS], signal(true));
    assert_eq!(covers(&tree), 25.0);
    let low = title(&tree).unwrap();
    drop(tree);

    let tree = below(vec![THREE_QUARTERS, QUARTER], signal(true));
    assert_eq!(covers(&tree), 75.0);
    assert_eq!(
        low.y - title(&tree).unwrap().y,
        200.0,
        "half the window further up"
    );
}

#[test]
fn a_slow_swipe_settles_at_the_nearest_snap_point() {
    let mut tree = below(vec![QUARTER, THREE_QUARTERS], signal(true));
    let low = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, -150.0), Pace::Slow);
    settle_motion();
    assert_eq!(covers(&tree), 75.0, "nearer the upper point");
    assert_eq!(title(&tree).unwrap().y, low.y - 200.0);

    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, 60.0), Pace::Slow);
    settle_motion();
    assert_eq!(covers(&tree), 75.0, "still nearer the upper point");
    swipe(&mut tree, Hand::Mouse, from, (0.0, 140.0), Pace::Slow);
    settle_motion();
    assert_eq!(covers(&tree), 25.0, "nearer the lower one");
    assert_eq!(title(&tree), Some(low));
}

#[test]
fn a_quick_flick_carries_the_panel_on_to_the_next_point_the_way_it_went() {
    let open = signal(true);
    let mut tree = below(vec![QUARTER, THREE_QUARTERS], open);
    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, -24.0), Pace::Quick);
    settle_motion();
    assert_eq!(covers(&tree), 75.0, "up to the next");

    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, 24.0), Pace::Quick);
    settle_motion();
    assert_eq!(covers(&tree), 25.0, "down to the next, not away");
    assert!(open.get());

    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, 24.0), Pace::Quick);
    assert!(!open.get(), "down from the lowest, away");
}

#[test]
fn a_slow_swipe_past_the_lowest_point_by_the_share_puts_the_drawer_away() {
    let open = signal(true);
    let mut tree = below(vec![THREE_QUARTERS, QUARTER], open);
    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, 230.0), Pace::Slow);
    settle_motion();
    assert!(
        open.get(),
        "30 px past the lowest point is short of the share"
    );
    assert_eq!(covers(&tree), 25.0);

    let shown = 100.0;
    let past = shown * use_theme_tokens().motion_swipe_share() + 20.0;
    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, past), Pace::Slow);
    assert!(!open.get());
}

#[test]
fn the_arrows_on_the_handle_step_between_the_snap_points() {
    let open = signal(true);
    let mut tree = below(vec![QUARTER, THREE_QUARTERS], open);
    onto_handle(&mut tree);
    let low = title(&tree).unwrap();

    key(&mut tree, NamedKey::ArrowUp);
    play_motion(use_theme_tokens().motion_long() / 2);
    let rising = title(&tree).unwrap();
    assert!(
        rising.y < low.y && rising.y > low.y - 200.0,
        "settling over the theme's pace: {rising:?}"
    );
    settle_motion();
    assert_eq!(covers(&tree), 75.0);
    key(&mut tree, NamedKey::ArrowUp);
    assert_eq!(covers(&tree), 75.0, "the top point is as far as it goes");

    key(&mut tree, NamedKey::ArrowDown);
    settle_motion();
    assert_eq!(covers(&tree), 25.0);
    key(&mut tree, NamedKey::ArrowDown);
    settle_motion();
    assert_eq!(covers(&tree), 25.0);
    assert!(open.get(), "an arrow never puts it away");

    key(&mut tree, NamedKey::End);
    settle_motion();
    assert_eq!(covers(&tree), 75.0);
    key(&mut tree, NamedKey::Home);
    settle_motion();
    assert_eq!(covers(&tree), 25.0);
    assert!(handle(&tree).focused, "the keyboard stays on the handle");
}

#[test]
fn above_the_arrow_pointing_down_shows_more() {
    let mut tree = on_side(Side::Above, vec![QUARTER, THREE_QUARTERS], signal(true));
    let read: Vec<Role> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .map(|node| node.role)
        .filter(|role| matches!(role, Role::Splitter | Role::Button))
        .collect();
    assert_eq!(
        read,
        [Role::Button, Role::Splitter],
        "a handle at the bottom is read after the close button"
    );
    key(&mut tree, NamedKey::Tab);
    key(&mut tree, NamedKey::Tab);
    assert!(handle(&tree).focused, "and reached after it");
    key(&mut tree, NamedKey::ArrowDown);
    settle_motion();
    assert_eq!(covers(&tree), 75.0);
    key(&mut tree, NamedKey::ArrowUp);
    settle_motion();
    assert_eq!(covers(&tree), 25.0);
}

#[test]
fn a_reader_s_increment_and_decrement_step_the_handle() {
    let tree = below(vec![QUARTER, THREE_QUARTERS], signal(true));
    let node = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Splitter)
        .expect("a splitter")
        .id;
    assert!(telar::focus::perform(node, AccessAction::Increment));
    settle_motion();
    assert_eq!(covers(&tree), 75.0);
    assert!(!telar::focus::perform(node, AccessAction::Increment));
    assert!(telar::focus::perform(node, AccessAction::Decrement));
    settle_motion();
    assert_eq!(covers(&tree), 25.0);
}

#[test]
fn with_reduced_motion_a_step_lands_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let mut tree = below(vec![QUARTER, THREE_QUARTERS], signal(true));
    onto_handle(&mut tree);
    let low = title(&tree).unwrap();
    key(&mut tree, NamedKey::ArrowUp);
    let landed = title(&tree).unwrap();
    telar::set_reduced_motion_override(None);
    assert_eq!(landed.y, low.y - 200.0);
}

#[test]
fn the_whole_panel_is_a_snap_point_of_its_own() {
    let mut tree = below(
        vec![DrawerSnap::Fraction(0.05), DrawerSnap::Content],
        signal(true),
    );
    assert_eq!(covers(&tree), 5.0);
    onto_handle(&mut tree);
    key(&mut tree, NamedKey::End);
    settle_motion();
    let whole = covers(&tree);
    assert!(
        whole > 5.0 && whole < 84.0,
        "as tall as what it holds: {whole}"
    );
}

#[test]
fn a_snap_point_showing_none_of_the_window_or_more_than_all_of_it_is_an_error() {
    crate::test_support::fresh_layout_runtime();
    for share in [0.0, -0.5, 1.5, f32::NAN] {
        let built = drawer(
            DrawerProps::props()
                .title("Layers")
                .open(signal(true))
                .snaps(vec![QUARTER, DrawerSnap::Fraction(share)])
                .build(),
        );
        assert!(built.is_err(), "{share}");
    }
}

#[test]
fn a_reader_hears_the_handle_as_a_named_splitter_inside_the_drawer() {
    let tree = below(vec![QUARTER, THREE_QUARTERS], signal(true));
    let nodes = telar::inspect::snapshot(&tree.commands());
    let (at, splitter) = nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.role == Role::Splitter)
        .expect("a splitter");
    assert_eq!(splitter.name, "Resize");
    assert_eq!(splitter.orientation, Some(Axis::Horizontal));
    let mut up = nodes[at].parent;
    while let Some(parent) = up.filter(|&parent| nodes[parent].role != Role::Dialog) {
        up = nodes[parent].parent;
    }
    let dialog = up.map(|dialog| nodes[dialog].name.clone());
    assert_eq!(dialog.as_deref(), Some("Filters"), "inside the drawer");
    drop(tree);

    let tree = opened(
        DrawerProps::props()
            .title("Layers")
            .side(Side::Start)
            .handle(true)
            .handle_label("Resize filters")
            .build(),
        text_body("Drawer body"),
        signal(true),
        Rc::new(Cell::new(0)),
    );
    let splitter = handle(&tree);
    assert_eq!(splitter.name, "Resize filters");
    assert_eq!(splitter.orientation, Some(Axis::Vertical));
}

#[test]
fn escape_on_the_handle_puts_the_drawer_away() {
    let open = signal(true);
    let mut tree = below(vec![QUARTER, THREE_QUARTERS], open);
    onto_handle(&mut tree);
    key(&mut tree, NamedKey::Escape);
    assert!(!open.get());
}

#[test]
fn a_drag_on_the_handle_moves_the_panel() {
    let open = signal(true);
    let mut tree = below(Vec::new(), open);
    let rest = title(&tree).unwrap();
    let grip = handle(&tree).rect;
    let from = (grip.x + grip.width / 2.0, grip.y + grip.height / 2.0);
    hold(&mut tree, Hand::Finger, from, (0.0, 30.0), Pace::Slow);
    assert!(title(&tree).unwrap().y > rest.y + 20.0, "with the finger");
    let_go(&mut tree, Hand::Finger, (from.0, from.1 + 30.0));
    settle_motion();
    assert_eq!(title(&tree), Some(rest));
}

/// A drawer below a 400 px window holding 40 lines and an "Apply" footer, resting at half the window or most of it, with a handle, counting each press of Apply in `applied`.
fn with_footer(
    open: RwSignal<bool>,
    applied: Rc<Cell<usize>>,
) -> telar::testing::Scoped<ComponentList> {
    let footer = Children::one(move || {
        let applied = Rc::clone(&applied);
        crate::button(
            crate::ButtonProps::props()
                .label("Apply")
                .on_press(move |_| applied.set(applied.get() + 1))
                .build(),
        )
    });
    opened(
        DrawerProps::props()
            .title("Layers")
            .side(Side::Below)
            .snaps(vec![DrawerSnap::Fraction(0.5), DrawerSnap::Fraction(0.8)])
            .handle(true)
            .footer(footer)
            .build(),
        tall_body(40),
        open,
        Rc::new(Cell::new(0)),
    )
}

fn apply(tree: &ComponentList) -> telar::Rect {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Apply")
        .expect("the footer's button")
        .rect
}

/// Resting at a place showing less than the whole panel, the panel is laid out that large: its footer is in the window and pressed like any button, and its body scrolls to its last line.
fn the_footer_and_the_end_of_the_body_are_within_reach(
    tree: &mut ComponentList,
    applied: &Cell<usize>,
) {
    let footer = apply(tree);
    assert!(
        footer.y + footer.height <= WINDOW,
        "the footer is in the window: {footer:?}"
    );
    let pressed = applied.get();
    let (x, y) = (
        footer.x + footer.width / 2.0,
        footer.y + footer.height / 2.0,
    );
    route(tree, &press(x, y));
    route(tree, &release(x, y));
    relayout_if_dirty();
    assert_eq!(applied.get(), pressed + 1, "and pressed");

    let heading = title(tree).unwrap();
    let body = (WINDOW / 2.0, (heading.y + heading.height + footer.y) / 2.0);
    wheel(tree, body, 5_000.0);
    let last = drawn_text(tree, "Line 39").expect("drawn").rect;
    assert!(
        last.y > heading.y && last.y + last.height <= footer.y,
        "the body scrolls to its last line, between the title and the footer: {last:?} {footer:?}"
    );
}

const WINDOW: f32 = 400.0;

#[test]
fn resting_at_a_lower_snap_point_the_footer_and_the_end_of_the_body_are_within_reach() {
    let applied = Rc::new(Cell::new(0));
    let mut tree = with_footer(signal(true), Rc::clone(&applied));
    assert_eq!(covers(&tree), 50.0);
    the_footer_and_the_end_of_the_body_are_within_reach(&mut tree, &applied);

    onto_handle(&mut tree);
    key(&mut tree, NamedKey::ArrowUp);
    settle_motion();
    assert_eq!(covers(&tree), 80.0);
    key(&mut tree, NamedKey::ArrowDown);
    settle_motion();
    assert_eq!(covers(&tree), 50.0);
    the_footer_and_the_end_of_the_body_are_within_reach(&mut tree, &applied);
}

/// The panel is laid out anew as a stroke takes hold of it and as a settle ends; neither moves what is drawn.
#[test]
fn the_panel_is_laid_out_anew_without_a_jump() {
    let mut tree = below(vec![QUARTER, THREE_QUARTERS], signal(true));
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    hold(&mut tree, Hand::Mouse, from, (0.0, -12.0), Pace::Slow);
    let held = title(&tree).unwrap();
    assert!(
        held.y < rest.y && held.y >= rest.y - 12.0,
        "up with the pointer and no further: {held:?} against {rest:?}"
    );
    let_go(&mut tree, Hand::Mouse, (from.0, from.1 - 12.0));

    let long = use_theme_tokens().motion_long();
    play_motion(long - long / 20);
    let nearly = title(&tree).unwrap();
    settle_motion();
    let landed = title(&tree).unwrap();
    assert_eq!(landed, rest, "back where it rests");
    assert!(
        (landed.y - nearly.y).abs() < 2.0,
        "the last frame of the settle is where the new layout draws it: {nearly:?} {landed:?}"
    );
}

/// Resting too short for its title and its footer, a panel with a taller place to rest at is still moved there by a stroke on its title rather than scrolled under it.
#[test]
fn a_stroke_on_the_title_of_a_panel_resting_short_shows_more_of_it() {
    let footer =
        Children::one(|| crate::button(crate::ButtonProps::props().label("Apply").build()));
    let mut tree = opened(
        DrawerProps::props()
            .title("Layers")
            .side(Side::Below)
            .snaps(vec![DrawerSnap::Fraction(0.2), THREE_QUARTERS])
            .handle(true)
            .footer(footer)
            .build(),
        tall_body(40),
        signal(true),
        Rc::new(Cell::new(0)),
    );
    assert_eq!(covers(&tree), 20.0);
    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Finger, from, (0.0, -200.0), Pace::Slow);
    settle_motion();
    assert_eq!(covers(&tree), 75.0);
}
