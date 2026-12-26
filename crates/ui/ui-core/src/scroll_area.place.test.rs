use std::sync::Arc;

use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Event, PointerButton, PointerSource};
use reactive_core::{RwSignal, signal};
use ui_tree::RenderNode;

use super::*;
use crate::canvas::Canvas;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_layout_style};
use crate::input_region::visible_rect;
use crate::layout_item::box_item;
use crate::page_anchor::PageAnchor;
use crate::reactive_list::ReactiveList;
use crate::scroll_place::OpenAt;

const VIEW: f32 = 200.0;
const ROW: f32 = 50.0;

/// A transcript: rows keyed by number, each [`ROW`] tall unless given a height of its own, each the anchor `row-<n>`.
struct Transcript {
    rows: RwSignal<Vec<(u32, f32)>>,
    viewport: ScrollViewport,
    tree: ui_tree::ComponentList,
}

fn rows(keys: std::ops::Range<u32>) -> Vec<(u32, f32)> {
    keys.map(|key| (key, ROW)).collect()
}

fn transcript(
    initial: Vec<(u32, f32)>,
    shape: impl FnOnce(LayoutScrollArea) -> LayoutScrollArea,
) -> Transcript {
    let rows = signal(initial);
    let mut handed = None;
    let area =
        LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW).height(VIEW), |viewport| {
            handed = Some(viewport);
            Ok(box_item(column(rows)?))
        })
        .unwrap();
    mount(
        shape(area),
        rows,
        handed.expect("the scroll built its content"),
    )
}

fn column(rows: RwSignal<Vec<(u32, f32)>>) -> Result<ReactiveList, LayoutError> {
    ReactiveList::new(
        LayoutStyle::column(),
        move || rows.get(),
        |(key, height): &(u32, f32)| (*key, height.to_bits()),
        |row| {
            let (key, height) = row.peek();
            let row = Canvas::new(LayoutStyle::new().height(height).shrink(0.0), |_| {
                RenderNode::Empty
            })?;
            Ok(box_item(row.page_anchor(move || format!("row-{key}"))))
        },
    )
}

fn mount(
    area: LayoutScrollArea,
    rows: RwSignal<Vec<(u32, f32)>>,
    viewport: ScrollViewport,
) -> Transcript {
    let node = area.layout_node();
    compute_layout(
        node,
        AvailableSpace::Definite(VIEW),
        AvailableSpace::Definite(VIEW),
    )
    .unwrap();
    relayout_if_dirty();
    Transcript {
        rows,
        viewport,
        tree: ui_tree::ComponentList::new(area),
    }
}

fn fresh() {
    reset_layout_runtime();
    focus::clear();
}

impl Transcript {
    /// The rows shown, by name, top to bottom.
    fn shown(&self) -> Vec<String> {
        self.viewport
            .page_anchors_in_view()
            .iter()
            .map(|name| name.to_string())
            .collect()
    }

    fn first_shown(&self) -> String {
        self.shown().first().cloned().expect("a row is shown")
    }

    fn last_shown(&self) -> String {
        self.shown().last().cloned().expect("a row is shown")
    }

    /// Where the top of the row `row-<key>` is in the view.
    fn top_of(&self, key: u32) -> f32 {
        let name = format!("row-{key}");
        let node = crate::anchor_line::place_in(&self.viewport, &name).expect("the row is a place");
        visible_rect(node).expect("laid out").y - self.viewport.rect().peek().y
    }

    fn settle(&self) {
        relayout_if_dirty();
        relayout_if_dirty();
    }

    fn append(&self, keys: std::ops::Range<u32>) {
        self.rows.update(|all| all.extend(rows(keys)));
        self.settle();
    }

    fn prepend(&self, keys: std::ops::Range<u32>) {
        self.rows.update(|all| {
            let mut fresh = rows(keys);
            fresh.append(all);
            *all = fresh;
        });
        self.settle();
    }

    fn resize(&self, key: u32, height: f32) {
        self.rows.update(|all| {
            if let Some(row) = all.iter_mut().find(|(at, _)| *at == key) {
                row.1 = height;
            }
        });
        self.settle();
    }

    /// The wheel turned `by` px toward the end, or back toward the start when negative.
    fn wheel(&mut self, by: f32) {
        self.tree.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -by },
            x: 100.0,
            y: 100.0,
            delivery: Delivery::Direct,
        });
        self.settle();
    }

    fn press(&mut self) {
        self.tree.on_event(&Event::PointerPressed {
            x: 60.0,
            y: 100.0,
            button: PointerButton::Primary,
            source: PointerSource::Touch { id: 1 },
            count: None,
        });
    }

    fn release(&mut self) {
        self.tree.on_event(&Event::PointerReleased {
            x: 60.0,
            y: 100.0,
            button: PointerButton::Primary,
            source: PointerSource::Touch { id: 1 },
            delivery: Delivery::Direct,
        });
        self.settle();
    }
}

