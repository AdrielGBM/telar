use std::collections::BTreeMap;
use std::time::Duration;

use layout_core::AvailableSpace;
use platform_core::{Delivery, PointerButton, PointerSource, ScrollDelta};
use reactive_core::batch;

use super::*;
use crate::OwnedBuild;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::layout_item::box_item;
use crate::scroll_area::LayoutScrollArea;
use crate::test_support::tick_at;

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;

type Make = fn(ScrollViewport, f32) -> VirtualRows<u32>;
type Built = Rc<RefCell<BTreeMap<u32, NodeId>>>;

const KINDS: [(&str, Make); 2] = [
    ("fixed", VirtualRows::fixed),
    ("measured", VirtualRows::measured),
];

/// How tall row `id` is: one height, or, in a list of `uneven` rows, one of four.
fn height_of(id: u32, uneven: bool) -> f32 {
    match uneven {
        true => ROW + (id % 4) as f32 * 7.0,
        false => ROW,
    }
}

/// What a page holds around its list: a heading over it, a second list between the two while it has rows, and a footer under it.
struct Page {
    scroll: LayoutScrollArea,
    viewport: ScrollViewport,
    ids: RwSignal<Vec<u32>>,
    above: RwSignal<Vec<u32>>,
    heading: RwSignal<f32>,
    built: Built,
    builds: Rc<Cell<usize>>,
    _owned: OwnedBuild,
}

struct Shape {
    make: Make,
    uneven: bool,
    grouped: bool,
    follows_end: bool,
    footer: f32,
}

impl Shape {
    fn new(make: Make) -> Self {
        Self {
            make,
            uneven: false,
            grouped: false,
            follows_end: false,
            footer: 0.0,
        }
    }

    fn list(
        &self,
        viewport: ScrollViewport,
        ids: RwSignal<Vec<u32>>,
        built: Built,
        builds: Rc<Cell<usize>>,
    ) -> Result<VirtualList, LayoutError> {
        let (uneven, grouped) = (self.uneven, self.grouped);
        VirtualList::grouped(
            LayoutStyle::column().shrink(0.0),
            (self.make)(viewport, ROW),
            0.0,
            move || ids.get(),
            |id| *id,
            move |id| grouped.then(|| RowGroup::new(id / 1_000, format!("Group {}", id / 1_000))),
            RunMotion::Instant,
            move |_, id| {
                let id = id.peek();
                let style = LayoutStyle::new().height(height_of(id, uneven)).shrink(0.0);
                let row = Container::new(style, vec![])?;
                builds.set(builds.get() + 1);
                built.borrow_mut().insert(id, row.layout_node());
                let gone = Rc::clone(&built);
                on_cleanup(move || {
                    gone.borrow_mut().remove(&id);
                });
                Ok(box_item(row))
            },
        )
    }

    fn mount(self, count: u32) -> Page {
        reset_layout_runtime();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let ids = signal((0..count).collect::<Vec<_>>());
        let above = signal(Vec::new());
        let heading = signal(0.0);
        let (built, builds) = (Built::default(), Rc::<Cell<usize>>::default());
        let ((scroll, viewport), owned) = OwnedBuild::run(|| {
            let mut handed = None;
            let style = LayoutStyle::new().width(VIEW).height(VIEW);
            let scroll = LayoutScrollArea::new_with(style, |viewport| {
                handed = Some(viewport.clone());
                let block = move || LayoutStyle::new().height(heading.get()).shrink(0.0);
                let heading = Container::new(block(), vec![])?.styled_by(block);
                let second = self.list(viewport.clone(), above, Built::default(), Rc::default())?;
                let list = self.list(viewport, ids, Rc::clone(&built), Rc::clone(&builds))?;
                let footer = LayoutStyle::new().height(self.footer).shrink(0.0);
                let footer = Container::new(footer, vec![])?;
                let content = vec![
                    box_item(heading),
                    box_item(second),
                    box_item(list),
                    box_item(footer),
                ];
                Ok(box_item(Container::new(LayoutStyle::column(), content)?))
            })
            .unwrap();
            let scroll = match self.follows_end {
                true => scroll.follow_end(|| true),
                false => scroll,
            };
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(VIEW),
                AvailableSpace::Definite(VIEW),
            )
            .unwrap();
            (scroll, handed.expect("the scroll built its content"))
        });
        let page = Page {
            scroll,
            viewport,
            ids,
            above,
            heading,
            built,
            builds,
            _owned: owned,
        };
        page.settle();
        page
    }
}

