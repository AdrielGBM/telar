use telar::__markup::{MarkupCall, MarkupEach, MarkupFlow, markup};
use telar::signal;

use super::*;

type Named = &'static str;

fn column(key: Named) -> TableColumnProps<Named> {
    TableColumnProps::props().key(key).label(key).build()
}

/// A cell for each of `texts`, by the key of its column.
fn cells(texts: &'static [(Named, &'static str)]) -> RowContent<&'static str, Named> {
    markup(move |cells| {
        for &(column, text) in texts {
            let props = CellProps::props().column(column).text(text);
            MarkupCall::call(cells, props.build(), cell)?;
        }
        Ok(())
    })
}

fn keyed(
    key: &'static str,
    texts: &'static [(Named, &'static str)],
) -> TableRowProps<Named, &'static str, &'static str> {
    TableRowProps::props()
        .key(key)
        .children(cells(texts))
        .build()
}

fn listed(content: &TableContent<&'static str, Named>) -> Vec<(&'static str, Vec<String>)> {
    let declared = content.flatten().unwrap();
    declared
        .rows
        .iter()
        .map(|row| {
            let columns = declared.columns.iter();
            let texts = columns
                .filter_map(|column| row.cell(&column.key))
                .map(|cell| cell.text.get())
                .collect();
            (row.row_key().copied().expect("a row"), texts)
        })
        .collect()
}

fn refusal(content: &TableContent<&'static str, Named>) -> String {
    match content.flatten() {
        Ok(_) => panic!("the content is listed"),
        Err(refused) => LayoutError::from(refused).to_string(),
    }
}

#[test]
fn columns_and_rows_are_listed_in_the_order_written_and_a_loop_s_key_names_its_rows() {
    let content: TableContent<&'static str, Named> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(table, column("size"), table_column)?;
        MarkupCall::call(
            table,
            keyed("top", &[("size", "1"), ("name", "Top")]),
            table_row,
        )?;
        MarkupEach::each(
            table,
            || vec![("a", "Alpha"), ("b", "Beta")],
            |(key, _)| *key,
            |rows, named| {
                let texts = markup(move |cells| {
                    MarkupCall::call(
                        cells,
                        CellProps::props()
                            .column("name")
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
    let ids: Vec<&str> = declared.columns.iter().map(|column| column.key).collect();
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
    let content: TableContent<&'static str, Named> = markup(move |table| {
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
    assert_eq!(CellValue::of_text(" 12 "), CellValue::Number(12.0));
    assert_eq!(
        CellValue::of_text("1.2 MB"),
        CellValue::Text("1.2 MB".into())
    );
    assert_eq!(CellValue::of_text("  "), CellValue::Empty);
    assert_eq!(CellValue::of_text("nan"), CellValue::Text("nan".into()));
    let content: TableContent<&'static str, Named> = markup(|table| {
        MarkupCall::call(table, column("size"), table_column)?;
        let sized = markup(|cells| {
            let props = CellProps::props().column("size").text("1.2 MB");
            MarkupCall::call(cells, props.value(1_200_000u32).build(), cell)
        });
        MarkupCall::call(
            table,
            TableRowProps::props().key("a").children(sized).build(),
            table_row,
        )
    });
    let declared = content.flatten().unwrap();
    assert_eq!(
        *declared.rows[0].sort_value(&"size"),
        SortValue::Number(1_200_000.0)
    );
}

#[test]
fn two_rows_sharing_a_key_are_refused() {
    let content: TableContent<&'static str, Named> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(table, keyed("a", &[("name", "One")]), table_row)?;
        MarkupCall::call(table, keyed("a", &[("name", "Two")]), table_row)
    });
    assert!(
        refusal(&content).contains("share one key"),
        "{}",
        refusal(&content)
    );
}

#[test]
fn two_columns_sharing_a_key_are_refused_by_their_labels() {
    let content: TableContent<&'static str, Named> = markup(|table| {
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
fn two_cells_of_a_row_in_one_column_are_refused_naming_the_column() {
    let content: TableContent<&'static str, Named> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(
            table,
            keyed("a", &[("name", "One"), ("name", "Two")]),
            table_row,
        )
    });
    assert!(
        refusal(&content).contains("\"name\""),
        "{}",
        refusal(&content)
    );
}

#[test]
fn a_cell_whose_column_is_not_declared_is_left_out() {
    let content: TableContent<&'static str, Named> = markup(|table| {
        MarkupCall::call(table, column("name"), table_column)?;
        MarkupCall::call(
            table,
            keyed("a", &[("size", "1"), ("name", "One")]),
            table_row,
        )
    });
    assert_eq!(listed(&content), [("a", vec!["One".to_string()])]);
}

#[test]
fn a_loop_item_writing_two_rows_with_no_key_of_their_own_is_refused() {
    let content: TableContent<&'static str, Named> = markup(|table| {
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

/// Columns standing on a narrow surface where `places` say, over one row that draws itself there while `drawn`.
fn placed(
    places: &'static [(Named, NarrowPlace)],
    drawn: bool,
) -> TableContent<&'static str, Named> {
    markup(move |table| {
        for &(key, place) in places {
            let column = TableColumnProps::props().key(key).label(key);
            MarkupCall::call(table, column.narrow(place).build(), table_column)?;
        }
        let row = TableRowProps::props()
            .key("a")
            .children(cells(&[("name", "One")]));
        match drawn {
            true => {
                let card = Children::new(|| Ok(Vec::new()));
                MarkupCall::call(table, row.narrow(card).build(), table_row)
            }
            false => MarkupCall::call(table, row.build(), table_row),
        }
    })
}

#[test]
fn columns_of_a_list_say_what_the_row_is_once_and_what_ends_it_at_most_once() {
    use NarrowPlace::{Details, End, Main};
    for places in [
        &[("name", Main), ("kind", Details), ("day", Details)][..],
        &[("name", Main), ("size", End)],
    ] {
        assert!(placed(places, false).flatten().is_ok());
    }
    for (places, said) in [
        (&[("name", Main), ("kind", Main)][..], "\"kind\""),
        (&[("name", Main), ("day", End), ("size", End)], "\"size\""),
        (&[("day", Details), ("size", End)], "NarrowPlace::Main"),
    ] {
        let refused = refusal(&placed(places, false));
        assert!(refused.contains(said), "{refused}");
    }
}

#[test]
fn a_row_that_draws_itself_is_refused_where_the_columns_say_what_stands_where() {
    let refused = refusal(&placed(&[("name", NarrowPlace::Main)], true));
    assert!(refused.contains("\"One\""), "{refused}");
    assert!(placed(&[], true).flatten().is_ok());
}
