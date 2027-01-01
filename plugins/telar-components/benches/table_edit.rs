//! What one cell edited in a `table` read rather than walked, every row of it built, costs from the write to the frame drawn again: the text of that cell drawn anew, and nothing read, placed or sorted for the rows that stayed the same.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::testing::{lay_out, scoped};
use telar::{ComponentList, Reactive, RwSignal, Size, SortDirection, relayout_if_dirty, signal};
use telar_components::{
    CellProps, RowContent, TableColumnProps, TableContent, TableProps, TableRowProps, TableSort,
    cell, table, table_column, table_row,
};

const SURFACE: Size = Size::new(800.0, 600.0);
const COLUMNS: [&str; 3] = ["name", "size", "kind"];

#[derive(Clone, PartialEq)]
struct Asset {
    id: usize,
    said: [String; 3],
}

fn assets(count: usize) -> Vec<Asset> {
    (0..count)
        .map(|id| Asset {
            id,
            said: [format!("Asset {id:05}"), id.to_string(), "Mesh".into()],
        })
        .collect()
}

fn listed(assets: RwSignal<Vec<Asset>>) -> TableContent<usize, &'static str> {
    markup(move |table| {
        for id in COLUMNS {
            let column = TableColumnProps::props().key(id).label(id).sortable(true);
            MarkupCall::call(table, column.build(), table_column)?;
        }
        MarkupEach::each(
            table,
            move || assets.get(),
            |asset: &Asset| asset.id,
            |rows, asset| {
                let cells: RowContent<_, _> = markup(move |cells| {
                    for (at, column) in COLUMNS.into_iter().enumerate() {
                        let said = Reactive::of(move || asset.with(|asset| asset.said[at].clone()));
                        let props = CellProps::props().column(column).text(said);
                        MarkupCall::call(cells, props.build(), cell)?;
                    }
                    Ok(())
                });
                let row = TableRowProps::props().children(cells);
                MarkupCall::call(rows, row.build(), table_row)
            },
            0.0,
        )
    })
}

fn bench_edit(c: &mut Criterion, name: &str, sorted_by: Option<&'static str>) {
    let mut group = c.benchmark_group(name);
    for count in [250usize, 500, 1_000, 2_000] {
        group.throughput(Throughput::Elements(count as u64));
        // Built only for the size a filter lets run, so one measured alone starts from a heap no other size has left.
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            telar::testing::install_test_face();
            telar::backend::set_surface_size(SURFACE);
            telar::reset_layout_runtime();
            let assets = signal(assets(count));
            let sort = signal(Vec::from_iter(sorted_by.map(|column| TableSort {
                column,
                direction: SortDirection::Ascending,
            })));
            let tree = scoped(|| {
                let props = TableProps::props()
                    .children(listed(assets))
                    .sort(sort)
                    .label("Assets");
                let item = table(props.build()).unwrap();
                lay_out(item.layout_node(), SURFACE.width, SURFACE.height);
                ComponentList::new(item)
            });
            relayout_if_dirty();
            black_box(tree.commands().len());
            let mut edits = 0u64;
            b.iter(|| {
                edits += 1;
                assets.update(|assets| assets[3].said[1] = edits.to_string());
                relayout_if_dirty();
                black_box(tree.commands().len());
            });
        });
    }
    group.finish();
}

fn bench_unsorted(c: &mut Criterion) {
    bench_edit(c, "table_edit/unsorted", None);
}

fn bench_another_column_sorted(c: &mut Criterion) {
    bench_edit(c, "table_edit/another_column_sorted", Some("name"));
}

fn bench_its_column_sorted(c: &mut Criterion) {
    bench_edit(c, "table_edit/its_column_sorted", Some("size"));
}

criterion_group!(
    benches,
    bench_unsorted,
    bench_another_column_sorted,
    bench_its_column_sorted
);
criterion_main!(benches);
