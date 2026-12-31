use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::testing::{Scoped, advance_time, drawn_text, play_motion, route, settle_motion};
use telar::{
    AvailableSpace, Children, ComponentList, Delivery, Direction, Event, LayoutStyle,
    PointerButton, PointerSource, Rect, RwSignal, ScrollDelta, Side, compute_layout, new_container,
    relayout_if_dirty, signal, use_theme_tokens,
};

use crate::test_support::{tall_body, text_body};
use crate::{ButtonProps, DrawerProps, button, drawer};

const WINDOW: f32 = 400.0;

/// A drawer titled "Filters" holding `body`, open in a 400 px window and bound to `open`, counting in `closed` each time it closes on its own.
pub(super) fn opened(
    props: DrawerProps,
    body: Children,
    open: RwSignal<bool>,
    closed: Rc<Cell<usize>>,
) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(WINDOW, WINDOW));
    telar::focus::clear();
    telar::testing::reset_keyboard();
    let tree = telar::testing::scoped(|| {
        let drawer = drawer(DrawerProps {
            open: Some(open.into()),
            title: telar::Reactive::constant("Filters".to_string()),
            children: body,
            on_close: Some(telar::Handler::from(move || closed.set(closed.get() + 1))),
            ..props
        })
        .unwrap();
        let root = new_container(
            LayoutStyle::new()
                .flex_column()
                .width(WINDOW)
                .height(WINDOW),
            &[drawer.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(WINDOW),
            AvailableSpace::Definite(WINDOW),
        )
        .unwrap();
        ComponentList::new(telar::WindowRoot::new(drawer))
    });
    relayout_if_dirty();
    settle_motion();
    tree
}

fn side(side: Side) -> DrawerProps {
    DrawerProps::props().title("Layers").side(side).build()
}

/// Where the drawer's title is drawn now, through every transform around it.
pub(super) fn title(tree: &ComponentList) -> Option<Rect> {
    relayout_if_dirty();
    drawn_text(tree, "Filters").map(|drawn| drawn.rect)
}

pub(super) fn at(tree: &ComponentList, text: &str) -> (f32, f32) {
    relayout_if_dirty();
    let rect = drawn_text(tree, text).expect("drawn").rect;
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// How a pointer is driven: a mouse, or a finger, whose moves the platform also reports as a scroll.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Hand {
    Mouse,
    Finger,
}

impl Hand {
    fn source(self) -> PointerSource {
        match self {
            Self::Mouse => PointerSource::Mouse,
            Self::Finger => PointerSource::Touch { id: 0 },
        }
    }
}

/// How fast a stroke goes: each of its moves 80 ms after the last, or 4 ms.
#[derive(Clone, Copy)]
pub(super) enum Pace {
    Slow,
    Quick,
}

impl Pace {
    fn each(self) -> Duration {
        match self {
            Self::Slow => Duration::from_millis(80),
            Self::Quick => Duration::from_millis(4),
        }
    }
}

/// Presses at `from`, moves `by` away in eight even steps at `pace`, and holds the pointer there, still pressed.
pub(super) fn hold(
    tree: &mut ComponentList,
    hand: Hand,
    from: (f32, f32),
    by: (f32, f32),
    pace: Pace,
) {
    let send = |tree: &mut ComponentList, event: Event| {
        route(tree, &event);
        relayout_if_dirty();
        let _ = tree.commands();
    };
    if hand == Hand::Mouse {
        send(
            tree,
            Event::PointerMoved {
                x: from.0.into(),
                y: from.1.into(),
                source: hand.source(),
            },
        );
    }
    send(
        tree,
        Event::PointerPressed {
            x: from.0.into(),
            y: from.1.into(),
            button: PointerButton::Primary,
            source: hand.source(),
            count: None,
        },
    );
    const STEPS: u32 = 8;
    let step = (by.0 / STEPS as f32, by.1 / STEPS as f32);
    for n in 1..=STEPS {
        advance_time(pace.each());
        let (x, y) = (from.0 + step.0 * n as f32, from.1 + step.1 * n as f32);
        if hand == Hand::Finger {
            send(
                tree,
                Event::Scrolled {
                    delta: ScrollDelta::Pixels {
                        x: step.0,
                        y: step.1,
                    },
                    x: x.into(),
                    y: y.into(),
                    delivery: Delivery::Direct,
                },
            );
        }
        send(
            tree,
            Event::PointerMoved {
                x: x.into(),
                y: y.into(),
                source: hand.source(),
            },
        );
    }
}

