mod measured {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use layout_core::{AvailableSpace, LayoutStyle, NodeId};
    use reactive_core::{RwSignal, on_cleanup, signal};
    use ui_tree::RenderNode;

    use super::super::*;
    use crate::canvas::Canvas;
    use crate::container::Container;
    use crate::context::{
        compute_layout, layout_signal, relayout_if_dirty, reset_layout_runtime, set_layout_style,
        set_surface_size,
    };
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    const WIDTH: f32 = 200.0;
    const VIEW: f32 = 200.0;

    type Item = (usize, f32);

    struct Mounted {
        _scroll: LayoutScrollArea,
        viewport: ScrollViewport,
        rows: VirtualRows<usize>,
        items: RwSignal<Vec<Item>>,
        /// Where each row built stands now, and its node.
        live: Rc<RefCell<Vec<(ReadSignal<usize>, NodeId)>>>,
        builds: Rc<RefCell<usize>>,
        runs: Rc<Cell<usize>>,
        kept: RwSignal<Vec<usize>>,
    }

    fn numbered(heights: impl IntoIterator<Item = f32>) -> Vec<Item> {
        heights.into_iter().enumerate().collect()
    }

    fn taller_after(rows: usize, first: f32, rest: f32) -> impl Iterator<Item = f32> {
        (0..1000).map(move |at| if at < rows { first } else { rest })
    }

    impl Mounted {
        fn new(items: Vec<Item>, estimate: f32, overscan: f32) -> Self {
            Self::under_header(items, estimate, overscan, 0.0)
        }

        fn under_header(items: Vec<Item>, estimate: f32, overscan: f32, header: f32) -> Self {
            Self::mount(items, estimate, overscan, header, true, false)
        }

        /// The list drawn below a block `above` px tall that scrolls away with it.
        fn below(items: Vec<Item>, estimate: f32, above: f32) -> Self {
            Self::mount(items, estimate, 0.0, above, false, false)
        }

        /// The list with every hundredth row the anchor `row-<its key>`.
        fn anchored(items: Vec<Item>, estimate: f32) -> Self {
            Self::mount(items, estimate, 0.0, 0.0, true, true)
        }

        fn mount(
            items: Vec<Item>,
            estimate: f32,
            overscan: f32,
            header: f32,
            sticky: bool,
            anchored: bool,
        ) -> Self {
            reset_layout_runtime();
            set_surface_size(geometry_core::Size::new(WIDTH, VIEW));
            let items = signal(items);
            let live: Rc<RefCell<Vec<(ReadSignal<usize>, NodeId)>>> = Rc::default();
            let builds = Rc::new(RefCell::new(0));
            let runs = Rc::new(Cell::new(0));
            let kept = signal(Vec::new());
            let mut handed = None;
            let scroll = {
                let (live, builds, counted) =
                    (Rc::clone(&live), Rc::clone(&builds), Rc::clone(&runs));
                LayoutScrollArea::new_with(
                    LayoutStyle::new().width(WIDTH).height(VIEW),
                    |viewport| {
                        let rows = VirtualRows::measured(viewport.clone(), estimate);
                        let rows = match sticky {
                            true => rows.under_header(header),
                            false => rows,
                        };
                        handed = Some((viewport, rows.clone()));
                        rows.keep_built(move || kept.get());
                        if anchored {
                            rows.page_anchors(move || {
                                items.with(|items| {
                                    items
                                        .iter()
                                        .filter(|(key, _)| key % 100 == 0)
                                        .map(|(key, _)| (*key, format!("row-{key}")))
                                        .collect()
                                })
                            });
                        }
                        let list = VirtualList::new(
                            LayoutStyle::new().flex_column(),
                            rows,
                            overscan,
                            move || {
                                counted.set(counted.get() + 1);
                                items.get()
                            },
                            |item: &Item| item.0,
                            move |at, item: ReadSignal<Item>| {
                                let style = move || {
                                    let (_, height) = item.get();
                                    LayoutStyle::new().height(height).shown(height > 0.0)
                                };
                                let row = Container::new(style(), vec![])?.styled_by(style);
                                let node = row.layout_node();
                                live.borrow_mut().push((at, node));
                                *builds.borrow_mut() += 1;
                                let live = Rc::clone(&live);
                                on_cleanup(move || {
                                    live.borrow_mut().retain(|(_, built)| *built != node)
                                });
                                Ok(box_item(row))
                            },
                        )?;
                        if header == 0.0 {
                            return Ok(box_item(list));
                        }
                        let block = LayoutStyle::new().height(header).shrink(0.0);
                        let block = match sticky {
                            true => block.sticky().inset_top(0.0),
                            false => block,
                        };
                        let heading = Canvas::new(block, |_| RenderNode::Empty)?;
                        Ok(box_item(Container::new(
                            LayoutStyle::new().flex_column(),
                            vec![box_item(heading), box_item(list)],
                        )?))
                    },
                )
                .unwrap()
            };
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(WIDTH),
                AvailableSpace::Definite(VIEW),
            )
            .unwrap();
            let (viewport, rows) = handed.expect("the scroll built its content");
            let mounted = Self {
                _scroll: scroll,
                viewport,
                rows,
                items,
                live,
                builds,
                runs,
                kept,
            };
            mounted.settle();
            mounted
        }

        fn settle(&self) {
            for _ in 0..16 {
                relayout_if_dirty();
            }
        }

        fn offset(&self) -> f32 {
            self.viewport.peek_offset().1
        }

        fn scroll_to(&self, y: f32) {
            self.viewport.scroll_to(0.0, y);
        }

        fn built(&self) -> Vec<usize> {
            let mut built: Vec<usize> =
                self.live.borrow().iter().map(|(at, _)| at.peek()).collect();
            built.sort_unstable();
            built
        }

        fn node(&self, at: usize) -> NodeId {
            let live = self.live.borrow();
            let built = live.iter().find(|(place, _)| place.peek() == at);
            built.unwrap_or_else(|| panic!("row {at} is built")).1
        }

        fn laid_out(&self, at: usize) -> geometry_core::Rect {
            let node = self.node(at);
            layout_signal(node).expect("a built row is tracked").get()
        }

