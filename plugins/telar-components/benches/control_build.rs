//! What a screen of controls costs to build, lay out, draw and dispose: a `button` handed a literal, a constant of its own, a reading and a handler, as a row of a list or a toolbar is, and a `table` whose every cell is a reading.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::testing::{lay_out, scoped};
use telar::{
    ComponentList, Container, LayoutItem, LayoutStyle, Reactive, Size, Tone, batch, box_item,
    relayout_if_dirty, signal,
};
use telar_components::{
    ButtonProps, CellProps, RowContent, TableColumnProps, TableContent, TableProps, TableRowProps,
    button, cell, table, table_column, table_row,
};

const SURFACE: Size = Size::new(800.0, 600.0);

fn buttons(count: usize) -> Box<dyn LayoutItem> {
    let busy = signal(false);
    let presses = signal(0usize);
    let held = (0..count)
        .map(|_| {
            let props = ButtonProps::props()
                .label("Save")
                .tone(Tone::Accent)
                .disabled(busy)
                .on_press(move |_| presses.update(|presses| *presses += 1));
            box_item(button(props.build()).unwrap())
        })
        .collect();
    box_item(Container::new(LayoutStyle::column(), held).unwrap())
}

const COLUMNS: [&str; 3] = ["name", "size", "kind"];

fn rows(count: usize) -> Box<dyn LayoutItem> {
    let ids = signal((0..count).collect::<Vec<_>>());
    let content: TableContent<usize, &'static str> = markup(move |table| {
        for id in COLUMNS {
            let column = TableColumnProps::props().key(id).label(id);
            MarkupCall::call(table, column.build(), table_column)?;
        }
        MarkupEach::each(
            table,
            move || ids.get(),
            |id: &usize| *id,
            |rows, id| {
                let cells: RowContent<_, _> = markup(move |cells| {
                    for (at, column) in COLUMNS.into_iter().enumerate() {
                        let said = Reactive::of(move || (id.get() + at).to_string());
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
    });
    box_item(table(TableProps::props().children(content).label("Rows").build()).unwrap())
}

fn bench_build(c: &mut Criterion, name: &str, build: fn(usize) -> Box<dyn LayoutItem>) {
    let mut group = c.benchmark_group(name);
    group.sample_size(20);
    for count in [100usize, 1_000] {
        group.throughput(Throughput::Elements(count as u64));
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            telar::testing::install_test_face();
            telar::backend::set_surface_size(SURFACE);
            telar::reset_layout_runtime();
            b.iter(|| {
                let tree = scoped(|| {
                    batch(|| {
                        let item = build(count);
                        lay_out(item.layout_node(), SURFACE.width, SURFACE.height);
                        ComponentList::new(item)
                    })
                });
                relayout_if_dirty();
                black_box(tree.commands().len());
            });
        });
    }
    group.finish();
}

fn bench_buttons(c: &mut Criterion) {
    bench_build(c, "control_build/buttons", buttons);
}

fn bench_table(c: &mut Criterion) {
    bench_build(c, "control_build/table_rows", rows);
}

criterion_group!(benches, bench_buttons, bench_table);
criterion_main!(benches);
