//! What listing a long loop of rows costs, timed rather than asserted. Run it in a release build: `cargo test --release -p telar-components --lib declare_cost -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use telar::__markup::{MarkupCall, MarkupEach, markup};

use super::*;
use crate::item;

const ROWS: usize = 100_000;
const RUNS: usize = 20;

#[derive(Clone, PartialEq)]
struct File {
    id: usize,
    name: String,
}

#[test]
#[ignore = "a timing, not a check: run it in release with --ignored --nocapture"]
fn declaring_and_flattening_a_loop_of_a_hundred_thousand_rows() {
    let files: Rc<Vec<File>> = Rc::new(
        (0..ROWS)
            .map(|id| File {
                id,
                name: format!("file {id}.md"),
            })
            .collect(),
    );
    let rows: Rows<usize> = markup(move |rows| {
        let files = Rc::clone(&files);
        MarkupEach::each(
            rows,
            move || files.to_vec(),
            |file| file.id,
            |rows, file| {
                let label = Reactive::of(move || file.with(|file| file.name.clone()));
                MarkupCall::call(rows, ItemProps::props().label(label).build(), item)
            },
            0.0,
        )
    });
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            let listed = rows.flatten(Mode::Choosing).expect("the rows are declared");
            let took = started.elapsed();
            assert_eq!(listed.len(), ROWS);
            took
        })
        .collect();
    times.sort();
    println!(
        "{ROWS} loop rows declared and flattened, {RUNS} runs: fastest {:?}, median {:?}, slowest {:?}",
        times[0],
        times[RUNS / 2],
        times[RUNS - 1]
    );
}
