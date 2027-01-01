use std::cell::RefCell;
use std::rc::Rc;

use platform_core::{Delivery, PointerSource};
use reactive_core::IntoReactive;

use super::*;

const RECT: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 100.0,
    height: 100.0,
};

fn press_at(x: f32, y: f32) -> Event {
    Event::PointerPressed {
        x: x as f64,
        y: y as f64,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn move_to(x: f32, y: f32) -> Event {
    Event::PointerMoved {
        x: x as f64,
        y: y as f64,
        source: PointerSource::Mouse,
    }
}

/// Records every position the gesture reported, and what it said armed the stroke at the time.
type Log = Rc<RefCell<Vec<((f32, f32), Option<DragStart>)>>>;

fn logging(threshold: impl IntoReactive<f32>) -> (DragGesture, Log) {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut drag = DragGesture::default();
    drag.set_threshold(threshold.into_source().keep());
    let sink = log.clone();
    drag.set(KeptHandler::from(move |x, y| {
        sink.borrow_mut().push(((x, y), drag_start()))
    }));
    (drag, log)
}

/// The default, which a slider depends on: pressing the track *is* setting the value, so the press itself reports and waiting for movement would make the first click do nothing.
#[test]
fn without_a_threshold_the_press_itself_reports() {
    let (mut drag, log) = logging(0.0);
    assert_eq!(
        drag.press(&press_at(30.0, 40.0), RECT, RECT),
        EventResult::Handled
    );
    assert_eq!(log.borrow().len(), 1, "the press reported straight away");
    assert_eq!(log.borrow()[0].0, (30.0, 40.0));
}

/// And the reading a viewport needs: a stroke that never traveled was a click on whatever sits under it, not a drag of nothing. `end` answering `false` is what leaves the release to the tap gesture.
#[test]
fn a_press_that_never_travels_is_not_a_drag() {
    let (mut drag, log) = logging(4.0);
    drag.press(&press_at(30.0, 40.0), RECT, RECT);
    drag.moved(&move_to(32.0, 41.0), RECT);
    assert!(log.borrow().is_empty(), "two pixels is not a drag");
    assert!(!drag.end(None), "so nothing was dragged to end");
}

/// Crossing the threshold starts the drag *where it crossed*. Reporting the press point retroactively would jump whatever is being dragged by the slop distance the instant it started moving.
#[test]
fn crossing_the_threshold_starts_the_drag_where_it_crossed() {
    let (mut drag, log) = logging(4.0);
    drag.press(&press_at(30.0, 40.0), RECT, RECT);
    drag.moved(&move_to(32.0, 40.0), RECT);
    drag.moved(&move_to(50.0, 40.0), RECT);

    assert_eq!(log.borrow().len(), 1, "only the move that cleared it");
    assert_eq!(log.borrow()[0].0, (50.0, 40.0), "and not back at the press");
    assert!(drag.end(None), "this one really was a drag");
}

/// Mode dispatch, and the reason it is frozen: a hand that lets go of Shift halfway through would turn an orbit into a pan mid-stroke if the gesture asked what is held *now*.
#[test]
fn a_drag_reports_what_armed_it_and_not_what_is_held_now() {
    crate::keyboard::reset();
    crate::keyboard::observe(&Event::ModifiersChanged {
        modifiers: ModifiersState {
            is_shift: true,
            ..Default::default()
        },
    });
    let (mut drag, log) = logging(0.0);
    drag.press(&press_at(10.0, 10.0), RECT, RECT);

    crate::keyboard::observe(&Event::ModifiersChanged {
        modifiers: ModifiersState::default(),
    });
    drag.moved(&move_to(40.0, 10.0), RECT);
    crate::keyboard::reset();

    let entries = log.borrow();
    assert!(
        entries.iter().all(|(_, start)| start
            .is_some_and(|s| s.modifiers.is_shift && s.button == PointerButton::Primary)),
        "every report names the press, including the one after Shift was released: {entries:?}"
    );
    assert_eq!(
        drag_start(),
        None,
        "and nothing leaks out of the callback it was scoped to"
    );
}

/// Escape or another button on one surface says nothing about a stroke on another: that stroke stays live, and the event goes on to the surface it was meant for.
#[test]
fn a_live_drag_is_canceled_only_from_its_own_surface() {
    let canceled = Rc::new(std::cell::Cell::new(false));
    let here = crate::Surface::new();
    let there = crate::Surface::new();
    let mut drag = there.with_entered(|| {
        let (mut drag, _log) = logging(0.0);
        let transaction = reactive_core::Transaction::new(reactive_core::signal(0.0_f32));
        drag.transact(Rc::new(move || transaction.gesture().ok()));
        let seen = canceled.clone();
        drag.set_cancel(KeptHandler::from(move || seen.set(true)));
        drag.press(&press_at(10.0, 10.0), RECT, RECT);
        drag
    });

    here.with_entered(|| {
        assert!(!cancel_live(), "Escape here has no stroke to cancel");
        assert!(!cancel_live_by(&PointerButton::Secondary));
    });
    assert!(!canceled.get());

    there.with_entered(|| {
        assert!(
            cancel_live_by(&PointerButton::Secondary),
            "a second button there does"
        );
        assert!(canceled.get());
        assert!(drag.settle());
    })
}

/// A drag that waits for its threshold starts reporting where it crossed it, so where the press itself landed is what it says armed it — in the box's own coordinates and in the ones the box is laid out in.
#[test]
fn a_drag_says_where_the_press_that_armed_it_landed() {
    let placed = Rect {
        x: 200.0,
        y: 100.0,
        width: 100.0,
        height: 100.0,
    };
    let (mut drag, log) = logging(4.0);
    drag.press(&press_at(230.0, 140.0), placed, placed);
    drag.moved(&move_to(250.0, 140.0), placed);

    let entries = log.borrow();
    assert_eq!(entries.len(), 1);
    let ((x, y), start) = entries[0];
    assert_eq!((x, y), (50.0, 40.0), "reported from where it crossed");
    let start = start.expect("reported inside the drag");
    assert_eq!(
        start.at,
        (30.0, 40.0),
        "the press, in the box's coordinates"
    );
    assert_eq!(
        start.at_surface,
        (230.0, 140.0),
        "and in the coordinates the box is laid out in"
    );
}

fn release_at(x: f32, y: f32) -> Event {
    Event::PointerReleased {
        x: x as f64,
        y: y as f64,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

fn holding() -> (HeldStroke, Rc<RefCell<Vec<StrokeEvent>>>) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = heard.clone();
    let held =
        HoldStroke::of(PointerButton::Primary).hold(move |event| sink.borrow_mut().push(event));
    (held, heard)
}

/// A held stroke hears the pointer whatever box it is over, until the button that holds it lets go, and nothing after.
#[test]
fn a_held_stroke_hears_each_move_and_its_release_then_nothing() {
    let (_held, heard) = holding();
    follow_held(&move_to(10.0, 20.0));
    follow_held(&release_at(30.0, 40.0));
    follow_held(&move_to(50.0, 60.0));
    assert_eq!(
        *heard.borrow(),
        [
            StrokeEvent::Moved((10.0, 20.0)),
            StrokeEvent::Released((30.0, 40.0))
        ]
    );
}

#[test]
fn escape_or_the_window_losing_focus_cancels_a_held_stroke() {
    let (_held, heard) = holding();
    assert!(cancel_live(), "Escape finds the stroke");
    follow_held(&move_to(10.0, 20.0));
    assert_eq!(*heard.borrow(), [StrokeEvent::Canceled]);

    let (_held, heard) = holding();
    follow_held(&Event::FocusChanged { is_focused: false });
    follow_held(&release_at(10.0, 20.0));
    assert_eq!(*heard.borrow(), [StrokeEvent::Canceled]);
}

#[test]
fn a_held_stroke_let_go_of_hears_nothing_more() {
    let (held, heard) = holding();
    drop(held);
    follow_held(&move_to(10.0, 20.0));
    assert!(!cancel_live(), "nothing is left for Escape to cancel");
    assert!(heard.borrow().is_empty());
}

/// A box 200 on a side that scrolls down content 1000 tall, for as long as it is held.
struct TallScroll {
    viewport: reactive_core::RwSignal<Option<crate::ScrollViewport>>,
    content: reactive_core::RwSignal<Option<NodeId>>,
    _built: (crate::LayoutScrollArea, crate::OwnedBuild),
}

impl TallScroll {
    fn offset(&self) -> f32 {
        let viewport = self.viewport.peek().expect("the scroll is built");
        viewport.peek_offset().1
    }
}

fn tall_scroll() -> TallScroll {
    use crate::layout_item::LayoutItem;
    use layout_core::{AvailableSpace, LayoutStyle};
    crate::reset_layout_runtime();
    let ((scroller, viewport, content), built) = crate::OwnedBuild::run(|| {
        let (viewport, content) = (reactive_core::signal(None), reactive_core::signal(None));
        let style = LayoutStyle::new().width(200.0).height(200.0);
        let scroller = crate::LayoutScrollArea::new_with(style, |handed| {
            viewport.set(Some(handed));
            let tall = LayoutStyle::new().width(200.0).height(1000.0);
            let tall = crate::Container::new(tall, vec![])?;
            content.set(Some(tall.layout_node()));
            Ok(crate::box_item(tall))
        });
        (scroller.unwrap(), viewport, content)
    });
    let area = scroller.layout_node();
    let room = AvailableSpace::Definite(200.0);
    crate::compute_layout(area, room, room).unwrap();
    crate::relayout_if_dirty();
    TallScroll {
        viewport,
        content,
        _built: (scroller, built),
    }
}

/// Lets long enough pass for a stroke held at an edge to scroll.
fn wait() {
    reactive_core::advance_clock(std::time::Duration::from_millis(50));
    reactive_core::fire_timers();
}

/// A stroke held at the edge of what scrolls scrolls it for as long as it is there, and hears where the pointer is each time what is under it moved, though the pointer did not.
#[test]
fn a_stroke_held_at_an_edge_scrolls_and_goes_on_hearing_where_it_is() {
    let scroll = tall_scroll();
    let content = scroll.content;
    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = heard.clone();
    let _held = HoldStroke::of(PointerButton::Primary)
        .confined(|(_, y)| (100.0, y))
        .scrolling(ScrollEdge::Inside, move || {
            content.peek().into_iter().collect()
        })
        .hold(move |event| sink.borrow_mut().push(event));
    follow_held(&move_to(20.0, 100.0));
    wait();
    assert_eq!(
        scroll.offset(),
        0.0,
        "nothing scrolls from the middle of it"
    );
    follow_held(&move_to(20.0, 198.0));
    let told = heard.borrow().len();
    wait();
    wait();
    let scrolled = scroll.offset();
    assert!(scrolled > 0.0);
    let since = heard.borrow()[told..].to_vec();
    assert!(!since.is_empty());
    assert!(
        since
            .iter()
            .all(|heard| *heard == StrokeEvent::Moved((100.0, 198.0))),
        "{since:?}"
    );
    follow_held(&release_at(20.0, 198.0));
    wait();
    assert_eq!(
        scroll.offset(),
        scrolled,
        "let go, it stays where it got to"
    );
}

/// What is dragged along a row near the bottom of what scrolls down leaves it where it is.
#[test]
fn a_stroke_kept_along_one_axis_scrolls_nothing_across_it() {
    let scroll = tall_scroll();
    let content = scroll.content;
    let _held = HoldStroke::of(PointerButton::Primary)
        .scrolling(ScrollEdge::Inside, move || {
            content.peek().into_iter().collect()
        })
        .along(Axis::Horizontal)
        .hold(|_| {});
    follow_held(&move_to(20.0, 198.0));
    wait();
    wait();
    assert_eq!(scroll.offset(), 0.0);
}

/// A finger that draws a held stroke scrolls nothing with it, and scrolls again once it is let go of; a wheel turned while a mouse draws one scrolls as ever.
#[test]
fn a_finger_scrolls_nothing_while_the_stroke_it_draws_is_held() {
    let scrolled = || Event::Scrolled {
        delta: platform_core::ScrollDelta::Pixels { x: 0.0, y: 20.0 },
        x: 10.0,
        y: 20.0,
        delivery: Delivery::Direct,
    };
    let reaches_the_tree = || crate::dispatch_overlays(&scrolled()) == EventResult::Ignored;
    let by_finger = Event::PointerPressed {
        x: 10.0,
        y: 20.0,
        button: PointerButton::Primary,
        source: PointerSource::Touch { id: 1 },
        count: None,
    };
    crate::observe_pointer(&by_finger);
    assert!(reaches_the_tree());
    let (held, _) = holding();
    assert!(!reaches_the_tree());
    drop(held);
    assert!(reaches_the_tree());

    crate::observe_pointer(&press_at(10.0, 20.0));
    let (_held, _) = holding();
    assert!(reaches_the_tree());
}

#[test]
fn an_axis_and_a_threshold_that_read_state_are_those_of_the_stroke_as_it_goes() {
    let threshold = reactive_core::signal(4.0f32);
    let axis = reactive_core::signal(DragAxis::Horizontal);
    let (mut drag, log) = logging(threshold);
    drag.lock_to(Rc::new(move || axis.get()));

    drag.press(&press_at(30.0, 40.0), RECT, RECT);
    drag.moved(&move_to(40.0, 50.0), RECT);
    assert_eq!(log.borrow().last().map(|(at, _)| *at), Some((40.0, 40.0)));

    axis.set(DragAxis::Vertical);
    drag.moved(&move_to(44.0, 60.0), RECT);
    assert_eq!(log.borrow().last().map(|(at, _)| *at), Some((30.0, 60.0)));
    drag.end(None);

    threshold.set(50.0);
    let reported = log.borrow().len();
    drag.press(&press_at(30.0, 40.0), RECT, RECT);
    drag.moved(&move_to(40.0, 50.0), RECT);
    assert_eq!(
        log.borrow().len(),
        reported,
        "fifty pixels were not crossed"
    );
}