        fn on_screen(&self, at: usize) -> f32 {
            self.laid_out(at).y - self.offset()
        }
    }

    #[test]
    fn a_list_below_other_content_builds_the_rows_its_scroll_shows() {
        let list = Mounted::below(numbered(std::iter::repeat_n(20.0, 1000)), 20.0, 600.0);
        list.scroll_to(600.0);
        list.settle();
        assert!(
            list.built().contains(&0),
            "scrolled to the list's top, its first row is built: {:?}",
            list.built()
        );
        assert_eq!(list.on_screen(0), 0.0);
        assert_eq!(
            list.rows.offset_of(3),
            660.0,
            "a row stands below what is above the list"
        );
        list.rows.go_to_index(40, RowAlign::Nearest, 0.0);
        list.settle();
        assert_eq!(
            list.on_screen(40) + 20.0,
            VIEW,
            "a row brought into view is brought to the edge it came from"
        );
    }

    #[test]
    fn the_source_runs_once_per_change_of_its_items_not_per_scroll() {
        let list = Mounted::new(numbered(std::iter::repeat_n(20.0, 1000)), 20.0, 0.0);
        assert_eq!(list.runs.get(), 1);

        for step in 1..=50 {
            list.scroll_to(step as f32 * 20.0);
            list.settle();
        }
        assert_eq!(list.runs.get(), 1, "fifty scrolls ran the source again");
        assert!(list.built().contains(&50));

        list.items
            .set((0..1000).map(|at| (1000 + at, 40.0)).collect());
        list.settle();
        assert_eq!(list.runs.get(), 2, "new items ran it once more");
        assert_eq!(list.rows.height_of(50), 40.0, "and their rows were built");
    }

    #[test]
    fn rows_of_mixed_heights_are_measured_and_only_those_on_screen_stay_built() {
        let heights = (0..1000).map(|at| if at % 2 == 0 { 20.0 } else { 60.0 });
        let list = Mounted::new(numbered(heights), 30.0, 0.0);

        assert_eq!(
            list.built(),
            (0..6).collect::<Vec<_>>(),
            "20 + 60 + 20 + 60 + 20 = 180, so row 5 is the last one the 200px view reaches"
        );
        assert!((0..6).all(|at| list.rows.is_measured(at)));
        assert_eq!(list.rows.offset_of(5), 180.0);
        assert_eq!(list.rows.height_of(5), 60.0);
        assert_eq!(
            list.rows.height_of(500),
            37.0,
            "an unbuilt row stands at the mean of the seven measured, rounded to the pixel"
        );
        for at in list.built() {
            assert_eq!(
                list.laid_out(at).y,
                list.rows.offset_of(at),
                "row {at} is laid out where the index says it is"
            );
        }

        list.scroll_to(4_000.0);
        list.settle();
        let first = list.rows.row_at(list.offset());
        let built = list.built();
        assert!(
            built.contains(&first),
            "the row at the top of the view is built"
        );
        assert!(
            built.len() <= 6,
            "a screenful is built, not {}",
            built.len()
        );
        for at in built {
            assert_eq!(list.laid_out(at).y, list.rows.offset_of(at));
        }
    }

    #[test]
    fn a_row_grown_by_less_than_a_pixel_is_measured_again() {
        let list = Mounted::new(numbered(std::iter::repeat_n(20.0, 1000)), 20.0, 0.0);
        let node = list.node(0);
        let placed = list.laid_out(0);

        set_layout_style(node, LayoutStyle::new().height(20.3));
        list.settle();

        assert_eq!(
            list.laid_out(0),
            placed,
            "the pixels it covers stay the same"
        );
        assert_eq!(list.rows.height_of(0), 20.3);
        assert_eq!(list.rows.offset_of(1), 20.3);
    }

    #[test]
    fn the_first_row_on_screen_holds_still_while_the_rows_above_it_are_measured() {
        let list = Mounted::new(numbered(taller_after(10, 20.0, 40.0)), 20.0, 100.0);
        assert_eq!(list.offset(), 0.0);
        assert_eq!(list.rows.height_of(0), 20.0);

        list.scroll_to(1_010.0);
        let anchor = list.rows.row_at(1_010.0);
        let shown_at = list.rows.offset_of(anchor) - 1_010.0;
        assert!(
            !list.rows.is_measured(anchor - 1),
            "the rows above it are still estimates"
        );
        list.settle();

        assert!(list.rows.is_measured(anchor - 1));
        assert!(
            list.offset() > 1_010.0,
            "the rows above came out taller than guessed, so the offset grew by the difference"
        );
        assert_eq!(
            list.on_screen(anchor),
            shown_at,
            "row {anchor} is where it was on screen before the rows above it were measured"
        );
        assert_eq!(list.rows.row_at(list.offset()), anchor);
    }

    #[test]
    fn a_row_shorter_than_its_estimate_above_the_view_pulls_the_offset_back() {
        let list = Mounted::new(numbered(taller_after(10, 30.0, 10.0)), 30.0, 60.0);
        list.scroll_to(3_000.0);
        let anchor = list.rows.row_at(3_000.0);
        let shown_at = list.rows.offset_of(anchor) - 3_000.0;
        list.settle();
        assert!(list.offset() < 3_000.0);
        assert_eq!(list.on_screen(anchor), shown_at);
    }

    #[test]
    fn a_row_measured_below_the_first_row_on_screen_leaves_the_offset_alone() {
        let list = Mounted::new(numbered(std::iter::repeat_n(40.0, 1000)), 20.0, 0.0);
        list.scroll_to(2_000.0);
        let anchor = list.rows.row_at(2_000.0);
        assert_eq!(list.rows.offset_of(anchor), 2_000.0);
        list.settle();
        assert_eq!(
            list.offset(),
            2_000.0,
            "nothing above row {anchor} was built, so nothing above it moved"
        );
        assert_eq!(list.on_screen(anchor), 0.0);
    }

    #[test]
    fn going_to_an_unbuilt_row_brings_it_into_view_and_follows_it_once_measured() {
        let heights = (0..2000).map(|at| if at == 700 { 150.0 } else { 20.0 });
        let list = Mounted::new(numbered(heights), 20.0, 40.0);
        assert!(!list.rows.is_measured(700));

        list.rows.go_to_index(700, RowAlign::Nearest, 0.0);
        list.settle();

        assert!(list.rows.is_measured(700));
        let row = list.laid_out(700);
        let top = row.y - list.offset();
        assert!(
            top >= 0.0 && top + row.height <= VIEW,
            "row 700 is wholly in view: it sits at {top}..{} in a {VIEW}px view",
            top + row.height
        );
        assert_eq!(
            top + row.height,
            VIEW,
            "brought in from above, it stops at the bottom edge, not 130px past it"
        );

        let before = list.offset();
        list.rows.go_to_index(700, RowAlign::Nearest, 0.0);
        list.settle();
        assert_eq!(
            list.offset(),
            before,
            "a row already in view stays where it is"
        );

        list.rows.go_to_index(3, RowAlign::Nearest, 0.0);
        list.settle();
        assert_eq!(
            list.on_screen(3),
            0.0,
            "brought in from below, it stops at the top edge"
        );
    }

    #[test]
    fn rows_under_a_held_header_stand_below_it_and_are_revealed_clear_of_it() {
        const HEADER: f32 = 30.0;
        let heights = (0..2000).map(|at| if at == 700 { 150.0 } else { 20.0 });
        let list = Mounted::under_header(numbered(heights), 20.0, 40.0, HEADER);
        assert_eq!(list.rows.offset_of(0), HEADER);
        assert_eq!(list.laid_out(0).y, HEADER);
        assert_eq!(list.laid_out(3).y, list.rows.offset_of(3));
        assert_eq!(list.rows.row_at(10.0), 0, "an offset in the header");
        assert_eq!(list.rows.row_at(HEADER + 45.0), 2);

        list.rows.go_to_index(700, RowAlign::Nearest, 0.0);
        list.settle();
        let row = list.laid_out(700);
        assert_eq!(
            list.on_screen(700) + row.height,
            VIEW,
            "brought in from above, it stops at the bottom edge"
        );

        list.rows.go_to_index(3, RowAlign::Nearest, 0.0);
        list.settle();
        assert_eq!(
            list.on_screen(3),
            HEADER,
            "brought in from below, it stops just under the header rather than behind it"
        );
    }

    #[test]
    fn rows_in_a_padded_scroll_are_built_where_it_shows_them() {
        rows_of_a_padded_scroll(0.0);
    }

    #[test]
    fn rows_in_a_padded_scroll_are_revealed_clear_of_the_header_over_them() {
        rows_of_a_padded_scroll(30.0);
    }

    fn rows_of_a_padded_scroll(header: f32) {
        const PAD: f32 = 24.0;
        let list =
            Mounted::under_header(numbered(std::iter::repeat_n(20.0, 1000)), 20.0, 0.0, header);
        let padded = LayoutStyle::new().width(WIDTH).height(VIEW).pad(PAD);
        set_layout_style(list.viewport.area(), padded);
        list.settle();
        assert_eq!(list.on_screen(0), PAD + header);
        assert_eq!(list.laid_out(0).width, WIDTH - 2.0 * PAD);
        assert_eq!(list.rows.offset_of(3), list.laid_out(3).y);

        list.rows.go_to_index(700, RowAlign::Nearest, 0.0);
        list.settle();
        assert_eq!(list.on_screen(700) + 20.0, VIEW);
        let built = list.built();
        let shown = built.iter().filter(|&&at| {
            let top = list.on_screen(at);
            top < VIEW && top + 20.0 > 0.0
        });
        assert_eq!(shown.count(), 10, "header {header}: {built:?}");

        list.rows.go_to_index(3, RowAlign::Nearest, 0.0);
        list.settle();
        let covered = if header > 0.0 { PAD + header } else { 0.0 };
        assert_eq!(list.on_screen(3), covered);

        list.viewport.scroll_to_end();
        list.settle();
        assert_eq!(list.on_screen(999) + 20.0, VIEW - PAD);
    }

    #[test]
    fn measurements_follow_their_keys_when_the_rows_change() {
        let heights = (0..100).map(|at| 10.0 + at as f32);
        let list = Mounted::new(numbered(heights), 30.0, 0.0);
        assert!(list.rows.is_measured(1));
        assert_eq!(list.rows.height_of(1), 11.0);

        list.items.update(|items| {
            items.remove(0);
        });
        list.settle();
        assert_eq!(list.rows.len(), 99);
        assert_eq!(
            list.rows.height_of(0),
            11.0,
            "row 1 moved up and kept its measurement"
        );
        assert_eq!(list.laid_out(0).y, 0.0);
        assert_eq!(list.laid_out(0).height, 11.0);
    }

    #[test]
    fn unbuilt_rows_stand_at_the_mean_of_the_measured_ones_and_stay_there() {
        let list = Mounted::new(numbered(std::iter::repeat_n(40.0, 1000)), 20.0, 0.0);
        assert_eq!(
            list.rows.height_of(900),
            40.0,
            "the seed gave way to the mean"
        );
        assert_eq!(list.rows.total_height(), 40_000.0);

        for step in 1..=30 {
            list.scroll_to(step as f32 * 400.0);
            list.settle();
            assert_eq!(list.rows.height_of(999), 40.0, "step {step}");
        }
    }

    #[test]
    fn the_estimate_settles_on_the_mean_of_rows_that_differ() {
        let heights = (0..2000).map(|at| (16 + at % 5 * 8) as f32);
        let list = Mounted::new(numbered(heights), 100.0, 50.0);
        let mut estimates = Vec::new();
        for step in 1..=40 {
            list.scroll_to(step as f32 * 150.0);
            list.settle();
            estimates.push(list.rows.height_of(1999));
        }
        let last = *estimates.last().unwrap();
        assert!((last - 32.0).abs() <= 3.0, "settled at {last}");
        let changes = estimates
            .windows(2)
            .filter(|pair| pair[0] != pair[1])
            .count();
        assert!(changes <= 12, "{changes} changes: {estimates:?}");
    }

    #[test]
    fn a_new_estimate_moves_the_offset_so_the_first_row_on_screen_stays_put() {
        let list = Mounted::new(numbered(taller_after(10, 20.0, 40.0)), 20.0, 0.0);
        list.scroll_to(1_010.0);
        let anchor = list.rows.row_at(1_010.0);
        let shown_at = list.rows.offset_of(anchor) - 1_010.0;
        list.settle();

        assert!(
            list.rows.height_of(999) > 20.0,
            "the estimate moved off its seed"
        );
        assert!(list.offset() > 1_010.0);
        assert_eq!(list.on_screen(anchor), shown_at);
        assert_eq!(list.rows.row_at(list.offset()), anchor);
    }

    #[test]
    fn a_row_that_is_not_shown_takes_no_height_and_one_after_it_is_revealed_where_it_is() {
        let heights = (0..12).map(|at| if at < 8 { 0.0 } else { 40.0 });
        let list = Mounted::new(numbered(heights), 40.0, 400.0);
        assert_eq!(list.rows.offset_of(8), 0.0);

        list.rows.go_to_index(11, RowAlign::Nearest, 0.0);
        list.settle();
        assert_eq!(list.offset(), 0.0, "all of them fit in the view");
    }

    #[test]
    fn rows_not_shown_past_either_end_of_the_view_come_back_once_they_are() {
        let hidden = |at: usize| !(3..13).contains(&at);
        let heights = (0..16).map(|at| if hidden(at) { 0.0 } else { 20.0 });
        let list = Mounted::new(numbered(heights), 20.0, 0.0);

        list.items.set(numbered([20.0; 16]));
        list.settle();
        assert_eq!(list.rows.offset_of(3), 60.0);
        assert_eq!(list.offset(), 0.0, "the start shows what came back above");
        list.scroll_to(120.0);
        list.settle();
        assert_eq!(list.rows.offset_of(15), 300.0);
        assert!(list.built().contains(&15));
    }

    #[test]
    fn a_row_revealed_while_the_estimate_moves_still_ends_in_view() {
        let heights = (0..2000).map(|at| if at < 8 { 20.0 } else { 60.0 });
        let list = Mounted::new(numbered(heights), 20.0, 40.0);
        list.rows.go_to_index(1500, RowAlign::Nearest, 0.0);
        list.settle();
        let row = list.laid_out(1500);
        assert_eq!(list.on_screen(1500) + row.height, VIEW);
    }

    #[test]
    fn the_last_row_revealed_after_guessing_too_tall_ends_at_the_bottom_edge() {
        let list = Mounted::new(numbered(std::iter::repeat_n(20.0, 500)), 100.0, 40.0);
        list.rows.go_to_index(499, RowAlign::Nearest, 0.0);
        list.settle();
        let row = list.laid_out(499);
        assert_eq!(list.on_screen(499) + row.height, VIEW);
    }

    #[test]
    fn editing_a_few_rows_keeps_the_others_measurements_and_positions() {
        let heights = (0..400).map(|at| 10.0 + (at % 7) as f32);
        let list = Mounted::new(numbered(heights), 30.0, 0.0);
        let before: Vec<f32> = (0..5).map(|at| list.rows.height_of(at)).collect();

        list.items.update(|items| items.insert(2, (10_000, 77.0)));
        list.settle();
        assert_eq!(list.rows.len(), 401);
        assert_eq!(
            list.rows.height_of(2),
            77.0,
            "the new row was built and measured"
        );
        assert_eq!(list.rows.height_of(3), before[2]);
        assert_eq!(list.rows.height_of(4), before[3]);
        assert_eq!(list.rows.offset_of(3), before[0] + before[1] + 77.0);

        list.items.update(|items| {
            items.remove(2);
            items.remove(0);
        });
        list.settle();
        assert_eq!(list.rows.len(), 399);
        assert_eq!(list.rows.height_of(0), before[1]);
        assert_eq!(list.rows.height_of(1), before[2]);
        assert_eq!(list.rows.offset_of(2), before[1] + before[2]);
        assert!(list.rows.is_measured(1));
    }

    /// Working out the heights of every row again on each edit would show as soon as a long list is typed into.
    #[test]
    fn a_row_added_to_a_hundred_thousand_or_taken_away_is_put_in_place_without_going_over_the_rest()
    {
        let heights = (0..100_000).map(|at| (16 + at % 5 * 8) as f32);
        let list = Mounted::new(numbered(heights), 24.0, 50.0);
        let rows = &list.rows.rows;
        let measured = rows.measured.as_ref().expect("each row has a height");
        let mut heights = rows.heights.borrow_mut();
        let RowHeights::Each(heights) = &mut *heights else {
            panic!("each row has a height");
        };
        let mut keys = rows.keys().order.clone();
        for step in 0..20usize {
            let before = keys.clone();
            let at = (step * 104_729) % keys.len();
            if step % 2 == 0 {
                keys.insert(at, hash_key(&(1_000_000 + step)));
            } else {
                keys.remove(at);
            }
            assert!(
                measured.splice_changes(heights, &before, &keys),
                "edit {step}, at row {at}, went over every row"
            );
        }
        let anew = measured.index(&keys);
        assert_eq!(heights.len(), keys.len());
        for at in (0..=keys.len()).step_by(97) {
            assert_eq!(heights.offset_of(at), anew.offset_of(at), "row {at}");
        }
    }

    #[test]
    fn a_hundred_thousand_rows_build_a_screenful() {
        let heights = (0..100_000).map(|at| (16 + at % 5 * 8) as f32);
        let list = Mounted::new(numbered(heights), 24.0, 50.0);
        let first = *list.builds.borrow();
        assert!(first < 40, "{first} rows built for a 200px view");

        list.scroll_to(1_200_000.0);
        list.settle();
        let built = list.built();
        assert!(built.len() < 40, "{} rows built", built.len());
        let anchor = list.rows.row_at(list.offset());
        assert!(built.contains(&anchor));
        assert!(
            anchor > 30_000,
            "the view is deep in the list, at row {anchor}"
        );
    }

    #[test]
    fn a_row_kept_built_far_below_the_window_is_built_and_measured_and_the_rows_between_are_not() {
        let heights = (0..1000).map(|at| if at == 700 { 150.0 } else { 20.0 });
        let list = Mounted::new(numbered(heights), 20.0, 0.0);
        let window = list.built();
        assert!(!list.rows.is_measured(700));

        list.kept.set(vec![700]);
        list.settle();
        let mut expected = window.clone();
        expected.push(700);
        assert_eq!(
            list.built(),
            expected,
            "the kept row joins the window, and nothing between them is built"
        );
        assert!(
            list.rows.is_measured(700),
            "the kept row is measured as any row built is"
        );

        list.kept.set(Vec::new());
        list.settle();
        assert_eq!(list.built(), window, "a row no longer kept leaves");
    }

    #[test]
    fn the_first_row_on_screen_holds_still_while_a_row_kept_built_above_it_is_measured() {
        let heights = (0..1000).map(|at| if at == 300 { 90.0 } else { 20.0 });
        let list = Mounted::new(numbered(heights), 20.0, 0.0);
        list.scroll_to(10_000.0);
        list.settle();
        let anchor = list.rows.row_at(list.offset());
        let window = list.built();
        assert!(!window.contains(&300) && !list.rows.is_measured(300));

        list.kept.set(vec![300]);
        list.settle();
        assert!(list.rows.is_measured(300), "row 300 was built and measured");
        assert_eq!(
            list.built(),
            [300].into_iter().chain(window).collect::<Vec<_>>(),
            "row 300 is built with the window and none of the rows between them"
        );
        assert_eq!(
            list.rows.row_at(list.offset()),
            anchor,
            "row {anchor} still starts the view though row 300 came out taller than guessed"
        );
    }

    fn at(path: &str) -> platform_core::Location {
        platform_core::LocationFormat::root().parse(path).unwrap()
    }

    #[test]
    fn an_address_naming_a_row_never_built_arrives_at_it_and_stays_while_the_rows_above_are_measured()
     {
        platform_core::receive_location_history(vec![at("/#row-500")]);
        let list = Mounted::anchored(numbered(taller_after(300, 30.0, 20.0)), 20.0);
        assert!(crate::link::has_page_anchor("row-500"));
        assert!(
            list.built().contains(&500),
            "the row the address names is built: {:?}",
            list.built()
        );
        assert_eq!(list.rows.row_at(list.offset()), 500);
        assert_eq!(
            list.on_screen(500),
            0.0,
            "it starts the view though the rows above it were guessed shorter than they are"
        );
    }

    #[test]
    fn a_link_to_a_row_anchor_brings_the_row_to_the_top_and_the_reader_moving_ends_the_arrival() {
        platform_core::receive_location_history(vec![at("/")]);
        let list = Mounted::anchored(numbered(std::iter::repeat_n(20.0, 1000)), 20.0);
        assert!(crate::link::follow_link(&platform_core::page_anchor(
            "row-700"
        )));
        list.settle();
        assert_eq!(list.on_screen(700), 0.0);
        assert_eq!(
            platform_core::location_history(),
            [at("/"), at("/#row-700")]
        );

        crate::link::reader_moved();
        list.scroll_to(100.0);
        list.items
            .update(|items| items.iter_mut().for_each(|(_, height)| *height = 24.0));
        list.settle();
        assert_eq!(list.offset(), 100.0, "the reader's place is theirs");
    }

    #[test]
    fn a_row_anchor_leaves_with_its_row() {
        platform_core::receive_location_history(vec![at("/")]);
        let list = Mounted::anchored(numbered(std::iter::repeat_n(20.0, 1000)), 20.0);
        assert!(crate::link::has_page_anchor("row-900"));
        list.items.update(|items| items.truncate(800));
        list.settle();
        assert!(!crate::link::has_page_anchor("row-900"));
        assert!(crate::link::has_page_anchor("row-700"));
    }
}

