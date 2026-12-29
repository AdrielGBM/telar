use telar::__markup::{MarkupCall, MarkupEach};
use telar::testing::{Scoped, lay_out};
use telar::{
    AccessNode, ComponentList, LayoutError, LayoutItem, RowAlign, focus::Role, relayout_if_dirty,
    signal,
};

use crate::{
    CellProps, ItemProps, ListProps, RowsHandle, Selection, TableColumnProps, TableProps,
    TableRowProps, TreeNode, TreeViewProps, cell, item, list, table, table_column, table_row,
    tree_view,
};

const COUNT: usize = 2_000;
const VIEW: f32 = 300.0;

type Built = Result<Box<dyn LayoutItem>, LayoutError>;

struct Case {
    what: &'static str,
    row: Role,
    build: fn(RowsHandle<usize>, telar::RwSignal<Option<usize>>) -> Built,
}

const CASES: [Case; 5] = [
    Case {
        what: "a list",
        row: Role::Option,
        build: |rows, chosen| {
            let children = telar::__markup::markup(move |sink| {
                MarkupEach::each(
                    sink,
                    || (0..COUNT).collect::<Vec<_>>(),
                    |at| *at,
                    |sink, at| {
                        let row = ItemProps::props().label(said(at.peek())).build();
                        MarkupCall::call(sink, row, item)
                    },
                    0.0,
                )
            });
            list(
                ListProps::props()
                    .children(children)
                    .selection(Selection::from(chosen))
                    .handle(rows)
                    .label("Rows")
                    .build(),
            )
        },
    },
    Case {
        what: "a grid",
        row: Role::GridCell,
        build: |rows, chosen| {
            table(
                TableProps::props()
                    .children(columned(false))
                    .selection(Selection::from(chosen))
                    .handle(rows)
                    .label("Rows")
                    .build(),
            )
        },
    },
    Case {
        what: "a grid whose cells wrap",
        row: Role::GridCell,
        build: |rows, chosen| {
            table(
                TableProps::props()
                    .children(columned(true))
                    .selection(Selection::from(chosen))
                    .handle(rows)
                    .label("Rows")
                    .build(),
            )
        },
    },
    Case {
        what: "a table",
        row: Role::Cell,
        build: |rows, _| {
            table(
                TableProps::props()
                    .children(columned(false))
                    .handle(rows)
                    .label("Rows")
                    .build(),
            )
        },
    },
    Case {
        what: "a tree",
        row: Role::TreeItem,
        build: |rows, chosen| {
            let nodes: Vec<TreeNode<usize>> =
                (0..COUNT).map(|at| TreeNode::new(at, said(at))).collect();
            tree_view(
                TreeViewProps::props()
                    .items(nodes)
                    .selection(chosen)
                    .handle(rows)
                    .label("Rows")
                    .build(),
            )
        },
    },
];

fn said(at: usize) -> String {
    format!("Row {at}")
}

fn columned(wrap: bool) -> crate::TableContent<usize, &'static str> {
    telar::__markup::markup(move |sink| {
        let column = TableColumnProps::props().key("name").label("Name");
        MarkupCall::call(sink, column.wrap(wrap).build(), table_column)?;
        MarkupEach::each(
            sink,
            || (0..COUNT).collect::<Vec<_>>(),
            |at| *at,
            |sink, at| {
                let cells = telar::__markup::markup(move |cells| {
                    let text = CellProps::props()
                        .column("name")
                        .text(said(at.peek()))
                        .build();
                    MarkupCall::call(cells, text, cell)
                });
                let row = TableRowProps::props().children(cells).build();
                MarkupCall::call(sink, row, table_row)
            },
            0.0,
        )
    })
}

struct Mounted {
    tree: Scoped<ComponentList>,
    chosen: telar::RwSignal<Option<usize>>,
    row: Role,
}

impl Mounted {
    fn new(case: &Case, rows: RowsHandle<usize>) -> Self {
        let chosen = signal(None);
        let tree = telar::testing::scoped(|| {
            let built = (case.build)(rows, chosen).unwrap();
            lay_out(built.layout_node(), 240.0, VIEW);
            ComponentList::new(built)
        });
        let mounted = Self {
            tree,
            chosen,
            row: case.row.clone(),
        };
        mounted.settle();
        mounted
    }

    fn settle(&self) {
        for _ in 0..8 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn row(&self, at: usize) -> Option<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == self.row && node.name == said(at))
    }

    fn assert_at_the_bottom(&self, at: usize, what: &str) {
        let row = self.row(at).unwrap_or_else(|| panic!("{what}: row {at}"));
        assert!(
            (row.rect.y + row.rect.height - VIEW).abs() <= 1.0,
            "{what}: {:?}",
            row.rect
        );
    }
}

fn fresh() -> RowsHandle<usize> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    RowsHandle::new()
}

#[test]
fn one_handle_brings_a_row_of_any_collection_into_view_and_leaves_focus_and_selection_alone() {
    for case in &CASES {
        let rows = fresh();
        let mounted = Mounted::new(case, rows);
        rows.go_to(&1_500, RowAlign::End, 0.0);
        mounted.settle();
        mounted.assert_at_the_bottom(1_500, case.what);
        assert_eq!(mounted.chosen.get(), None, "{}", case.what);
        assert_eq!(telar::focus::current(), None, "{}", case.what);
    }
}

#[test]
fn a_row_asked_for_before_the_collection_is_on_screen_is_where_it_opens() {
    for case in &CASES {
        let rows = fresh();
        rows.go_to(&900, RowAlign::End, 0.0);
        let mounted = Mounted::new(case, rows);
        mounted.assert_at_the_bottom(900, case.what);
    }
}

#[test]
fn a_row_the_collection_does_not_have_moves_nothing() {
    for case in &CASES {
        let rows = fresh();
        let mounted = Mounted::new(case, rows);
        let before = mounted.row(0).map(|row| row.rect);
        rows.go_to(&COUNT, RowAlign::Start, 0.0);
        mounted.settle();
        assert_eq!(mounted.row(0).map(|row| row.rect), before, "{}", case.what);
    }
}

#[test]
fn a_selection_the_application_writes_leaves_the_view_where_it_is() {
    for case in &CASES {
        let mounted = Mounted::new(case, fresh());
        let before = mounted.row(0).map(|row| row.rect);
        mounted.chosen.set(Some(1_500));
        mounted.settle();
        assert_eq!(mounted.row(0).map(|row| row.rect), before, "{}", case.what);
    }
}