impl Page {
    fn settle(&self) {
        for _ in 0..16 {
            relayout_if_dirty();
        }
    }

    fn scroll_to(&self, y: f32) {
        self.viewport.scroll_to(0.0, y);
        self.settle();
        self.builds.set(0);
    }

    fn change(&self, change: impl FnOnce(&mut Vec<u32>)) {
        self.ids.update(change);
        self.settle();
    }

    /// A finger on the view drawn down `by` px at speed, and lifted.
    fn flick(&mut self, by: f32) {
        let touch = PointerSource::Touch { id: 1 };
        self.scroll.on_event(&Event::PointerPressed {
            x: 10.0,
            y: 10.0,
            button: PointerButton::Primary,
            source: touch.clone(),
            count: None,
        });
        for _ in 0..(by / 10.0).round() as usize {
            reactive_core::advance_clock(Duration::from_millis(8));
            self.scroll.on_event(&Event::Scrolled {
                delta: ScrollDelta::Pixels { x: 0.0, y: 10.0 },
                x: 10.0,
                y: 10.0,
                delivery: Delivery::Direct,
            });
        }
        self.scroll.on_event(&Event::PointerReleased {
            x: 10.0,
            y: 10.0 + f64::from(by),
            button: PointerButton::Primary,
            source: touch,
            delivery: Delivery::Direct,
        });
        self.settle();
    }

    /// The rows on screen, top to bottom, each with how far down the view it starts.
    fn shown(&self) -> Vec<(u32, f32)> {
        let offset = self.viewport.peek_offset().1;
        let built = self.built.borrow();
        let mut shown: Vec<(u32, f32)> = built
            .iter()
            .filter_map(|(id, node)| {
                let rect = layout_signal(*node)?.peek();
                let top = rect.y - offset;
                (top + rect.height > 0.0 && top < VIEW).then_some((*id, top))
            })
            .collect();
        shown.sort_by(|(_, a), (_, b)| a.total_cmp(b));
        shown
    }

    fn first_shown(&self) -> (u32, f32) {
        self.shown()[0]
    }
}

fn fresh(count: u32) -> impl Iterator<Item = u32> {
    1_000_000..1_000_000 + count
}

#[test]
fn rows_put_before_leave_the_view_on_its_rows_and_build_none_of_them() {
    for (kind, make) in KINDS {
        for before in [1, 50, 5_000] {
            let page = Shape::new(make).mount(1_000);
            page.scroll_to(200.0 * ROW + 7.0);
            let shown = page.shown();
            assert_eq!(shown[0], (200, -7.0), "{kind}");

            page.change(|ids| drop(ids.splice(0..0, fresh(before))));
            assert_eq!(page.shown(), shown, "{kind}, {before} before");
            assert_eq!(page.builds.get(), 0, "{kind}, {before} before");
        }
    }
}

#[test]
fn rows_taken_out_above_leave_the_view_on_its_rows() {
    for (kind, make) in KINDS {
        for gone in [1, 50, 199] {
            let page = Shape::new(make).mount(1_000);
            page.scroll_to(200.0 * ROW + 7.0);
            let shown = page.shown();

            page.change(|ids| drop(ids.drain(0..gone)));
            assert_eq!(page.shown(), shown, "{kind}, {gone} gone");
            assert_eq!(page.builds.get(), 0, "{kind}, {gone} gone");
        }
    }
}