mod fixed {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use layout_core::{AvailableSpace, LayoutStyle};
    use reactive_core::{RwSignal, on_cleanup, signal};
    use ui_tree::RenderNode;

    use super::super::*;
    use crate::canvas::Canvas;
    use crate::context::{compute_layout, layout_signal, relayout_if_dirty, reset_layout_runtime};
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    #[test]
    fn a_fixed_height_list_builds_the_visible_window_between_two_spacers() {
        reset_layout_runtime();
        let live: Rc<RefCell<Vec<usize>>> = Rc::default();
        let mut handed = None;
        let mut content = None;
        let scroll = {
            let live = Rc::clone(&live);
            LayoutScrollArea::new_with(LayoutStyle::new().width(200.0).height(100.0), |viewport| {
                handed = Some(viewport.clone());
                let list = VirtualList::new(
                    LayoutStyle::new().flex_column(),
                    VirtualRows::fixed(viewport, 20.0),
                    40.0,
                    || (0..1000).collect::<Vec<usize>>(),
                    |item: &usize| *item,
                    move |at, _| {
                        let at = at.peek();
                        live.borrow_mut().push(at);
                        let live = Rc::clone(&live);
                        on_cleanup(move || live.borrow_mut().retain(|&built| built != at));
                        Ok(box_item(Canvas::new(
                            LayoutStyle::new().height(20.0),
                            |_| RenderNode::Empty,
                        )?))
                    },
                )?;
                content = Some(list.layout_node());
                Ok(box_item(list))
            })
            .unwrap()
        };
        compute_layout(
            scroll.layout_node(),
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
        let viewport = handed.expect("the scroll built its content");
        let sorted = || {
            let mut built = live.borrow().clone();
            built.sort_unstable();
            built
        };
        assert_eq!(sorted(), (0..8).collect::<Vec<_>>());

        viewport.scroll_to(0.0, 200.0);
        relayout_if_dirty();
        assert_eq!(
            sorted(),
            (8..18).collect::<Vec<_>>(),
            "rows 10 to 15 are on screen, with two rows more on each side"
        );
        let content = layout_signal(content.expect("the list was built"))
            .unwrap()
            .get();
        assert_eq!(
            content.height, 20_000.0,
            "the spacers keep the content every row tall"
        );
    }

    type Row = (usize, String);

    fn labeled(ids: std::ops::Range<usize>) -> Vec<Row> {
        ids.map(|id| (id, format!("Row {id}"))).collect()
    }

    struct Fixed {
        _scroll: LayoutScrollArea,
        viewport: ScrollViewport,
        items: RwSignal<Vec<Row>>,
        runs: Rc<Cell<usize>>,
        built: Rc<RefCell<Vec<(ReadSignal<usize>, usize)>>>,
        kept: RwSignal<Vec<usize>>,
    }

    impl Fixed {
        fn new(rows: Vec<Row>) -> Self {
            reset_layout_runtime();
            let items = signal(rows);
            let runs = Rc::new(Cell::new(0));
            let built: Rc<RefCell<Vec<(ReadSignal<usize>, usize)>>> = Rc::default();
            let kept = signal(Vec::new());
            let mut handed = None;
            let scroll = {
                let (runs, built) = (Rc::clone(&runs), Rc::clone(&built));
                LayoutScrollArea::new_with(
                    LayoutStyle::new().width(200.0).height(100.0),
                    |viewport| {
                        handed = Some(viewport.clone());
                        let rows = VirtualRows::fixed(viewport, 20.0);
                        rows.keep_built(move || kept.get());
                        let list = VirtualList::new(
                            LayoutStyle::new().flex_column(),
                            rows,
                            40.0,
                            move || {
                                runs.set(runs.get() + 1);
                                items.get()
                            },
                            |row: &Row| row.0,
                            move |at, row: ReadSignal<Row>| {
                                let (id, _) = row.peek();
                                built.borrow_mut().push((at, id));
                                let built = Rc::clone(&built);
                                on_cleanup(move || {
                                    built.borrow_mut().retain(|(_, built)| *built != id)
                                });
                                Ok(box_item(Canvas::new(
                                    LayoutStyle::new().height(20.0),
                                    |_| RenderNode::Empty,
                                )?))
                            },
                        )?;
                        Ok(box_item(list))
                    },
                )
                .unwrap()
            };
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(200.0),
                AvailableSpace::Definite(100.0),
            )
            .unwrap();
            Self {
                _scroll: scroll,
                viewport: handed.expect("the scroll built its content"),
                items,
                runs,
                built,
                kept,
            }
        }

        fn scroll_to(&self, y: f32) {
            self.viewport.scroll_to(0.0, y);
            relayout_if_dirty();
        }

        fn built(&self) -> Vec<(usize, usize)> {
            let mut built: Vec<(usize, usize)> = self
                .built
                .borrow()
                .iter()
                .map(|(at, id)| (at.peek(), *id))
                .collect();
            built.sort_unstable();
            built
        }
    }

