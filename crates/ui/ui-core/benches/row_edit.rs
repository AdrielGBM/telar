//! What one change of a list costs, from the write to the frame drawn again: an item edited, a row put before the ones on screen, a scroll by one row. The list with every row built clones every item at each edit, and the virtual one only the item edited; beyond that, a built row whose item stayed the same should cost no more than comparing it, and an item off screen in a virtual list builds and wakes no row.
//!
//! Each size is built only when a filter lets it run, so `row_edit/every_row_built/5000` measures it from a heap no other size has left.

use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::Arc;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use geometry_core::Size;
use layout_core::{AvailableSpace, LayoutError, LayoutStyle};
use reactive_core::{ReadSignal, RwSignal, signal};
use renderer_core::{Color, TextStyle};
use telar_ui_core::{
    LayoutItem, LayoutScrollArea, OwnedBuild, ReactiveList, ScrollViewport, Text, VirtualList,
    VirtualRows, box_item, compute_layout, init_surface_text_metrics, relayout_if_dirty,
    reset_layout_runtime, set_surface_size,
};
use ui_tree::SegmentRoot;

const WIDTH: f32 = 400.0;
const HEIGHT: f32 = 800.0;
const ROW: f32 = 20.0;

#[derive(Clone, PartialEq)]
struct Row {
    id: usize,
    title: String,
    detail: String,
}

fn row(id: usize) -> Row {
    Row {
        id,
        title: format!("Row {id}"),
        detail: format!("What row {id} says of itself"),
    }
}

fn line(held: ReadSignal<Row>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Text::new(
        move || held.with(|row| format!("{} {}", row.title, row.detail)),
        LayoutStyle::new().height(ROW),
        || TextStyle::new(12.0, Color::BLACK),
    )?))
}

/// A list on screen, with what a change of it is written to.
struct Listed {
    items: RwSignal<Vec<Row>>,
    viewport: Option<ScrollViewport>,
    root: SegmentRoot,
}

impl Listed {
    fn settle(&self) {
        relayout_if_dirty();
        black_box(self.root.commands().len());
    }
}

type Build = fn(RwSignal<Vec<Row>>, &RefCell<Option<ScrollViewport>>) -> Box<dyn LayoutItem>;

fn every_row_built(
    items: RwSignal<Vec<Row>>,
    _: &RefCell<Option<ScrollViewport>>,
) -> Box<dyn LayoutItem> {
    box_item(
        ReactiveList::new(
            LayoutStyle::column(),
            move || items.get(),
            |row| row.id,
            line,
        )
        .unwrap(),
    )
}

fn rows_on_screen_built(
    items: RwSignal<Vec<Row>>,
    scroll: &RefCell<Option<ScrollViewport>>,
) -> Box<dyn LayoutItem> {
    let style = LayoutStyle::new().width(WIDTH).height(HEIGHT);
    box_item(
        LayoutScrollArea::new_with(style, |viewport| {
            scroll.replace(Some(viewport.clone()));
            Ok(box_item(VirtualList::new(
                LayoutStyle::column(),
                VirtualRows::fixed(viewport, ROW),
                4.0 * ROW,
                items,
                |row| row.id,
                |_, held| line(held),
            )?))
        })
        .unwrap(),
    )
}

fn bench_change(
    c: &mut Criterion,
    name: &str,
    counts: &[usize],
    list: Build,
    change: fn(&Listed, usize, usize),
) {
    let mut group = c.benchmark_group(name);
    for &count in counts {
        group.throughput(Throughput::Elements(count as u64));
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            init_surface_text_metrics(Arc::new(renderer_text::ShaperMetrics));
            reset_layout_runtime();
            set_surface_size(Size::new(WIDTH, HEIGHT));
            let (listed, _built) = OwnedBuild::run(|| {
                let items = signal((0..count).map(row).collect());
                let viewport = Rc::new(RefCell::new(None));
                let list = list(items, &viewport);
                compute_layout(
                    list.layout_node(),
                    AvailableSpace::Definite(WIDTH),
                    AvailableSpace::Definite(HEIGHT),
                )
                .unwrap();
                Listed {
                    items,
                    viewport: viewport.take(),
                    root: SegmentRoot::mount(list),
                }
            });
            listed.settle();
            if let Some(viewport) = &listed.viewport {
                viewport.scroll_to(0.0, ROW * (count / 2) as f32);
                listed.settle();
            }
            let mut turn = 0;
            b.iter(|| {
                turn += 1;
                change(&listed, count, turn);
                listed.settle();
            });
        });
    }
    group.finish();
}

fn edit(listed: &Listed, _: usize, turn: usize) {
    listed
        .items
        .update(|rows| rows[3].title = format!("Edit {turn}"));
}

/// One row comes in at the top and another goes from the end, so the list stays as long as it was.
fn put_before(listed: &Listed, count: usize, turn: usize) {
    listed.items.update(|rows| {
        rows.pop();
        rows.insert(0, row(count + turn));
    });
}

fn scroll(listed: &Listed, count: usize, turn: usize) {
    let middle = ROW * (count / 2) as f32;
    let viewport = listed.viewport.as_ref().expect("a list in a scroll");
    viewport.scroll_to(0.0, middle + ROW * (turn % 40) as f32);
}

fn bench_every_row_built(c: &mut Criterion) {
    bench_change(
        c,
        "row_edit/every_row_built",
        &[100, 1_000, 5_000],
        every_row_built,
        edit,
    );
}

fn bench_rows_on_screen_built(c: &mut Criterion) {
    bench_change(
        c,
        "row_edit/rows_on_screen_built",
        &[1_000, 10_000, 100_000],
        rows_on_screen_built,
        edit,
    );
}

fn bench_row_put_before(c: &mut Criterion) {
    bench_change(
        c,
        "row_put_before/rows_on_screen_built",
        &[1_000, 10_000],
        rows_on_screen_built,
        put_before,
    );
}

fn bench_scroll(c: &mut Criterion) {
    bench_change(
        c,
        "row_scroll/rows_on_screen_built",
        &[1_000, 10_000],
        rows_on_screen_built,
        scroll,
    );
}

criterion_group!(
    benches,
    bench_every_row_built,
    bench_rows_on_screen_built,
    bench_row_put_before,
    bench_scroll
);
criterion_main!(benches);