pub(super) fn let_go(tree: &mut ComponentList, hand: Hand, at: (f32, f32)) {
    route(
        tree,
        &Event::PointerReleased {
            x: at.0.into(),
            y: at.1.into(),
            button: PointerButton::Primary,
            source: hand.source(),
            delivery: Delivery::Direct,
        },
    );
    relayout_if_dirty();
    let _ = tree.commands();
}

/// A whole stroke: [`hold`], then let go where it got to.
pub(super) fn swipe(
    tree: &mut ComponentList,
    hand: Hand,
    from: (f32, f32),
    by: (f32, f32),
    pace: Pace,
) {
    hold(tree, hand, from, by, pace);
    let_go(tree, hand, (from.0 + by.0, from.1 + by.1));
}

/// The way toward the edge a drawer on `side` of a surface reading `direction` is pinned to, as a unit step.
fn toward(side: Side, direction: Direction) -> (f32, f32) {
    match (side, direction) {
        (Side::Above, _) => (0.0, -1.0),
        (Side::Below, _) => (0.0, 1.0),
        (Side::Start, Direction::Ltr) | (Side::End, Direction::Rtl) => (-1.0, 0.0),
        (Side::Start | Side::End, _) => (1.0, 0.0),
    }
}

fn scaled(way: (f32, f32), by: f32) -> (f32, f32) {
    (way.0 * by, way.1 * by)
}

fn panel_extent(tree: &ComponentList, side: Side) -> f32 {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let panel = nodes
        .iter()
        .find(|node| node.role == telar::Role::Dialog)
        .expect("open");
    match side {
        Side::Above | Side::Below => panel.rect.height,
        Side::Start | Side::End => panel.rect.width,
    }
}

#[test]
fn a_swipe_toward_the_edge_past_the_share_puts_the_drawer_away_on_every_edge() {
    for (pinned, direction) in [
        (Side::Start, Direction::Ltr),
        (Side::End, Direction::Ltr),
        (Side::End, Direction::Rtl),
        (Side::Above, Direction::Ltr),
        (Side::Below, Direction::Ltr),
    ] {
        telar::set_direction(direction);
        let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
        let mut tree = opened(
            side(pinned),
            text_body("Drawer body"),
            open,
            Rc::clone(&closed),
        );
        let extent = panel_extent(&tree, pinned);
        let share = use_theme_tokens().motion_swipe_share();
        let by = scaled(toward(pinned, direction), extent * (share + 0.2));
        let from = at(&tree, "Filters");
        swipe(&mut tree, Hand::Mouse, from, by, Pace::Slow);
        telar::set_direction(Direction::Ltr);
        assert!(!open.get(), "{pinned:?} {direction:?} is put away");
        assert_eq!(closed.get(), 1, "and says so");
        settle_motion();
        assert_eq!(title(&tree), None, "gone once its exit has played");
    }
}

#[test]
fn the_panel_follows_the_pointer_and_a_short_slow_swipe_springs_back() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(
        side(Side::End),
        text_body("Drawer body"),
        open,
        Rc::clone(&closed),
    );
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    hold(&mut tree, Hand::Mouse, from, (60.0, 0.0), Pace::Slow);
    let held = title(&tree).unwrap();
    assert!(
        held.x > rest.x + 50.0 && held.x <= rest.x + 60.0,
        "with the pointer, short of the slop it took to start: {held:?} against {rest:?}"
    );
    let_go(&mut tree, Hand::Mouse, (from.0 + 60.0, from.1));
    assert!(open.get(), "still open");
    play_motion(use_theme_tokens().motion_long() / 2);
    let returning = title(&tree).unwrap();
    assert!(
        returning.x > rest.x && returning.x < held.x,
        "on its way back: {returning:?}"
    );
    settle_motion();
    assert_eq!(title(&tree), Some(rest), "back where it rests");
    assert_eq!(closed.get(), 0);
}

