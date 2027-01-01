//! What one row changed in a long table costs to list and to put in order again, timed rather than asserted. Run it in a release build: `cargo test --release -p telar-components --lib pipeline::cost -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::testing::scoped;
use telar::{Reactive, RwSignal, signal};

use super::*;
use crate::collections::table::content::{RowContent, TableContent};
use crate::{CellProps, TableColumnProps, TableRowProps, cell, table_column, table_row};

const COLUMNS: usize = 8;
const RUNS: usize = 40;

#[derive(Clone, PartialEq)]
struct Record {
    id: usize,
    said: Rc<[String; COLUMNS]>,
}

/// What `record` says in its column `at`: words where that is even, and a figure where it is odd.
fn said(record: usize, at: usize, edit: usize) -> String {
    let mixed = (record * 7919 + at * 104_729 + edit) % 1_000_003;
    match at % 2 {
        0 => format!("Record {mixed:07}"),
        _ => mixed.to_string(),
    }
}

fn records(count: usize) -> Vec<Record> {
    let record = |id| Record {
        id,
        said: Rc::new(std::array::from_fn(|at| said(id, at, 0))),
    };
    (0..count).map(record).collect()
}

fn listed(records: RwSignal<Vec<Record>>) -> TableContent<usize, usize> {
    markup(move |table| {
        for at in 0..COLUMNS {
            let column = TableColumnProps::props().key(at).label(at.to_string());
            MarkupCall::call(table, column.build(), table_column)?;
        }
        MarkupEach::each(
            table,
            move || records.get(),
            |record: &Record| record.id,
            |rows, record| {
                let cells: RowContent<_, usize> = markup(move |cells| {
                    for at in 0..COLUMNS {
                        let said =
                            Reactive::of(move || record.with(|record| record.said[at].clone()));
                        let props = CellProps::props().column(at).text(said);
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

fn timed(name: &str, mut run: impl FnMut(usize)) {
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|round| {
            let started = Instant::now();
            run(round + 1);
            started.elapsed()
        })
        .collect();
    times.sort();
    println!(
        "{name}: fastest {:?}, median {:?}, slowest {:?}",
        times[0],
        times[RUNS / 2],
        times[RUNS - 1]
    );
}

#[test]
#[ignore = "a timing, not a check: run it in release with --ignored --nocapture"]
fn one_row_changed_among_thousands() {
    for count in [10_000, 100_000] {
        for column in [0, 1] {
            let _held = scoped(|| {
                let source = signal(records(count));
                let sort = signal(Vec::new());
                let started = Instant::now();
                let content = listed(source);
                let declared = content.declared().expect("the rows are declared");
                let rows = ordered(declared, move || sort.get());
                let settle = move || assert_eq!(rows.with(|rows| rows.len()), count);
                let kind = if column == 0 { "words" } else { "figures" };
                settle();
                println!("{count} rows listed: {:?}", started.elapsed());
                let change = move |at: usize, edit: usize| {
                    source.update(|records| {
                        let row = edit * 97 % records.len();
                        Rc::make_mut(&mut records[row].said)[at] = said(row, at, edit);
                    });
                };
                timed(&format!("{count} rows, no order, a row changed"), |edit| {
                    change(column, edit);
                    settle();
                });
                let started = Instant::now();
                sort.set(vec![TableSort {
                    column,
                    direction: SortDirection::Ascending,
                }]);
                settle();
                println!(
                    "{count} rows first sorted by {kind}: {:?}",
                    started.elapsed()
                );
                timed(
                    &format!("{count} rows by {kind}, one of them changed"),
                    |edit| {
                        change(column, RUNS + edit);
                        settle();
                    },
                );
                timed(
                    &format!("{count} rows by {kind}, another column changed"),
                    |edit| {
                        change(column + 2, edit);
                        settle();
                    },
                );
                timed(&format!("{count} rows by {kind}, turned round"), |edit| {
                    let direction = match edit % 2 {
                        0 => SortDirection::Ascending,
                        _ => SortDirection::Descending,
                    };
                    sort.set(vec![TableSort { column, direction }]);
                    settle();
                });
            });
        }
    }
}
