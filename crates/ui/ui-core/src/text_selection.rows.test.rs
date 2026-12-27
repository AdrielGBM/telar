use std::cell::Cell;
use std::rc::Rc;

use layout_core::LayoutStyle;
use platform_core::NamedKey;
use reactive_core::{RwSignal, signal};

use super::Selectable;
use super::tests::{Page, SHIFT, fresh, paragraph_saying};
use crate::container::Container;
use crate::layout_item::box_item;
use crate::scroll_area::{LayoutScrollArea, ScrollViewport};
use crate::virtual_list::{VirtualList, VirtualRows};

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;

/// A selectable list of numbered lines, ten to a view, whose rows are only built around the view.
pub(super) struct Log {
    pub(super) page: Page,
    viewport: ScrollViewport,
    rows: VirtualRows<u32>,
    ids: RwSignal<Vec<u32>>,
    built: Rc<Cell<usize>>,
}

pub(super) fn line(id: u32) -> String {
    format!("Line {id}")
}

impl Log {
    fn new(count: u32, says: impl FnOnce(&VirtualRows<u32>, RwSignal<Vec<u32>>)) -> Self {
        Self::within(count, |list| list, says)
    }

    /// One whose list is in a box, as `around` makes it.
    pub(super) fn within(
        count: u32,
        around: impl FnOnce(Container) -> Container,
        says: impl FnOnce(&VirtualRows<u32>, RwSignal<Vec<u32>>),
    ) -> Self {
        fresh();
        let ids = signal((0..count).collect::<Vec<u32>>());
        let built: Rc<Cell<usize>> = Rc::default();
        let counted = Rc::clone(&built);
        let mut handed = None;
        let style = LayoutStyle::new().width(300.0).height(VIEW);
        let scroll = LayoutScrollArea::new_with(style, |viewport| {
            let rows = VirtualRows::fixed(viewport.clone(), ROW);
            says(&rows, ids);
            handed = Some((viewport, rows.clone()));
            let list = VirtualList::new(
                LayoutStyle::column(),
                rows,
                0.0,
                move || ids.get(),
                |id: &u32| *id,
                move |_, id| {
                    counted.set(counted.get() + 1);
                    let style = LayoutStyle::new().height(ROW).shrink(0.0);
                    paragraph_saying(move || line(id.get()), style)
                },
            )?;
            let held = Container::new(LayoutStyle::column(), vec![box_item(list)])?;
            Ok(box_item(around(held)))
        })
        .unwrap()
        .selectable(|| true);
        let page = Page::new(scroll);
        let (viewport, rows) = handed.expect("the scroll built its content");
        let mut log = Self {
            page,
            viewport,
            rows,
            ids,
            built,
        };
        log.settle();
        log
    }

    /// One whose rows say what they copy: the words they show.
    fn copying(count: u32) -> Self {
        Self::new(count, |rows, ids| {
            rows.copies(move || ids.get().into_iter().map(|id| (id, line(id))).collect());
        })
    }

    pub(super) fn settle(&mut self) {
        for _ in 0..8 {
            self.page.settle();
        }
    }

    fn scroll_to_row(&mut self, row: usize) {
        self.viewport.scroll_to(0.0, self.rows.offset_of(row));
        self.settle();
    }

    fn middle_of(&self, row: usize) -> f32 {
        self.rows.offset_of(row) - self.viewport.peek_offset().1 + ROW / 2.0
    }

    pub(super) fn start_of(&self, row: usize) -> (f32, f32) {
        (0.5, self.middle_of(row))
    }

    fn end_of(&self, row: usize) -> (f32, f32) {
        (200.0, self.middle_of(row))
    }

    fn copied(&mut self) -> Vec<String> {
        let copied = self.page.copied().unwrap_or_default();
        copied.lines().map(str::to_string).collect()
    }
}

fn lines(ids: impl IntoIterator<Item = u32>) -> Vec<String> {
    ids.into_iter().map(line).collect()
}

#[test]
fn a_selection_stretched_to_a_row_far_below_copies_every_row_between() {
    let mut log = Log::copying(1000);
    log.page.click(log.start_of(3));
    log.scroll_to_row(900);
    log.built.set(0);

    log.page.shift_click(log.end_of(900));

    assert_eq!(log.copied(), lines(3..=900));
    log.scroll_to_row(0);
    log.page.shift_click(log.end_of(4));
    assert_eq!(log.copied(), lines(3..=4), "it still starts where it did");
}

#[test]
fn all_of_a_long_list_is_selected_and_copied_without_building_it() {
    let mut log = Log::copying(10_000);
    log.page.click(log.start_of(0));
    log.built.set(0);

    log.page.chord('a');
    log.settle();

    assert_eq!(log.copied(), lines(0..10_000));
    assert_eq!(log.built.get(), 0);
}

#[test]
fn a_row_taken_out_while_the_selection_starts_in_it_hands_its_place_to_the_next() {
    let mut log = Log::copying(1000);
    log.page.click(log.start_of(3));
    log.scroll_to_row(900);
    log.page.shift_click(log.end_of(900));

    log.ids.update(|ids| ids.retain(|id| *id != 3));
    log.settle();

    assert_eq!(log.copied(), lines(4..=900));
}

#[test]
fn a_row_taken_whole_copies_what_the_list_says_and_one_cut_short_what_it_shows() {
    let mut log = Log::new(100, |rows, ids| {
        rows.copies(move || {
            let ids = ids.get().into_iter();
            ids.map(|id| (id, format!("{id}\tDone"))).collect()
        });
    });

    log.page.drag(log.start_of(1), log.end_of(2));
    assert_eq!(log.copied(), ["1\tDone", "2\tDone"]);

    log.page.holding(SHIFT, |page| {
        page.key(platform_core::Key::Named(NamedKey::ArrowLeft), SHIFT)
    });
    assert_eq!(log.copied(), ["1\tDone", "Line "]);
}

#[test]
fn a_row_the_list_says_nothing_of_copies_nothing() {
    let mut log = Log::new(100, |rows, ids| {
        rows.copies(move || {
            let ids = ids.get().into_iter().filter(|id| id % 2 == 0);
            ids.map(|id| (id, line(id))).collect()
        });
    });

    log.page.click(log.start_of(0));
    log.page.chord('a');

    assert_eq!(log.copied(), lines((0..100).step_by(2)));
}

/// Taking everything ends in a row that is nowhere on screen, and a caret key goes on from there.
#[test]
fn a_caret_key_moves_an_end_that_is_in_a_row_scrolled_away() {
    let mut log = Log::copying(1000);
    log.page.click(log.start_of(0));
    log.page.chord('a');

    log.page.shifted(NamedKey::Home);
    log.settle();
    log.page.shifted(NamedKey::ArrowLeft);
    log.settle();

    assert_eq!(log.copied(), lines(0..=998));
}

#[test]
fn rows_of_a_list_that_does_not_say_what_they_copy_are_taken_only_while_built() {
    let mut log = Log::new(1000, |_, _| {});
    log.page.click(log.start_of(0));

    log.page.chord('a');

    let copied = log.copied();
    assert!((10..20).contains(&copied.len()), "copied {}", copied.len());
    assert_eq!(copied, lines(0..copied.len() as u32));
}