    #[test]
    fn the_source_runs_once_per_change_of_its_items_not_per_scroll() {
        let list = Fixed::new(labeled(0..1000));
        assert_eq!(list.runs.get(), 1);

        for step in 1..=50 {
            list.scroll_to(step as f32 * 20.0);
        }
        assert_eq!(list.runs.get(), 1, "fifty scrolls ran the source again");
        assert_eq!(
            list.built(),
            (48..58).map(|at| (at, at)).collect::<Vec<_>>(),
            "rows 50 to 55 are on screen, with two rows more on each side"
        );

        list.items.set(labeled(5000..6000));
        relayout_if_dirty();
        assert_eq!(list.runs.get(), 2, "new items ran it once more");
        assert_eq!(
            list.built(),
            (48..58).map(|at| (at, 5000 + at)).collect::<Vec<_>>(),
            "and the window was rebuilt from them"
        );
    }

    #[test]
    fn a_row_kept_built_far_outside_the_window_is_built_and_the_rows_between_are_not() {
        let list = Fixed::new(labeled(0..1000));
        let at =
            |list: &Fixed| -> Vec<usize> { list.built().into_iter().map(|(at, _)| at).collect() };
        assert_eq!(at(&list), (0..8).collect::<Vec<_>>());

        list.kept.set(vec![900, 5_000]);
        relayout_if_dirty();
        assert_eq!(
            at(&list),
            (0..8).chain([900]).collect::<Vec<_>>(),
            "row 900 is built beside the window, nothing between, and a key no row has is passed over"
        );

        list.kept.set(vec![4, 500]);
        list.scroll_to(10_000.0);
        assert_eq!(
            at(&list),
            [4].into_iter().chain(498..508).collect::<Vec<_>>(),
            "row 4 is built above the window, and row 500, on screen now, once"
        );

        list.kept.set(Vec::new());
        relayout_if_dirty();
        assert_eq!(at(&list), (498..508).collect::<Vec<_>>());
    }