/// Escape while the panel is held is the swipe's: the drawer goes back where it rests, and only the next one closes it.
#[test]
fn a_swipe_given_up_leaves_the_drawer_open_where_it_rested() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(
        side(Side::End),
        text_body("Drawer body"),
        open,
        Rc::clone(&closed),
    );
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    hold(&mut tree, Hand::Mouse, from, (200.0, 0.0), Pace::Slow);
    telar::testing::route(&mut tree, &telar::testing::named(telar::NamedKey::Escape));
    settle_motion();
    assert_eq!(title(&tree), Some(rest));
    let_go(&mut tree, Hand::Mouse, (from.0 + 200.0, from.1));
    settle_motion();
    assert_eq!((open.get(), closed.get()), (true, 0));
    assert_eq!(title(&tree), Some(rest));

    telar::testing::route(&mut tree, &telar::testing::named(telar::NamedKey::Escape));
    assert!(!open.get());
}

#[test]
fn a_quick_flick_toward_the_edge_puts_it_away_however_short() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::Start), text_body("Drawer body"), open, closed);
    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (-40.0, 0.0), Pace::Quick);
    assert!(!open.get());
}

#[test]
fn a_swipe_away_from_the_edge_leaves_the_panel_at_its_place() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::Below), text_body("Drawer body"), open, closed);
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    hold(&mut tree, Hand::Mouse, from, (0.0, -80.0), Pace::Slow);
    assert_eq!(
        title(&tree),
        Some(rest),
        "no further from its edge than it rests"
    );
    let_go(&mut tree, Hand::Mouse, (from.0, from.1 - 80.0));
    assert!(open.get());
}

#[test]
fn a_stroke_across_the_panel_s_way_leaves_it() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::Below), text_body("Drawer body"), open, closed);
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    hold(&mut tree, Hand::Mouse, from, (120.0, 30.0), Pace::Slow);
    assert_eq!(title(&tree), Some(rest));
    let_go(&mut tree, Hand::Mouse, (from.0 + 120.0, from.1 + 30.0));
    assert!(open.get());
}

#[test]
fn a_finger_swipes_it_away_as_the_mouse_does() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::Below), text_body("Drawer body"), open, closed);
    let extent = panel_extent(&tree, Side::Below);
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    hold(
        &mut tree,
        Hand::Finger,
        from,
        (0.0, extent / 4.0),
        Pace::Slow,
    );
    assert!(title(&tree).unwrap().y > rest.y, "with the finger");
    let_go(&mut tree, Hand::Finger, (from.0, from.1 + extent / 4.0));
    assert!(open.get(), "a short swipe springs back");
    settle_motion();
    swipe(
        &mut tree,
        Hand::Finger,
        from,
        (0.0, extent * 0.8),
        Pace::Slow,
    );
    assert!(!open.get(), "a long one puts it away");
}

/// The exit goes on from where the swipe let the panel go, out over its edge, and never back toward where it rested.
#[test]
fn the_exit_plays_on_from_where_the_swipe_left_the_panel() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::End), text_body("Drawer body"), open, closed);
    let extent = panel_extent(&tree, Side::End);
    let from = at(&tree, "Filters");
    hold(
        &mut tree,
        Hand::Mouse,
        from,
        (extent * 0.7, 0.0),
        Pace::Slow,
    );
    let left = title(&tree).unwrap();
    let_go(&mut tree, Hand::Mouse, (from.0 + extent * 0.7, from.1));
    assert!(!open.get());
    assert_eq!(title(&tree), Some(left), "no jump as it is let go");
    play_motion(use_theme_tokens().motion_long() / 2);
    let leaving = title(&tree).unwrap();
    assert!(leaving.x > left.x, "on out: {leaving:?} against {left:?}");
}

