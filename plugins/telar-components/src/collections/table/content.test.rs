use telar::__markup::{MarkupCall, MarkupEach, MarkupFlow, markup};
use telar::signal;

use super::*;

fn column(id: &'static str) -> TableColumnProps {
    TableColumnProps::props().id(id).label(id).build()
}

fn cells(texts: &'static [&'static str]) -> Cells {
    markup(move |cells| {
        for text in texts {
            MarkupCall::call(cells, CellProps::props().text(*text).build(), cell)?;
        }
        Ok(())
    })
}

fn keyed(key: &'static str, texts: &'static [&'static str]) -> TableRowProps<&'static str> {
    TableRowProps::props()
        .key(key)
        .children(cells(texts))
        .build()
}

fn listed(content: &TableContent<&'static str>) -> Vec<(&'static str, Vec<String>)> {
    let declared = content.flatten().unwrap();
    declared
        .rows
        .iter()
        .map(|row| {
            let texts = (0..row.declared.cells.len())
                .map(|at| row.cell_text(at).to_string())
                .collect();
            (row.id, texts)
        })
        .collect()
}

fn refusal(content: &TableContent<&'static str>) -> String {
    match content.flatten() {
        Ok(_) => panic!("the content is listed"),
        Err(refused) => LayoutError::from(refused).to_string(),
    }
}

#[test]
fn columns_and_rows_are_listed_in_the_order_written_and_a_loop_s_key_names_its_rows() {
    let content: TableContent<&'static str> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(table, column("size"), table_column)?;
        MarkupCall::call(table, keyed("top", &["Top", "1"]), table_row)?;
        MarkupEach::each(
            table,
            || vec![("a", "Alpha"), ("b", "Beta")],
            |(key, _)| *key,
            |rows, named| {
                let texts = markup(move |cells| {
                    MarkupCall::call(
                        cells,
                        CellProps::props()
                            .text(Reactive::of(move || named.get().1.to_string()))
                            .build(),
                        cell,
                    )
                });
                MarkupCall::call(
                    rows,
                    TableRowProps::props().children(texts).build(),
                    table_row,
                )
            },
            0.0,
        )
    });
    let declared = content.flatten().unwrap();
    let ids: Vec<&str> = declared.columns.iter().map(|column| &*column.id).collect();
    assert_eq!(ids, ["name", "size"]);
    assert_eq!(
        listed(&content),
        [
            ("top", vec!["Top".to_string(), "1".to_string()]),
            ("a", vec!["Alpha".to_string()]),
            ("b", vec!["Beta".to_string()]),
        ]
    );
}

#[test]
fn a_column_under_an_if_is_listed_while_its_condition_holds() {
    let shown = signal(true);
    let content: TableContent<&'static str> = markup(move |table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupFlow::branch(
            table,
            move || (shown.get(), ()),
            move |table, _| match shown.get() {
                true => MarkupCall::call(table, column("size"), table_column),
                false => Ok(()),
            },
        )
    });
    assert_eq!(content.flatten().unwrap().columns.len(), 2);
    shown.set(false);
    assert_eq!(content.flatten().unwrap().columns.len(), 1);
}

#[test]
fn a_cell_sorts_by_the_number_its_text_reads_as_unless_it_states_its_own() {
    assert_eq!(SortKey::of_text(" 12 "), SortKey::Number(12.0));
    assert_eq!(SortKey::of_text("1.2 MB"), SortKey::Text("1.2 MB".into()));
    let content: TableContent<&'static str> = markup(|table| {
        MarkupCall::call(table, column("size"), table_column)?;
        let sized = markup(|cells| {
            let props = CellProps::props().text("1.2 MB").sort(1_200_000u32).build();
            MarkupCall::call(cells, props, cell)
        });
        MarkupCall::call(
            table,
            TableRowProps::props().key("a").children(sized).build(),
            table_row,
        )
    });
    let declared = content.flatten().unwrap();
    assert_eq!(
        declared.rows[0].sort_key(0),
        Some(&SortKey::Number(1_200_000.0))
    );
}

#[test]
fn numbers_sort_as_numbers_before_words_and_words_case_aside() {
    let mut keys = vec![
        SortKey::from("beta"),
        SortKey::from(100),
        SortKey::from("Alpha"),
        SortKey::from(9),
    ];
    keys.sort_by(SortKey::compare);
    assert_eq!(
        keys,
        [
            SortKey::Number(9.0),
            SortKey::Number(100.0),
            SortKey::Text("Alpha".into()),
            SortKey::Text("beta".into()),
        ]
    );
}

#[test]
fn two_rows_sharing_a_key_are_refused() {
    let content: TableContent<&'static str> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(table, keyed("a", &["One"]), table_row)?;
        MarkupCall::call(table, keyed("a", &["Two"]), table_row)
    });
    assert!(
        refusal(&content).contains("share one key"),
        "{}",
        refusal(&content)
    );
}

#[test]
fn two_columns_sharing_an_id_are_refused() {
    let content: TableContent<&'static str> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(table, column("name"), table_column)
    });
    assert!(
        refusal(&content).contains("\"name\""),
        "{}",
        refusal(&content)
    );
}

#[test]
fn a_row_with_more_cells_than_columns_is_refused() {
    let content: TableContent<&'static str> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(table, keyed("a", &["One", "Two"]), table_row)
    });
    assert!(
        refusal(&content).contains("2 cells"),
        "{}",
        refusal(&content)
    );
}

#[test]
fn a_loop_item_writing_two_rows_with_no_key_of_their_own_is_refused() {
    let content: TableContent<&'static str> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupEach::each(
            table,
            || vec!["a"],
            |key| *key,
            |rows, _| {
                MarkupCall::call(rows, TableRowProps::props().build(), table_row)?;
                MarkupCall::call(rows, TableRowProps::props().build(), table_row)
            },
            0.0,
        )
    });
    assert!(
        refusal(&content).contains("second `table_row`"),
        "{}",
        refusal(&content)
    );
}