#[test]
fn rows_of_mixed_heights_come_and_go_above_without_moving_the_view() {
    for before in [1, 50, 5_000] {
        let page = Shape {
            uneven: true,
            ..Shape::new(VirtualRows::measured)
        }
        .mount(1_000);
        page.scroll_to(200.0 * 30.0);
        let shown = page.shown();

        page.change(|ids| drop(ids.splice(0..0, fresh(before))));
        assert_eq!(page.shown(), shown, "{before} before");

        page.change(|ids| drop(ids.splice(3..13, [])));
        assert_eq!(page.shown(), shown, "ten of them gone again");
    }
}

#[test]
fn a_group_arriving_above_leaves_the_view_on_the_group_it_shows() {
    for (kind, make) in KINDS {
        let page = Shape {
            grouped: true,
            ..Shape::new(make)
        }
        .mount(2_000);
        page.scroll_to(1_005.0 * ROW);
        let shown = page.shown();

        page.change(|ids| drop(ids.splice(0..0, fresh(50))));
        assert_eq!(page.shown(), shown, "{kind}, before every group");

        page.change(|ids| drop(ids.splice(60..60, [900_000, 900_001])));
        assert_eq!(page.shown(), shown, "{kind}, splitting the first");
    }
}

#[test]
fn the_row_at_the_top_taken_out_leaves_its_place_to_the_next() {
    for (kind, make) in KINDS {
        let page = Shape::new(make).mount(1_000);
        page.scroll_to(200.0 * ROW);

        page.change(|ids| {
            ids.remove(200);
        });
        assert_eq!(page.first_shown(), (201, 0.0), "{kind}");
        assert_eq!(page.builds.get(), 1, "{kind}: the one that came in below");

        page.scroll_to(200.0 * ROW + 7.0);
        let next = page.shown()[1];
        page.change(|ids| {
            ids.remove(200);
        });
        assert_eq!(
            page.shown()[1],
            next,
            "{kind}: one the edge cuts moves none"
        );

        page.change(|ids| drop(ids.drain(100..400)));
        assert_eq!(page.shown()[1].0, 402, "{kind}: all on screen and more");
    }
}

#[test]
fn every_row_from_the_top_of_the_view_on_taken_out_leaves_the_ones_before_it_above() {
    for (kind, make) in KINDS {
        let page = Shape {
            footer: 1_000.0,
            ..Shape::new(make)
        }
        .mount(1_000);
        page.scroll_to(900.0 * ROW);

        page.change(|ids| ids.truncate(850));
        assert_eq!(page.shown(), [], "{kind}: the footer is what shows");
        assert_eq!(page.viewport.peek_offset().1, 850.0 * ROW, "{kind}");
    }
}

#[test]
fn a_sort_leaves_the_view_where_it_is() {
    for (kind, make) in KINDS {
        let page = Shape::new(make).mount(1_000);
        page.scroll_to(200.0 * ROW);

        page.change(|ids| ids.reverse());
        assert_eq!(page.first_shown(), (799, 0.0), "{kind}");
    }
}

#[test]
fn a_row_that_changes_places_does_not_take_the_view_with_it() {
    for (kind, make) in KINDS {
        let page = Shape::new(make).mount(1_000);
        page.scroll_to(200.0 * ROW);

        page.change(|ids| {
            ids.swap(200, 205);
            ids.splice(0..0, fresh(50));
        });
        assert_eq!(page.shown()[1], (201, ROW), "{kind}");
    }
}

#[test]
fn a_view_at_the_start_shows_what_arrives_above() {
    for (kind, make) in KINDS {
        let page = Shape::new(make).mount(1_000);
        page.change(|ids| drop(ids.splice(0..0, fresh(50))));
        assert_eq!(page.first_shown(), (1_000_000, 0.0), "{kind}");
    }
}