    #[test]
    fn walking_a_hundred_thousand_rows_a_row_at_a_time_stays_quick() {
        let list = Fixed::new(labeled(0..100_000));
        let start = web_time::Instant::now();
        for step in 1..=300 {
            list.scroll_to(step as f32 * 20.0);
        }
        let took = start.elapsed();
        assert_eq!(list.runs.get(), 1);
        assert_eq!(list.built().first(), Some(&(298, 298)));
        assert!(
            took < std::time::Duration::from_millis(400),
            "300 one-row scrolls over 100 000 rows took {took:?}"
        );
    }
}

mod first_frame {
    use std::cell::Cell;
    use std::rc::Rc;

    use layout_core::LayoutStyle;
    use ui_tree::RenderNode;

    use super::super::*;
    use crate::canvas::Canvas;
    use crate::context::{reset_layout_runtime, set_surface_size};
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    fn built_before_layout(surface: geometry_core::Size) -> usize {
        reset_layout_runtime();
        set_surface_size(surface);
        let built = Rc::new(Cell::new(0));
        let counted = Rc::clone(&built);
        let (_scroll, _owned) = crate::OwnedBuild::run(|| {
            LayoutScrollArea::new_with(LayoutStyle::new().width(200.0), |viewport| {
                let list = VirtualList::new(
                    LayoutStyle::new().flex_column(),
                    VirtualRows::fixed(viewport, 20.0),
                    40.0,
                    || (0..100_000).collect::<Vec<usize>>(),
                    |item: &usize| *item,
                    move |_, _| {
                        counted.set(counted.get() + 1);
                        Ok(box_item(Canvas::new(
                            LayoutStyle::new().height(20.0),
                            |_| RenderNode::Empty,
                        )?))
                    },
                )?;
                Ok(box_item(list))
            })
            .unwrap()
        });
        built.get()
    }

    #[test]
    fn a_fixed_list_not_yet_laid_out_builds_a_surface_s_height_of_rows_and_every_row_without_a_surface_size()
     {
        assert_eq!(
            built_before_layout(geometry_core::Size::new(200.0, 100.0)),
            8,
            "the rows a surface's height shows and two more, not a hundred thousand"
        );
        assert_eq!(
            built_before_layout(geometry_core::Size::new(0.0, 0.0)),
            100_000,
            "no telling which rows show"
        );
    }
}

mod styled {
    use std::cell::RefCell;
    use std::rc::Rc;

    use layout_core::{AvailableSpace, LayoutStyle};
    use ui_tree::RenderNode;

    use super::super::*;
    use crate::canvas::Canvas;
    use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    /// The rows of 20 px a view of 100 px has built once laid out, the list styled by `style` and nothing built past the view.
    fn built_under(style: LayoutStyle) -> Result<Vec<usize>, LayoutError> {
        reset_layout_runtime();
        let live: Rc<RefCell<Vec<usize>>> = Rc::default();
        let building = Rc::clone(&live);
        let view = LayoutStyle::new().width(200.0).height(100.0);
        let (scroll, _built) = crate::OwnedBuild::run(|| {
            LayoutScrollArea::new_with(view, |viewport| {
                let list = VirtualList::new(
                    style,
                    VirtualRows::fixed(viewport, 20.0),
                    0.0,
                    || (0..1000).collect::<Vec<usize>>(),
                    |item: &usize| *item,
                    move |_, item| {
                        let item = item.peek();
                        building.borrow_mut().push(item);
                        let gone = Rc::clone(&building);
                        reactive_core::on_cleanup(move || {
                            gone.borrow_mut().retain(|row| *row != item);
                        });
                        Ok(box_item(Canvas::new(
                            LayoutStyle::new().height(20.0),
                            |_| RenderNode::Empty,
                        )?))
                    },
                )?;
                Ok(box_item(list))
            })
        });
        let scroll = scroll?;
        compute_layout(
            scroll.layout_node(),
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(100.0),
        )?;
        relayout_if_dirty();
        let mut built = live.borrow().clone();
        built.sort_unstable();
        Ok(built)
    }

    #[test]
    fn a_padded_list_builds_the_rows_that_show_under_its_padding() {
        let plain = built_under(LayoutStyle::column()).unwrap();
        let padded = built_under(LayoutStyle::column().pad_top(60.0)).unwrap();
        assert!(plain.contains(&4), "{plain:?}");
        assert!(padded.contains(&1) && !padded.contains(&4), "{padded:?}");
    }

    #[test]
    fn a_list_whose_style_would_put_room_between_its_rows_is_refused() {
        let refused = built_under(LayoutStyle::column().gap(8.0)).unwrap_err();
        assert!(
            matches!(
                refused,
                LayoutError::Idle {
                    declared: "gap",
                    on: "a virtual list",
                    ..
                }
            ),
            "{refused}"
        );
    }
}

mod resized {
    use std::cell::Cell;
    use std::rc::Rc;

    use layout_core::{AvailableSpace, JustifyContent, LayoutStyle};
    use ui_tree::RenderNode;

    use super::super::*;
    use crate::canvas::Canvas;
    use crate::container::Container;
    use crate::context::{compute_layout, reset_layout_runtime, set_surface_size};
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    const WIDTH: f32 = 200.0;

