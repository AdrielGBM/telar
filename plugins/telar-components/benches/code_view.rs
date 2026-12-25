//! What a line added to a long listing costs a frame, from the write to the commands drawn, the layout pass between them left out: the output of a program still running, held to a height. A frame builds and wakes no row but those it shows, so the cost should not follow how many lines came before.

use std::hint::black_box;
use std::time::{Duration, Instant};

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use telar::testing::{Scoped, mount};
use telar::{ComponentList, LayoutItem, RwSignal, relayout_if_dirty, signal};
use telar_components::{CodeViewProps, code_view};

const WIDTH: u32 = 600;
const HEIGHT: u32 = 400;

fn line(at: usize) -> String {
    format!("line {at} of what the program wrote\n")
}

fn listing(lines: usize) -> (Scoped<ComponentList>, RwSignal<String>) {
    telar::reset_layout_runtime();
    let mut written = None;
    let tree = mount(
        || {
            let code = signal((0..lines).map(line).collect::<String>());
            written = Some(code);
            let block = code_view(
                CodeViewProps::props()
                    .label("Output")
                    .code(code)
                    .copyable(false)
                    .build(),
            )
            .expect("the block builds");
            telar::place_item(block.layout_node(), |style| style.max_height(HEIGHT as f32))
                .expect("the block is placed");
            block
        },
        WIDTH,
        HEIGHT,
    );
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
    (tree, written.expect("the listing was built"))
}

fn a_line_a_frame(c: &mut Criterion) {
    let mut group = c.benchmark_group("a line added to a listing");
    group.sample_size(20);
    for lines in [1_000, 50_000] {
        group.bench_function(BenchmarkId::from_parameter(lines), |b| {
            let (tree, code) = listing(lines);
            let mut written = lines;
            b.iter_custom(|frames| {
                let mut spent = Duration::ZERO;
                for _ in 0..frames {
                    let added = line(written);
                    written += 1;
                    let start = Instant::now();
                    code.update(|code| code.push_str(&added));
                    spent += start.elapsed();
                    relayout_if_dirty();
                    let start = Instant::now();
                    black_box(tree.commands());
                    spent += start.elapsed();
                }
                spent
            });
        });
    }
    group.finish();
}

criterion_group!(benches, a_line_a_frame);
criterion_main!(benches);