fn named(key: u32) -> String {
    format!("row-{key}")
}

#[test]
fn a_transcript_opened_at_its_end_keeps_its_latest_row_in_view_as_rows_arrive() {
    fresh();
    let log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::End)
    });
    assert_eq!(log.last_shown(), named(9), "it opens at the end");
    assert!(log.viewport.following());
    log.append(10..12);
    assert_eq!(
        log.last_shown(),
        named(11),
        "the rows that arrived are in view"
    );
    assert_eq!(
        log.top_of(11) + ROW,
        VIEW,
        "the latest row ends at the bottom edge"
    );
    assert!(log.viewport.following());
}

#[test]
fn a_transcript_that_starts_empty_follows_its_rows_past_the_bottom_edge() {
    fresh();
    let log = transcript(Vec::new(), |area| area.follow_end(|| true));
    assert!(
        log.viewport.following(),
        "with nothing to scroll, the start is the end"
    );
    log.append(0..3);
    log.append(3..9);
    assert_eq!(log.last_shown(), named(8));
    assert_eq!(log.top_of(8) + ROW, VIEW);
}

#[test]
fn the_wheel_back_lets_go_and_rows_arriving_leave_the_view_where_the_reader_put_it() {
    fresh();
    let mut log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::End)
    });
    log.wheel(-120.0);
    assert!(
        !log.viewport.following(),
        "the reader moved away from the end"
    );
    let shown = log.shown();
    log.append(10..13);
    assert_eq!(
        log.shown(),
        shown,
        "what the reader was reading stays in view"
    );
    assert!(!log.viewport.following());
}

#[test]
fn reaching_the_end_again_takes_following_up_again() {
    fresh();
    let mut log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::End)
    });
    log.wheel(-120.0);
    log.append(10..12);
    log.wheel(10_000.0);
    assert!(
        log.viewport.following(),
        "the wheel brought the view back to the end"
    );
    log.append(12..14);
    assert_eq!(log.last_shown(), named(13));
}

#[test]
fn a_jump_asked_for_lets_go_and_a_scroll_to_the_end_takes_it_up() {
    fresh();
    let log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::End)
    });
    log.viewport.scroll_to(0.0, 0.0);
    log.settle();
    assert!(!log.viewport.following());
    log.append(10..12);
    assert_eq!(log.first_shown(), named(0), "the jump to the start holds");
    log.viewport.scroll_to_end();
    log.settle();
    assert!(log.viewport.following());
    assert_eq!(log.last_shown(), named(11));
    log.append(12..13);
    assert_eq!(log.last_shown(), named(12));
}

#[test]
fn a_hand_on_the_view_holds_it_and_letting_go_at_the_end_catches_up() {
    fresh();
    let mut log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::End)
    });
    log.press();
    let shown = log.shown();
    log.append(10..12);
    assert_eq!(
        log.shown(),
        shown,
        "the rows under the finger stay under it"
    );
    log.release();
    assert!(log.viewport.following());
    assert_eq!(
        log.last_shown(),
        named(11),
        "let go at the end, the view catches up"
    );
}

#[test]
fn following_is_bound_both_ways() {
    fresh();
    let live = signal(false);
    let mut log = transcript(rows(0..10), |area| area.follow_end(|| true).following(live));
    assert!(
        !live.get(),
        "opened at the start of rows that overflow, it is not at the end"
    );
    live.set(true);
    log.settle();
    assert_eq!(
        log.last_shown(),
        named(9),
        "writing `true` takes the view to the end"
    );
    assert!(live.get());
    log.wheel(-60.0);
    assert!(!live.get(), "and the wheel writes that it let go");
    log.wheel(60.0);
    assert!(live.get());
    live.set(false);
    log.append(10..11);
    assert_eq!(
        log.last_shown(),
        named(9),
        "writing `false` lets go where the view is"
    );
}

#[test]
fn a_view_that_shrinks_while_following_keeps_the_end_in_view() {
    fresh();
    let log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::End)
    });
    let area = log.viewport.area();
    set_layout_style(area, LayoutStyle::new().width(VIEW).height(120.0));
    log.settle();
    assert_eq!(log.last_shown(), named(9));
    assert_eq!(log.top_of(9) + ROW, 120.0);
}