    /// A window resized shorter cuts a list at its foot where the next pass lays the list out, not where it stood before the window moved, so the rows that stay on screen are never built again.
    #[test]
    fn a_list_at_the_foot_of_a_window_resized_shorter_keeps_its_rows() {
        reset_layout_runtime();
        set_surface_size(geometry_core::Size::new(WIDTH, 200.0));
        let built = Rc::new(Cell::new(0));
        let counted = Rc::clone(&built);
        let scroll = LayoutScrollArea::new_with(LayoutStyle::new().height(40.0), |viewport| {
            let list = VirtualList::new(
                LayoutStyle::new().flex_column(),
                VirtualRows::fixed(viewport, 20.0),
                0.0,
                || (0..2).collect::<Vec<usize>>(),
                |item: &usize| *item,
                move |_, _| {
                    counted.set(counted.get() + 1);
                    Ok(box_item(Canvas::new(
                        LayoutStyle::new().height(20.0),
                        |_| RenderNode::Empty,
                    )?))
                },
            )?;
            Ok(box_item(list))
        })
        .unwrap();
        let page = Container::new(
            LayoutStyle::new()
                .flex_column()
                .justify(JustifyContent::END),
            vec![box_item(scroll)],
        )
        .unwrap();
        let lay_out = |height: f32| {
            compute_layout(
                page.layout_node(),
                AvailableSpace::Definite(WIDTH),
                AvailableSpace::Definite(height),
            )
            .unwrap();
        };
        lay_out(200.0);
        assert_eq!(built.get(), 2);

        set_surface_size(geometry_core::Size::new(WIDTH, 150.0));
        assert_eq!(built.get(), 2, "nothing is cut before the pass");
        lay_out(150.0);
        assert_eq!(built.get(), 2, "and the pass keeps both rows on screen");
    }
}

mod positional {
    use layout_core::{AvailableSpace, LayoutStyle};
    use reactive_core::{RwSignal, signal};

    use super::super::*;
    use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    #[derive(Clone, Copy)]
    enum Heights {
        Fixed,
        Measured,
    }

    fn label(
        _: ReadSignal<usize>,
        held: ReadSignal<&'static str>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        Ok(box_item(crate::Text::new(
            move || held.get().to_string(),
            LayoutStyle::new().height(20.0),
            || renderer_core::TextStyle::new(12.0, renderer_core::Color::BLACK),
        )?))
    }

    /// A keyless virtual list of labels, every one on screen, with the signal that feeds it.
    fn mounted(
        heights: Heights,
        labels: &[&'static str],
    ) -> (
        RwSignal<Vec<&'static str>>,
        ui_tree::SegmentRoot,
        crate::OwnedBuild,
    ) {
        reset_layout_runtime();
        let items = signal(labels.to_vec());
        let (root, built) = crate::OwnedBuild::run(|| {
            let scroll = LayoutScrollArea::new_with(
                LayoutStyle::new().width(200.0).height(200.0),
                |viewport| {
                    let source = move || items.get();
                    let list = match heights {
                        Heights::Fixed => VirtualList::positional(
                            LayoutStyle::new().flex_column(),
                            VirtualRows::fixed(viewport, 20.0),
                            40.0,
                            source,
                            label,
                        )?,
                        Heights::Measured => VirtualList::positional(
                            LayoutStyle::new().flex_column(),
                            VirtualRows::measured(viewport, 20.0),
                            40.0,
                            source,
                            label,
                        )?,
                    };
                    Ok(box_item(list))
                },
            )
            .unwrap();
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(200.0),
                AvailableSpace::Definite(200.0),
            )
            .unwrap();
            ui_tree::SegmentRoot::mount(scroll)
        });
        (items, root, built)
    }

    fn shown(root: &ui_tree::SegmentRoot) -> Vec<String> {
        relayout_if_dirty();
        let mut shown = Vec::new();
        renderer_core::for_each_with_matrix(&root.commands(), |command, _| {
            if let renderer_core::DrawCommand::Text { text, .. } = command {
                shown.push(text.to_string());
            }
        });
        shown
    }

    #[test]
    fn a_keyless_virtual_list_shows_its_rows_through_a_reorder_and_an_edit_in_place() {
        for heights in [Heights::Fixed, Heights::Measured] {
            let (items, root, _built) = mounted(heights, &["alpha", "beta", "gamma"]);
            assert_eq!(shown(&root), ["alpha", "beta", "gamma"]);

            items.set(vec!["gamma", "alpha", "beta"]);
            assert_eq!(shown(&root), ["gamma", "alpha", "beta"], "reordered");

            items.set(vec!["gamma", "delta", "epsilon"]);
            assert_eq!(
                shown(&root),
                ["gamma", "delta", "epsilon"],
                "edited in place"
            );
        }
    }

    #[test]
    fn an_edited_item_wakes_only_its_own_row() {
        for heights in [Heights::Fixed, Heights::Measured] {
            reset_layout_runtime();
            let items = signal((0..100u32).map(|at| (at, 0u32)).collect::<Vec<_>>());
            let runs: Rc<Cell<usize>> = Rc::default();
            let counted = Rc::clone(&runs);
            let row = move |_, held: ReadSignal<(u32, u32)>| {
                let counted = Rc::clone(&counted);
                effect(move || {
                    held.get();
                    counted.set(counted.get() + 1);
                });
                Ok(box_item(Container::new(
                    LayoutStyle::new().height(20.0),
                    vec![],
                )?))
            };
            let (scroll, _built) = crate::OwnedBuild::run(|| {
                let style = LayoutStyle::new().width(200.0).height(2_000.0);
                let scroll = LayoutScrollArea::new_with(style, |viewport| {
                    let source = move || items.get();
                    let list = match heights {
                        Heights::Fixed => VirtualList::positional(
                            LayoutStyle::column(),
                            VirtualRows::fixed(viewport, 20.0),
                            40.0,
                            source,
                            row,
                        )?,
                        Heights::Measured => VirtualList::positional(
                            LayoutStyle::column(),
                            VirtualRows::measured(viewport, 20.0),
                            40.0,
                            source,
                            row,
                        )?,
                    };
                    Ok(box_item(list))
                })
                .unwrap();
                compute_layout(
                    scroll.layout_node(),
                    AvailableSpace::Definite(200.0),
                    AvailableSpace::Definite(2_000.0),
                )
                .unwrap();
                scroll
            });
            relayout_if_dirty();
            assert!(runs.take() >= 100, "every row is on screen");

            items.update(|rows| rows[40].1 = 7);
            relayout_if_dirty();
            assert_eq!(runs.take(), 1);

            drop(scroll);
        }
    }
}

mod in_a_page {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use layout_core::{AvailableSpace, LayoutStyle};
    use reactive_core::{on_cleanup, signal};
    use ui_tree::RenderNode;

    use super::super::*;
    use crate::canvas::Canvas;
    use crate::context::{
        compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size,
    };
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    const ROWS: usize = 10_000;
    const ROW: f32 = 20.0;
    const PAGE: f32 = 200.0;

    /// A list of `ROWS` rows in a scroll with no height of its own, the one thing in a page `PAGE` px tall that scrolls, with the page's scroll and the rows built now.
    fn mounted() -> (
        LayoutScrollArea,
        ScrollViewport,
        Rc<RefCell<BTreeSet<usize>>>,
    ) {
        reset_layout_runtime();
        set_surface_size(geometry_core::Size::new(PAGE, PAGE));
        let live: Rc<RefCell<BTreeSet<usize>>> = Rc::default();
        let tracked = Rc::clone(&live);
        let mut page_scroll = None;
        let page = LayoutScrollArea::new_with(
            LayoutStyle::new().width(PAGE).height(PAGE),
            |page_viewport| {
                page_scroll = Some(page_viewport);
                let own = LayoutScrollArea::new_with(LayoutStyle::new(), |viewport| {
                    let list = VirtualList::new(
                        LayoutStyle::new().flex_column(),
                        VirtualRows::fixed(viewport, ROW),
                        2.0 * ROW,
                        || (0..ROWS).collect::<Vec<usize>>(),
                        |at: &usize| *at,
                        move |_, at| {
                            let at = at.peek();
                            tracked.borrow_mut().insert(at);
                            let gone = Rc::clone(&tracked);
                            on_cleanup(move || {
                                gone.borrow_mut().remove(&at);
                            });
                            Ok(box_item(Canvas::new(
                                LayoutStyle::new().height(ROW),
                                |_| RenderNode::Empty,
                            )?))
                        },
                    )?;
                    Ok(box_item(list))
                })?;
                Ok(box_item(own))
            },
        )
        .unwrap();
        compute_layout(
            page.layout_node(),
            AvailableSpace::Definite(PAGE),
            AvailableSpace::Definite(PAGE),
        )
        .unwrap();
        settle();
        (
            page,
            page_scroll.expect("the page builds its content"),
            live,
        )
    }

