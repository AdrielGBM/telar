use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use telar::backend::{PanelAnswer, PanelAsk, read_panels};
use telar::panels::{self, Entry, Panel, PanelCell, PanelTone, View};
use wire_core::{decode, encode};

const ROWS: usize = 2_000;
/// More than a history keeps, so the one read is full.
const ENTRIES: usize = 1_000;

struct Row {
    id: usize,
    name: String,
    is_shared: bool,
}

/// The most a panel is told: a table as long as one gets, of words, numbers, states and buttons, over a full history.
struct Traffic {
    rows: Vec<Row>,
}

impl Panel for Traffic {
    fn title(&self) -> String {
        "Traffic".into()
    }

    fn describe(&self, view: &mut View) {
        view.fact("State", PanelCell::state("open", PanelTone::Success));
        view.table(["Id", "Name", "State", "Bytes", "Shared", "To"], |rows| {
            for row in &self.rows {
                let mut told = rows.row(
                    row.id,
                    [
                        row.id.into(),
                        row.name.as_str().into(),
                        PanelCell::state("delivered", PanelTone::Success),
                        (row.id * 48).into(),
                        row.is_shared.into(),
                        "everyone in the room".into(),
                    ],
                );
                told.button("Send again", || {});
            }
        });
    }
}

fn bench_report(c: &mut Criterion) {
    let log = panels::register(|| Traffic {
        rows: (0..ROWS)
            .map(|id| Row {
                id,
                name: format!("message.{id}.moved"),
                is_shared: id % 2 == 0,
            })
            .collect(),
    });
    for at in 0..ENTRIES {
        log.record(|| Entry::new("Received").with("cursor.moved").about(at));
    }
    let listed = read_panels(&PanelAsk::default()).answer.panels;
    let ask = PanelAsk {
        shown: Some(listed[0].key),
        open_row: None,
    };
    let answer = read_panels(&ask).answer;
    let bytes = encode(&answer);
    eprintln!("\n--- {ROWS} rows: {} bytes ---\n", bytes.len());

    let mut group = c.benchmark_group(format!("panel_report/{ROWS}_rows"));
    group.bench_function("describe", |b| b.iter(|| black_box(read_panels(&ask))));
    group.bench_function("encode", |b| b.iter(|| black_box(encode(&answer))));
    group.bench_function("decode", |b| {
        b.iter(|| black_box(decode::<PanelAnswer>(&bytes).expect("the answer decodes")))
    });
    let again = read_panels(&ask).answer;
    group.bench_function("compare", |b| {
        b.iter(|| black_box(black_box(&answer).shown == black_box(&again).shown))
    });
    group.bench_function("all", |b| {
        b.iter(|| {
            let read = decode::<PanelAnswer>(&encode(&read_panels(&ask).answer));
            black_box(read.expect("the answer decodes").shown == answer.shown)
        })
    });
    group.finish();
}

criterion_group!(benches, bench_report);
criterion_main!(benches);
