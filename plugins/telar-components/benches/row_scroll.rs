//! What a long `list`, `tree_view` and `table` cost to open, a screenful of their rows built, laid out and drawn, and to go through, a screenful of rows leaving as another is built in its place.

use std::cell::Cell;
use std::collections::HashSet;
use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::testing::{Scoped, lay_out, scoped};
use telar::{
    ComponentList, LayoutItem, Reactive, RowAlign, Size, batch, relayout_if_dirty,
    reset_layout_runtime, signal,
};
use telar_components::{
    CellProps, GroupProps, ItemProps, ListProps, RowContent, RowsHandle, Selection,
    TableColumnProps, TableProps, TableRowProps, TreeNode, TreeViewProps, cell, group, item, list,
    table, table_column, table_row, tree_view,
};

const SURFACE: Size = Size::new(800.0, 600.0);
const ROWS: usize = 1_000;
const COLUMNS: [&str; 3] = ["name", "size", "kind"];

fn listed(handle: RowsHandle<usize>) -> Box<dyn LayoutItem> {
    let ids = signal((0..ROWS).collect::<Vec<_>>());
    let rows = markup(move |rows| {
        MarkupEach::each(
            rows,
            move || ids.get(),
            |id: &usize| *id,
            |rows, id| {
                let row = ItemProps::props()
                    .label(Reactive::of(move || format!("Asset {}", id.get())))
                    .detail(Reactive::of(move || id.get().to_string()));
                MarkupCall::call(rows, row.build(), item)
            },
            0.0,
        )
    });
    let props = ListProps::props()
        .children(rows)
        .handle(handle)
        .label("Assets");
    list(props.build()).unwrap()
}

fn grouped(handle: RowsHandle<usize>) -> Box<dyn LayoutItem> {
    let starts = signal((0..ROWS).step_by(10).collect::<Vec<_>>());
    let rows = markup(move |rows| {
        MarkupEach::each(
            rows,
            move || starts.get(),
            |start: &usize| ROWS + *start,
            |rows, start| {
                let held = markup(move |rows| {
                    let ids = move || (start.get()..start.get() + 10).collect::<Vec<_>>();
                    MarkupEach::each(
                        rows,
                        ids,
                        |id: &usize| *id,
                        |rows, id| {
                            let row = ItemProps::props()
                                .label(Reactive::of(move || format!("Asset {}", id.get())));
                            MarkupCall::call(rows, row.build(), item)
                        },
                        0.0,
                    )
                });
                let named = GroupProps::props()
                    .label(Reactive::of(move || format!("From {}", start.get())))
                    .children(held);
                MarkupCall::call(rows, named.build(), group)
            },
            0.0,
        )
    });
    let props = ListProps::props()
        .children(rows)
        .handle(handle)
        .label("Assets");
    list(props.build()).unwrap()
}

fn branching(handle: RowsHandle<usize>) -> Box<dyn LayoutItem> {
    let branches = (0..ROWS).step_by(10).map(|start| {
        let held = (start + 1..start + 10)
            .map(|id| TreeNode::new(id, format!("Asset {id}")).with_detail(id.to_string()));
        TreeNode::new(start, format!("From {start}")).with_children(held)
    });
    let open = (0..ROWS).step_by(10).collect::<HashSet<_>>();
    let props = TreeViewProps::props()
        .items(branches.collect::<Vec<_>>())
        .expanded(signal(open))
        .handle(handle)
        .label("Assets");
    tree_view(props.build()).unwrap()
}

fn gridded(handle: RowsHandle<usize>) -> Box<dyn LayoutItem> {
    let ids = signal((0..ROWS).collect::<Vec<_>>());
    let content = markup(move |table| {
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
    let chosen: Selection<usize> = signal(None).into();
    let props = TableProps::props()
        .children(content)
        .selection(chosen)
        .handle(handle)
        .label("Assets");
    table(props.build()).unwrap()
}

type Build = fn(RowsHandle<usize>) -> Box<dyn LayoutItem>;

fn opened(build: Build) -> (RowsHandle<usize>, Scoped<ComponentList>) {
    let made = Cell::new(None);
    let tree = scoped(|| {
        batch(|| {
            let handle = RowsHandle::new();
            made.set(Some(handle));
            let item = build(handle);
            lay_out(item.layout_node(), SURFACE.width, SURFACE.height);
            ComponentList::new(item)
        })
    });
    relayout_if_dirty();
    black_box(tree.commands().len());
    (made.take().expect("the rows were built"), tree)
}

fn fresh() {
    telar::testing::install_test_face();
    telar::backend::set_surface_size(SURFACE);
    reset_layout_runtime();
}

const LISTS: [(&str, Build); 4] = [
    ("list", listed),
    ("grouped_list", grouped),
    ("tree", branching),
    ("grid", gridded),
];

fn bench_open(c: &mut Criterion) {
    let mut group = c.benchmark_group("row_scroll/open");
    for (name, build) in LISTS {
        group.bench_function(name, |b| {
            fresh();
            b.iter(|| opened(build));
        });
    }
    group.finish();
}

fn bench_page(c: &mut Criterion) {
    let mut group = c.benchmark_group("row_scroll/page");
    for (name, build) in LISTS {
        group.bench_function(name, |b| {
            fresh();
            let (handle, tree) = opened(build);
            let mut far = false;
            b.iter(|| {
                far = !far;
                handle.go_to(&if far { ROWS / 2 } else { 0 }, RowAlign::Start, 0.0);
                relayout_if_dirty();
                black_box(tree.commands().len());
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_open, bench_page);
criterion_main!(benches);