    fn settle() {
        for _ in 0..4 {
            relayout_if_dirty();
        }
    }

    #[test]
    fn a_list_whose_page_scrolls_builds_only_the_rows_the_page_shows_and_follows_the_page() {
        let (_page, page, live) = mounted();
        let built: Vec<usize> = live.borrow().iter().copied().collect();
        assert!(built.len() < 30, "{} rows built", built.len());
        assert_eq!(built.first(), Some(&0));

        page.scroll_to(0.0, 5_000.0 * ROW);
        settle();
        let built: Vec<usize> = live.borrow().iter().copied().collect();
        assert!(built.len() < 30, "{} rows built", built.len());
        assert!(
            built.contains(&5_000) && built.contains(&5_009),
            "{built:?}"
        );
        assert!(!built.contains(&0), "{built:?}");
    }

    #[test]
    fn neither_a_list_s_source_nor_its_row_runs_again_for_what_the_row_read_while_it_was_built() {
        reset_layout_runtime();
        set_surface_size(geometry_core::Size::new(PAGE, PAGE));
        let read = signal(0u32);
        let (listed, built) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (listing, building) = (Rc::clone(&listed), Rc::clone(&built));
        let _scroll = LayoutScrollArea::new_with(
            LayoutStyle::new().width(PAGE).height(PAGE),
            move |viewport| {
                Ok(box_item(VirtualList::new(
                    LayoutStyle::new().flex_column(),
                    VirtualRows::fixed(viewport, ROW),
                    0.0,
                    move || {
                        listing.set(listing.get() + 1);
                        vec![0u32]
                    },
                    |row| *row,
                    move |_, _| {
                        building.set(building.get() + 1);
                        read.get();
                        Ok(box_item(Canvas::new(
                            LayoutStyle::new().height(ROW),
                            |_| RenderNode::Empty,
                        )?))
                    },
                )?))
            },
        )
        .unwrap();
        read.set(1);
        read.set(2);
        assert_eq!((listed.get(), built.get()), (1, 1));
    }
}

mod of_either_kind {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use layout_core::{AvailableSpace, LayoutStyle, NodeId};
    use reactive_core::{RwSignal, on_cleanup, signal};
    use ui_tree::RenderNode;

    use super::super::*;
    use crate::OwnedBuild;
    use crate::canvas::Canvas;
    use crate::container::Container;
    use crate::context::{
        compute_layout, layout_signal, relayout_if_dirty, reset_layout_runtime, set_surface_size,
    };
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    const ROW: f32 = 20.0;
    const VIEW: f32 = 100.0;

    type Make = fn(ScrollViewport, f32) -> VirtualRows<u32>;

    const KINDS: [(&str, Make); 2] = [
        ("fixed", VirtualRows::fixed),
        ("measured", VirtualRows::measured),
    ];

    struct Mounted {
        _scroll: LayoutScrollArea,
        viewport: ScrollViewport,
        rows: VirtualRows<u32>,
        ids: RwSignal<Vec<u32>>,
        built: Rc<RefCell<BTreeMap<u32, NodeId>>>,
        _owned: OwnedBuild,
    }

    /// `count` rows, all of one height, under a header `header` px tall held at the top; every hundredth is the anchor `row-<its id>`.
    fn mounted(make: Make, count: u32, header: f32) -> Mounted {
        reset_layout_runtime();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let ids = signal((0..count).collect::<Vec<_>>());
        let built: Rc<RefCell<BTreeMap<u32, NodeId>>> = Rc::default();
        let tracked = Rc::clone(&built);
        let mut handed = None;
        let (scroll, owned) = OwnedBuild::run(|| {
            LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW).height(VIEW), |viewport| {
                let rows = make(viewport.clone(), ROW).under_header(header);
                handed = Some((viewport, rows.clone()));
                rows.page_anchors(move || {
                    let ids = ids.get().into_iter();
                    ids.filter(|id| id % 100 == 0)
                        .map(|id| (id, format!("row-{id}")))
                        .collect()
                });
                let list = VirtualList::new(
                    LayoutStyle::new().flex_column(),
                    rows,
                    2.0 * ROW,
                    move || ids.get(),
                    |id| *id,
                    move |_, id| {
                        let id = id.peek();
                        let row =
                            Canvas::new(LayoutStyle::new().height(ROW), |_| RenderNode::Empty)?;
                        tracked.borrow_mut().insert(id, row.layout_node());
                        let gone = Rc::clone(&tracked);
                        on_cleanup(move || {
                            gone.borrow_mut().remove(&id);
                        });
                        Ok(box_item(row))
                    },
                )?;
                let heading = LayoutStyle::new().height(header).shrink(0.0);
                let heading = heading.sticky().inset_top(0.0);
                let heading = Canvas::new(heading, |_| RenderNode::Empty)?;
                Ok(box_item(Container::new(
                    LayoutStyle::new().flex_column(),
                    vec![box_item(heading), box_item(list)],
                )?))
            })
            .unwrap()
        });
        compute_layout(
            scroll.layout_node(),
            AvailableSpace::Definite(VIEW),
            AvailableSpace::Definite(VIEW),
        )
        .unwrap();
        settle();
        let (viewport, rows) = handed.expect("the scroll built its content");
        Mounted {
            _scroll: scroll,
            viewport,
            rows,
            ids,
            built,
            _owned: owned,
        }
    }

    fn settle() {
        for _ in 0..8 {
            relayout_if_dirty();
        }
    }

    impl Mounted {
        fn built(&self) -> Vec<u32> {
            self.built.borrow().keys().copied().collect()
        }

        /// How far down the view row `id` is drawn.
        fn on_screen(&self, id: u32) -> f32 {
            let node = self.built.borrow()[&id];
            layout_signal(node)
                .expect("a built row is laid out")
                .get()
                .y
                - self.viewport.peek_offset().1
        }
    }

    #[test]
    fn the_handle_says_where_every_row_stands_built_or_not() {
        for (kind, make) in KINDS {
            let list = mounted(make, 1_000, 30.0);
            assert_eq!(list.rows.len(), 1_000, "{kind}");
            assert_eq!(list.rows.offset_of(0), 30.0, "{kind}: below the header");
            assert_eq!(list.rows.offset_of(700), 30.0 + 700.0 * ROW, "{kind}");
            assert_eq!(list.rows.height_of(700), ROW, "{kind}");
            assert_eq!(list.rows.row_at(30.0 + 700.5 * ROW), 700, "{kind}");
            assert_eq!(list.rows.row_at(10.0), 0, "{kind}: in the header");
            assert_eq!(list.rows.total_height(), 1_000.0 * ROW, "{kind}");
            assert!(list.rows.is_measured(0), "{kind}");
            assert_eq!(list.on_screen(0), 30.0, "{kind}: where it is drawn");
        }
    }

    #[test]
    fn what_reads_the_places_reads_them_again_as_rows_come_and_go() {
        for (kind, make) in KINDS {
            let list = mounted(make, 3, 0.0);
            let rows = list.rows.clone();
            let (seen, _watching) = OwnedBuild::run(|| {
                let seen = signal(Vec::new());
                effect(move || seen.set(rows.spans()));
                seen
            });
            assert_eq!(
                seen.peek(),
                [(0.0, ROW), (ROW, ROW), (2.0 * ROW, ROW)],
                "{kind}"
            );

            list.ids.set(vec![2, 0]);
            settle();
            assert_eq!(seen.peek(), [(0.0, ROW), (ROW, ROW)], "{kind}");

            list.ids.set(Vec::new());
            settle();
            assert_eq!(seen.peek(), [], "{kind}");
            assert!(list.rows.is_empty(), "{kind}");
        }
    }

    #[test]
    fn a_row_brought_into_view_stands_whole_in_it_below_the_header() {
        for (kind, make) in KINDS {
            let list = mounted(make, 1_000, 30.0);
            list.rows.go_to_index(700, RowAlign::Nearest, 0.0);
            settle();
            assert_eq!(list.on_screen(700), VIEW - ROW, "{kind}: from above");

            list.rows.go_to_index(3, RowAlign::Nearest, 0.0);
            settle();
            assert_eq!(list.on_screen(3), 30.0, "{kind}: from below");

            let before = list.viewport.peek_offset();
            list.rows.go_to_index(5, RowAlign::Nearest, 0.0);
            settle();
            assert_eq!(list.viewport.peek_offset(), before, "{kind}: already there");
        }
    }

    #[test]
    fn a_link_to_a_row_never_built_brings_it_to_the_top_of_the_view() {
        for (kind, make) in KINDS {
            let home = platform_core::LocationFormat::root().parse("/").unwrap();
            platform_core::receive_location_history(vec![home]);
            let list = mounted(make, 1_000, 30.0);
            assert!(!list.built().contains(&700), "{kind}");

            assert!(crate::link::follow_link(&platform_core::page_anchor(
                "row-700"
            )));
            settle();
            assert_eq!(list.on_screen(700), 30.0, "{kind}: below the header");
            crate::link::reader_moved();

            list.ids.update(|ids| ids.truncate(600));
            settle();
            assert!(
                !crate::link::has_page_anchor("row-700"),
                "{kind}: gone with its row"
            );
        }
    }

    #[test]
    fn the_rows_built_are_those_on_screen_and_the_overscan_s_on_each_side() {
        for (kind, make) in KINDS {
            let list = mounted(make, 1_000, 0.0);
            list.viewport.scroll_to(0.0, 500.0 * ROW);
            settle();
            assert_eq!(list.built(), (498..508).collect::<Vec<_>>(), "{kind}");
        }
    }

    #[test]
    fn only_a_list_of_rows_all_one_height_says_what_that_height_is() {
        let height = |make: Make| mounted(make, 10, 0.0).rows.row_height();
        assert_eq!(height(VirtualRows::fixed), Some(ROW));
        assert_eq!(height(VirtualRows::measured), None);
    }
}