#[test]
fn a_scroll_that_follows_its_end_stays_on_its_row_at_the_start_and_at_the_end_shows_the_last() {
    for (kind, make) in KINDS {
        let page = Shape {
            follows_end: true,
            ..Shape::new(make)
        }
        .mount(100);
        page.scroll_to(0.0);
        page.change(|ids| drop(ids.splice(0..0, fresh(500))));
        assert_eq!(page.first_shown(), (0, 0.0), "{kind}: history came above");
        assert!(!page.viewport.following(), "{kind}");

        page.viewport.scroll_to_end();
        page.settle();
        page.change(|ids| {
            ids.splice(0..0, [5_000, 5_001]);
            ids.push(6_000);
        });
        assert_eq!(
            page.shown().last(),
            Some(&(6_000, VIEW - ROW)),
            "{kind}: following"
        );
    }
}

#[test]
fn of_two_lists_in_a_scroll_the_one_in_view_keeps_its_rows() {
    for (kind, make) in KINDS {
        let page = Shape::new(make).mount(1_000);
        page.above.set((0..40).collect());
        page.settle();
        page.scroll_to((40.0 + 200.0) * ROW);
        let shown = page.shown();
        assert_eq!(shown[0], (200, 0.0), "{kind}");

        batch(|| {
            page.above.update(|ids| ids.extend(100..130));
            page.ids.update(|ids| drop(ids.splice(0..0, fresh(50))));
        });
        page.settle();
        assert_eq!(page.shown(), shown, "{kind}");
    }
}

#[test]
fn what_is_above_the_list_grows_in_the_same_change_without_moving_the_view() {
    for (kind, make) in KINDS {
        let page = Shape::new(make).mount(1_000);
        page.scroll_to(200.0 * ROW);
        let shown = page.shown();

        batch(|| {
            page.heading.set(130.0);
            page.ids.update(|ids| drop(ids.splice(0..0, fresh(50))));
        });
        page.settle();
        assert_eq!(page.shown(), shown, "{kind}");
    }
}

#[test]
fn a_view_above_the_list_stays_on_what_it_shows() {
    for (kind, make) in KINDS {
        let page = Shape::new(make).mount(1_000);
        page.heading.set(500.0);
        page.settle();
        page.scroll_to(100.0);

        page.change(|ids| drop(ids.splice(0..0, fresh(50))));
        assert_eq!(page.viewport.peek_offset().1, 100.0, "{kind}");
    }
}

#[test]
fn the_view_goes_on_from_where_it_was_kept_as_the_reader_scrolls() {
    for (kind, make) in KINDS {
        let mut page = Shape::new(make).mount(1_000);
        page.scroll_to(200.0 * ROW);
        page.change(|ids| drop(ids.splice(0..0, fresh(50))));

        page.scroll.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -45.0 },
            x: 10.0,
            y: 10.0,
            delivery: Delivery::Direct,
        });
        page.settle();
        assert_eq!(page.first_shown(), (202, -5.0), "{kind}");
    }
}

#[test]
fn a_fling_goes_on_over_the_same_rows_as_others_arrive_above_them() {
    for (kind, make) in KINDS {
        let mut page = Shape::new(make).mount(100);
        page.scroll_to(75.0 * ROW);
        page.flick(80.0);
        let (row, top) = page.first_shown();

        page.ids.update(|ids| drop(ids.splice(0..0, fresh(500))));
        let start = reactive_core::thread_clock_now();
        tick_at(start + Duration::from_millis(16));
        page.settle();
        let (after, now) = page.first_shown();
        let moved = (row as f32 - after as f32) * ROW + now - top;
        assert!((0.0..VIEW / 2.0).contains(&moved), "{kind}: {moved} px on");

        for frame in 2..=20 {
            tick_at(start + Duration::from_millis(16 * frame));
            page.settle();
        }
        assert!(page.first_shown().0 < after, "{kind}: still going");
    }
}