#[test]
fn a_view_follows_its_end_only_while_it_is_told_to() {
    fresh();
    let live = signal(true);
    let log = transcript(rows(0..10), |area| {
        area.follow_end(move || live.get()).open_at(OpenAt::End)
    });
    live.set(false);
    assert!(!log.viewport.following());
    log.append(10..12);
    assert_eq!(log.last_shown(), named(9), "the view stays where it was");

    log.viewport.scroll_to_end();
    log.settle();
    live.set(true);
    assert!(log.viewport.following(), "told to follow while at the end");
    log.append(12..14);
    assert_eq!(log.last_shown(), named(13));
}

#[test]
fn a_scroll_that_does_not_follow_its_end_leaves_the_view_where_it_was() {
    fresh();
    let log = transcript(rows(0..10), |area| area.open_at(OpenAt::End));
    assert!(
        !log.viewport.following(),
        "only a scroll that follows its end says it does"
    );
    log.append(10..12);
    assert_eq!(log.last_shown(), named(9));
}

#[test]
fn rows_loaded_above_leave_the_row_being_read_where_it_is() {
    fresh();
    let log = transcript(rows(10..30), |area| area);
    log.viewport.scroll_to(0.0, 325.0);
    log.settle();
    let reading = log.top_of(16);
    log.prepend(0..10);
    assert_eq!(
        log.top_of(16),
        reading,
        "the history loaded above moved nothing on screen"
    );
    assert_eq!(log.first_shown(), named(16));
}

#[test]
fn a_block_above_that_grows_or_shrinks_leaves_the_row_being_read_where_it_is() {
    fresh();
    let log = transcript(rows(0..20), |area| area);
    log.viewport.scroll_to(0.0, 410.0);
    log.settle();
    let reading = log.top_of(9);
    log.resize(2, 230.0);
    assert_eq!(log.top_of(9), reading, "an image above took its size");
    log.resize(2, 10.0);
    assert_eq!(log.top_of(9), reading, "a block above folded");
}

#[test]
fn a_view_at_the_start_shows_what_arrives_above() {
    fresh();
    let log = transcript(rows(10..20), |area| area);
    log.prepend(0..2);
    assert_eq!(
        log.first_shown(),
        named(0),
        "a page read from the top shows its new top"
    );
}

#[test]
fn the_reader_s_own_scroll_is_never_undone() {
    fresh();
    let mut log = transcript(rows(0..20), |area| area);
    log.wheel(130.0);
    log.wheel(70.0);
    assert_eq!(log.viewport.peek_offset().1, 200.0);
    log.resize(19, 80.0);
    assert_eq!(
        log.viewport.peek_offset().1,
        200.0,
        "a row below the view changed nothing"
    );
}

#[test]
fn a_scroll_opens_with_the_place_it_is_told_at_its_top() {
    fresh();
    let log = transcript(rows(0..20), |area| area.open_at(OpenAt::from("row-6")));
    assert_eq!(log.first_shown(), named(6));
    assert_eq!(log.top_of(6), 0.0);
}

#[test]
fn a_place_near_the_end_opens_the_view_at_the_end_and_following() {
    fresh();
    let log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::from("row-8"))
    });
    assert_eq!(
        log.last_shown(),
        named(9),
        "rows 8 and 9 fit in the view, so it opens at the end"
    );
    assert!(log.viewport.following());
}

#[test]
fn a_scroll_told_to_open_at_a_place_it_lacks_opens_at_the_start() {
    fresh();
    let log = transcript(rows(0..10), |area| area.open_at(OpenAt::from("row-40")));
    assert_eq!(log.first_shown(), named(0));
}

#[test]
fn a_kept_place_reopens_where_the_reader_left_it_rather_than_where_it_is_told() {
    fresh();
    let first = signal(rows(0..20));
    let build = |rows: RwSignal<Vec<(u32, f32)>>| {
        let mut handed = None;
        let area = LayoutScrollArea::new_kept(
            "transcript",
            LayoutStyle::new().width(VIEW).height(VIEW),
            |viewport| {
                handed = Some(viewport);
                Ok(box_item(column(rows)?))
            },
        )
        .unwrap()
        .open_at(OpenAt::End);
        mount(area, rows, handed.unwrap())
    };
    let log = build(first);
    assert_eq!(
        log.last_shown(),
        named(19),
        "the first build opens where it is told"
    );
    log.viewport.scroll_to(0.0, 300.0);
    log.settle();
    drop(log);
    let log = build(first);
    assert_eq!(
        log.first_shown(),
        named(6),
        "the rebuild reopens where the reader was"
    );
}