mod lent {
    use std::cell::Cell;
    use std::rc::Rc;

    use layout_core::{AvailableSpace, LayoutStyle};
    use reactive_core::{RowSource, RwSignal, memo, on_cleanup, signal};

    use super::super::*;
    use crate::container::Container;
    use crate::context::{
        compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size,
    };
    use crate::layout_item::box_item;
    use crate::scroll_area::LayoutScrollArea;

    const COUNT: usize = 1000;
    /// Every row the view shows, copied a few times over on its way to being built.
    const FEW: usize = 40;

    /// An item that counts the times it is cloned, along with every other of its list.
    struct Counted {
        id: usize,
        title: &'static str,
        clones: Rc<Cell<usize>>,
    }

    impl Clone for Counted {
        fn clone(&self) -> Self {
            self.clones.set(self.clones.get() + 1);
            Self {
                clones: Rc::clone(&self.clones),
                ..*self
            }
        }
    }

    impl PartialEq for Counted {
        fn eq(&self, other: &Self) -> bool {
            (self.id, self.title) == (other.id, other.title)
        }
    }

    struct Listed {
        _scroll: LayoutScrollArea,
        items: RwSignal<Vec<Counted>>,
        clones: Rc<Cell<usize>>,
        shown: Rc<dyn Fn() -> Vec<(usize, &'static str)>>,
    }

    impl Listed {
        fn over<S: RowSource<Counted>>(source: impl FnOnce(RwSignal<Vec<Counted>>) -> S) -> Self {
            reset_layout_runtime();
            set_surface_size(geometry_core::Size::new(200.0, 200.0));
            let clones = Rc::new(Cell::new(0));
            let counted = |id| Counted {
                id,
                title: "as written",
                clones: Rc::clone(&clones),
            };
            let items = signal((0..COUNT).map(counted).collect::<Vec<_>>());
            let source = source(items);
            let built: Rc<RefCell<Vec<ReadSignal<Counted>>>> = Rc::default();
            let kept = Rc::clone(&built);
            let scroll = LayoutScrollArea::new_with(
                LayoutStyle::new().width(200.0).height(200.0),
                |viewport| {
                    Ok(box_item(VirtualList::new(
                        LayoutStyle::column(),
                        VirtualRows::fixed(viewport, 50.0),
                        0.0,
                        source,
                        |item: &Counted| item.id,
                        move |_, item| {
                            kept.borrow_mut().push(item);
                            let kept = Rc::clone(&kept);
                            on_cleanup(move || kept.borrow_mut().retain(|row| *row != item));
                            Ok(box_item(Container::new(LayoutStyle::new(), vec![])?))
                        },
                    )?))
                },
            )
            .unwrap();
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(200.0),
                AvailableSpace::Definite(200.0),
            )
            .unwrap();
            relayout_if_dirty();
            let shown = move || {
                let built = built.borrow();
                let said = built
                    .iter()
                    .map(|row| row.with(|item| (item.id, item.title)));
                said.collect()
            };
            Self {
                _scroll: scroll,
                items,
                clones,
                shown: Rc::new(shown),
            }
        }

        /// How many items are cloned by `change` and the frame that follows it.
        fn cloned_by(&self, change: impl FnOnce(&mut Vec<Counted>)) -> usize {
            self.clones.set(0);
            self.items.update(change);
            relayout_if_dirty();
            self.clones.get()
        }
    }

    #[test]
    fn an_edit_copies_the_item_edited_and_not_the_list() {
        let listed = Listed::over(|items| items);
        let cloned = listed.cloned_by(|items| items[1].title = "edited");
        assert!(cloned > 0 && cloned <= FEW, "{cloned} items copied");
        assert!((listed.shown)().contains(&(1, "edited")));
    }

    #[test]
    fn an_edit_off_screen_is_there_when_its_row_is_built() {
        let listed = Listed::over(|items| items);
        let cloned = listed.cloned_by(|items| items[900].title = "edited");
        assert!(cloned > 0 && cloned <= FEW, "{cloned} items copied");
        listed.cloned_by(|items| drop(items.drain(..900)));
        assert!((listed.shown)().contains(&(900, "edited")));
    }

    #[test]
    fn an_item_taken_out_or_moved_copies_none_of_the_others() {
        let listed = Listed::over(|items| items);
        for change in [
            |items: &mut Vec<Counted>| drop(items.remove(500)),
            |items: &mut Vec<Counted>| items.swap(10, 700),
            |items: &mut Vec<Counted>| items.reverse(),
        ] {
            let cloned = listed.cloned_by(change);
            assert!(cloned <= FEW, "{cloned} items copied");
        }
        assert!((listed.shown)().contains(&(COUNT - 1, "as written")));
    }

    fn follows_an_edit(listed: &Listed) {
        listed.cloned_by(|items| items[1].title = "edited");
        assert!((listed.shown)().contains(&(1, "edited")));
    }

    #[test]
    fn a_list_follows_a_memo_that_lends_its_items() {
        follows_an_edit(&Listed::over(|items| {
            memo(move || items.with(|items| items[1..].to_vec()))
        }));
    }

    #[test]
    fn a_list_follows_a_closure_that_returns_its_items() {
        follows_an_edit(&Listed::over(|items| {
            move || items.with(|items| items[1..].to_vec())
        }));
    }
}
