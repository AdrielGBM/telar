//! What a text never seen before costs to measure, by what its style asks of the font database: the regular weight, one the family may lack, and glyphs no Latin family has.

use std::cell::Cell;
use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use renderer_core::{Color, FontFamily, TextStyle};
use telar_renderer_text::TextShaper;

fn bench_measure_text(c: &mut Criterion) {
    let regular = TextStyle::new(16.0, Color::BLACK);
    let semibold = regular.clone().with_font_weight(600);
    let stack = semibold.clone().with_font_family(FontFamily::stack([
        FontFamily::named("No Such Family"),
        FontFamily::Monospace,
    ]));
    let list = regular.clone().with_font_family(FontFamily::stack([
        FontFamily::Monospace,
        FontFamily::SansSerif,
        FontFamily::Serif,
    ]));
    let installed = TextShaper::new().family_available("DejaVu Sans").then(|| {
        regular
            .clone()
            .with_font_family(FontFamily::named("DejaVu Sans"))
    });
    let mut group = c.benchmark_group("measure_text");
    for (name, style, label) in [
        ("regular", &regular, "ui label number"),
        ("semibold", &semibold, "ui label number"),
        ("semibold_stack", &stack, "ui label number"),
        ("semibold_fallback", &semibold, "ラベル number"),
        ("regular_list", &list, "ui label number"),
        (
            "regular_installed",
            installed.as_ref().unwrap_or(&regular),
            "ui label number",
        ),
        ("regular_list_fallback", &list, "ラベル number"),
    ] {
        let mut shaper = TextShaper::new();
        let next = Cell::new(0_u64);
        group.bench_function(name, |b| {
            b.iter(|| {
                next.set(next.get() + 1);
                let text = format!("{label} {}", next.get());
                black_box(shaper.measure_text(&text, None, 1_000.0, style))
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_measure_text);
criterion_main!(benches);