#[test]
fn the_places_in_view_are_listed_in_reading_order_and_follow_the_view() {
    fresh();
    let log = transcript(rows(0..10), |area| area);
    assert_eq!(log.shown(), [0, 1, 2, 3].map(named));
    log.viewport.scroll_to(0.0, 75.0);
    log.settle();
    assert_eq!(
        log.shown(),
        [1, 2, 3, 4, 5].map(named),
        "a row partly shown is shown"
    );
}

/// In a right-to-left area a line of places is listed from its right, where the line starts.
#[test]
fn the_places_on_a_right_to_left_line_are_listed_from_its_right() {
    fresh();
    crate::context::set_direction(i18n_core::Direction::Rtl);
    let mut handed = None;
    let area =
        LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW).height(VIEW), |viewport| {
            handed = Some(viewport);
            let places = ["first", "second", "third"]
                .into_iter()
                .map(|name| {
                    let place = Canvas::new(LayoutStyle::new().width(ROW).height(ROW), |_| {
                        RenderNode::Empty
                    })?;
                    Ok(box_item(place.page_anchor(move || name)))
                })
                .collect::<Result<Vec<_>, LayoutError>>()?;
            Ok(box_item(crate::container::Container::new(
                LayoutStyle::new().flex_row(),
                places,
            )?))
        })
        .unwrap();
    let line = mount(
        area,
        signal(Vec::new()),
        handed.expect("the scroll built its content"),
    );
    let shown = line.shown();
    crate::context::set_direction(i18n_core::Direction::Ltr);
    assert_eq!(shown, ["first", "second", "third"]);
}

#[test]
fn a_place_under_the_arrival_margin_is_not_in_view() {
    fresh();
    let log = transcript(rows(0..10), |area| {
        area.arrival_margin(|| Insets::new(ROW, 0.0, 0.0, 0.0))
    });
    log.settle();
    assert_eq!(
        log.shown(),
        [1, 2, 3].map(named),
        "row 0 is under the bar drawn over the top"
    );
}

#[test]
fn the_places_in_view_are_written_into_a_signal() {
    fresh();
    let seen: RwSignal<Vec<Arc<str>>> = signal(Vec::new());
    let log = transcript(rows(0..10), |area| area.track_page_anchors(seen));
    assert_eq!(seen.get().len(), 4);
    log.viewport.scroll_to(0.0, 400.0);
    log.settle();
    assert_eq!(
        seen.get().first().map(|name| name.to_string()),
        Some(named(8))
    );
}

/// Turns element capture on for one test and puts it back, so a test that panics does not leave every later one running as a document backend.
struct AsADocument(bool);

impl AsADocument {
    fn new() -> Self {
        Self(ui_tree::set_element_capture(true))
    }
}

impl Drop for AsADocument {
    fn drop(&mut self) {
        ui_tree::set_element_capture(self.0);
    }
}

impl Transcript {
    /// The offset the scroll's element asks the document to scroll its box to.
    fn asked_of_document(&self) -> Option<renderer_core::ScrollTo> {
        self.tree
            .commands()
            .iter()
            .find_map(|command| match command {
                renderer_core::DrawCommand::PushElement { element } => Some(element.scroll_to),
                _ => None,
            })?
    }

    /// The document scrolled the box to `y`, as the reader or a request made it.
    fn scrolled_by_document(&mut self, y: f32) {
        self.tree.on_event(&Event::BoxScrolled {
            box_id: renderer_core::ElementId(self.viewport.area().into()),
            x: 0.0,
            y,
        });
        self.settle();
    }
}

#[test]
fn a_document_is_asked_for_the_end_while_following_and_hears_the_reader_let_go() {
    let _document = AsADocument::new();
    fresh();
    let mut log = transcript(rows(0..10), |area| {
        area.follow_end(|| true).open_at(OpenAt::End)
    });
    assert_eq!(
        log.asked_of_document(),
        Some(renderer_core::ScrollTo::at(0.0, 300.0)),
        "it opens at the end"
    );
    log.scrolled_by_document(300.0);
    log.append(10..12);
    assert_eq!(
        log.asked_of_document(),
        Some(renderer_core::ScrollTo::at(0.0, 400.0)),
        "the rows that arrived are followed"
    );
    log.scrolled_by_document(400.0);
    log.scrolled_by_document(250.0);
    assert!(
        !log.viewport.following(),
        "the reader scrolled the document back"
    );
    log.append(12..13);
    assert_eq!(
        log.asked_of_document(),
        None,
        "and the view is left where they put it"
    );
}
