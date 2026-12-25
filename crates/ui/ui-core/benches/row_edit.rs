//! What one edited item of a list costs, from the write to the frame drawn again. The source clones every item at each edit in both lists; beyond that, a built row whose item stayed the same should cost no more than comparing it, and an item off screen in a virtual list builds and wakes no row.

use std::hint::black_box;
use std::sync::Arc;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use geometry_core::Size;
use layout_core::{AvailableSpace, LayoutError, LayoutStyle};
use reactive_core::{ReadSignal, RwSignal, signal};
use renderer_core::{Color, TextStyle};
use telar_ui_core::{
    LayoutItem, LayoutScrollArea, OwnedBuild, ReactiveList, Text, VirtualList, box_item,
    compute_layout, init_surface_text_metrics, relayout_if_dirty, reset_layout_runtime,
    set_surface_size,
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

fn rows(count: usize) -> Vec<Row> {
    (0..count)
        .map(|id| Row {
            id,
            title: format!("Row {id}"),
            detail: format!("What row {id} says of itself"),
        })
        .collect()
}

fn line(held: ReadSignal<Row>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Text::new(
        move || held.with(|row| format!("{} {}", row.title, row.detail)),
        LayoutStyle::new().height(ROW),
        || TextStyle::new(12.0, Color::BLACK),
    )?))
}

fn every_row_built(items: RwSignal<Vec<Row>>) -> Box<dyn LayoutItem> {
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

fn rows_on_screen_built(items: RwSignal<Vec<Row>>) -> Box<dyn LayoutItem> {
    let style = LayoutStyle::new().width(WIDTH).height(HEIGHT);
    box_item(
        LayoutScrollArea::new_with(style, |viewport| {
            Ok(box_item(VirtualList::positional(
                LayoutStyle::column(),
                viewport,
                ROW,
                4,
                move || items.get(),
                |_, held| line(held),
            )?))
        })
        .unwrap(),
    )
}

fn bench_edit(
    c: &mut Criterion,
    name: &str,
    counts: &[usize],
    list: fn(RwSignal<Vec<Row>>) -> Box<dyn LayoutItem>,
) {
    init_surface_text_metrics(Arc::new(renderer_text::ShaperMetrics));
    let mut group = c.benchmark_group(name);
    for &count in counts {
        reset_layout_runtime();
        set_surface_size(Size::new(WIDTH, HEIGHT));
        let ((items, root), _built) = OwnedBuild::run(|| {
            let items = signal(rows(count));
            let list = list(items);
            compute_layout(
                list.layout_node(),
                AvailableSpace::Definite(WIDTH),
                AvailableSpace::Definite(HEIGHT),
            )
            .unwrap();
            (items, SegmentRoot::mount(list))
        });
        relayout_if_dirty();
        group.throughput(Throughput::Elements(count as u64));
        let mut edits = 0u64;
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, _| {
            b.iter(|| {
                edits += 1;
                items.update(|rows| rows[3].title = format!("Edit {edits}"));
                relayout_if_dirty();
                black_box(root.commands().len());
            });
        });
        drop(root);
    }
    group.finish();
}

fn bench_every_row_built(c: &mut Criterion) {
    bench_edit(
        c,
        "row_edit/every_row_built",
        &[100, 1_000, 5_000],
        every_row_built,
    );
}

fn bench_rows_on_screen_built(c: &mut Criterion) {
    bench_edit(
        c,
        "row_edit/rows_on_screen_built",
        &[1_000, 10_000, 100_000],
        rows_on_screen_built,
    );
}

criterion_group!(benches, bench_every_row_built, bench_rows_on_screen_built);
criterion_main!(benches);