/// Scrolls `tree`'s content down by `by` px with the wheel at `at`.
pub(super) fn wheel(tree: &mut ComponentList, at: (f32, f32), by: f32) {
    route(
        tree,
        &Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -by },
            x: at.0.into(),
            y: at.1.into(),
            delivery: Delivery::Direct,
        },
    );
    relayout_if_dirty();
    settle_motion();
}

#[test]
fn a_stroke_on_scrolled_content_scrolls_it_and_leaves_the_panel() {
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::Below), tall_body(40), open, closed);
    let rest = title(&tree).unwrap();
    let line = at(&tree, "Line 3");
    wheel(&mut tree, line, 100.0);
    let scrolled = at(&tree, "Line 8");

    hold(&mut tree, Hand::Mouse, scrolled, (0.0, 60.0), Pace::Slow);
    assert_eq!(
        title(&tree),
        Some(rest),
        "a mouse stroke into a scroll that can still go that way is the scroll's"
    );
    let_go(&mut tree, Hand::Mouse, (scrolled.0, scrolled.1 + 60.0));

    swipe(&mut tree, Hand::Finger, scrolled, (0.0, 60.0), Pace::Slow);
    settle_motion();
    assert!(open.get(), "the panel stays");
    assert_eq!(title(&tree), Some(rest), "where it rests");
    assert!(
        at(&tree, "Line 8").1 > scrolled.1 + 40.0,
        "the content went down with the finger"
    );

    wheel(&mut tree, line, -1_000.0);
    let line = at(&tree, "Line 3");
    hold(&mut tree, Hand::Finger, line, (0.0, 60.0), Pace::Slow);
    assert!(
        title(&tree).unwrap().y > rest.y + 40.0,
        "at the top of its scroll, the content lets the panel go down"
    );
}

#[test]
fn a_slider_inside_the_panel_keeps_its_own_drag() {
    let level = signal(0.5_f32);
    let body = Children::one(move || {
        crate::slider(
            crate::SliderProps::props()
                .value(level)
                .label("Opacity")
                .build(),
        )
    });
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::End), body, open, closed);
    let rest = title(&tree).unwrap();
    let thumb = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Slider)
        .expect("a slider")
        .rect;
    let from = (thumb.x + thumb.width / 2.0, thumb.y + thumb.height / 2.0);
    swipe(&mut tree, Hand::Mouse, from, (80.0, 0.0), Pace::Slow);
    settle_motion();
    assert!(level.get() > 0.5, "the slider moved: {}", level.get());
    assert!(open.get());
    assert_eq!(title(&tree), Some(rest), "and the panel did not");
}

#[test]
fn a_stroke_from_a_button_moves_the_panel_and_presses_nothing() {
    let pressed = Rc::new(Cell::new(0));
    let body = {
        let pressed = Rc::clone(&pressed);
        Children::one(move || {
            let pressed = Rc::clone(&pressed);
            button(
                ButtonProps::props()
                    .label("Apply")
                    .on_press(move |_| pressed.set(pressed.get() + 1))
                    .build(),
            )
        })
    };
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::Below), body, open, closed);
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Apply");
    hold(&mut tree, Hand::Mouse, from, (0.0, 30.0), Pace::Slow);
    assert!(title(&tree).unwrap().y > rest.y, "the panel moves");
    let_go(&mut tree, Hand::Mouse, (from.0, from.1 + 30.0));
    assert_eq!(pressed.get(), 0, "a drag is no press");
}

#[test]
fn with_reduced_motion_a_swipe_let_go_short_is_back_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let (open, closed) = (signal(true), Rc::new(Cell::new(0)));
    let mut tree = opened(side(Side::End), text_body("Drawer body"), open, closed);
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (40.0, 0.0), Pace::Slow);
    let back = title(&tree);
    telar::set_reduced_motion_override(None);
    assert_eq!(back, Some(rest));
}
