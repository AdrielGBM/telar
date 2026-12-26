use renderer_core::{Color, Declared, Destination, Span, SurfaceLinks, TextStyle};

use super::*;

#[test]
fn a_paragraph_is_cut_at_its_spans_with_plain_text_between() {
    let spans = [
        Span::new(0..4, Declared::default().with_font_weight(700)),
        Span::new(
            9..13,
            Declared::default().with_color(Color::rgb(1.0, 0.0, 0.0)),
        )
        .linking_to(Destination::external("https://example.com").unwrap()),
    ];
    let runs = runs("Meet the team today", &spans);
    let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(texts, ["Meet", " the ", "team", " today"]);
    assert_eq!(runs[0].css, "font-weight:700;");
    assert!(runs[1].css.is_empty() && runs[1].link.is_none());
    let link = runs[2].link.as_ref().expect("the span links");
    assert_eq!(link.href, "https://example.com");
    assert!(link.external && link.opens_beside);
    assert_eq!(
        link.run, 1,
        "the span's position among the spans, not among the runs"
    );
}

#[test]
fn a_link_whose_words_are_styled_apart_is_one_anchor_around_them() {
    let to = |address| Destination::external(address).unwrap();
    let bold = || Declared::default().with_font_weight(700);
    let spans = [
        Span::new(0..4, Declared::default()).linking_to(to("https://a.test")),
        Span::new(4..8, bold()).linking_to(to("https://a.test")),
        Span::new(8..12, bold()).linking_to(to("https://b.test")),
    ];
    let runs = runs("the docs here", &spans);
    let mut html = String::new();
    crate::inline::write_markup(&mut html, &inlines(&runs, Default::default()));

    assert_eq!(html.matches("<a ").count(), 2, "{html}");
    assert!(
        html.contains(">the <span style=\"font-weight:700;\">docs</span></a><a "),
        "{html}"
    );
}

#[test]
fn a_span_that_does_not_fit_the_text_is_skipped() {
    let spans = [
        Span::new(2..40, Declared::default()),
        Span::new(1..2, Declared::default()),
    ];
    let runs = runs("ñandú", &spans);
    assert_eq!(
        runs.iter().map(|run| run.text.as_str()).collect::<String>(),
        "ñandú"
    );
}

fn runs(text: &str, spans: &[Span]) -> Vec<Run> {
    runs_with(text, spans, &mut |_, _| 0.0)
}

fn runs_with(
    text: &str,
    spans: &[Span],
    width_of: &mut dyn FnMut(&str, &TextStyle) -> f32,
) -> Vec<Run> {
    runs_of(
        text,
        spans,
        &TextStyle::new(20.0, Color::BLACK),
        crate::document::DEFAULT_ROOT_FONT_SIZE,
        SurfaceLinks::Out,
        ConsumedKeys::EMPTY,
        width_of,
    )
}

/// Every letter as wide as its size, so a test can say how wide a run is.
fn square(text: &str, style: &TextStyle) -> f32 {
    text.chars().count() as f32 * style.font_size
}

#[test]
fn a_box_says_which_of_its_sides_a_line_may_be_broken_at() {
    let sides = |text: &str, kept_with_word: bool| {
        let at = text.find(renderer_core::OBJECT_REPLACEMENT).unwrap() as u32;
        let held = renderer_core::InlineBox {
            kept_with_word,
            ..Default::default()
        };
        let span = Span::new(at..at + 3, Declared::default()).holding(held);
        let runs = runs(text, &[span]);
        let beside = runs.iter().find_map(|run| run.held);
        beside.expect("the box is a run").attribute()
    };
    for (text, plain, kept) in [
        ("a \u{FFFC} b", "", ""),
        ("a\u{FFFC} b", "", "kept free"),
        ("a\u{FFFC}b", "", "kept open"),
        ("a\u{FFFC}, b", "open kept", "kept kept"),
        ("a \u{FFFC}. b", "free kept", "free kept"),
        ("a (\u{FFFC}) b", "kept kept", "kept kept"),
        ("\u{FFFC}", "", ""),
    ] {
        assert_eq!(sides(text, false), plain, "{text:?}");
        assert_eq!(sides(text, true), kept, "{text:?}");
    }
}

#[test]
fn a_box_before_one_that_stays_beside_it_is_kept_on_its_line() {
    let held = |start: u32, kept_with_word| {
        let held = renderer_core::InlineBox {
            kept_with_word,
            ..Default::default()
        };
        Span::new(start..start + 3, Declared::default()).holding(held)
    };
    let runs = runs("a \u{FFFC}\u{FFFC}", &[held(2, false), held(5, true)]);
    let sides: Vec<&str> = runs
        .iter()
        .filter_map(|run| Some(run.held?.attribute()))
        .collect();
    assert_eq!(sides, ["free kept", "kept free"]);
}

#[test]
fn a_reading_is_written_as_ruby_over_its_run_with_parentheses_for_what_sets_none() {
    let spans = [Span::new(0..6, Declared::default()).with_ruby("かんじ")];
    let runs = runs_with("漢字を", &spans, &mut square);
    let ruby = runs[0].ruby.as_ref().expect("the span has a reading");
    assert_eq!(ruby.reading, "かんじ");
    assert_eq!(ruby.css, "font-size:0.5em;line-height:1;");
    let mut html = String::new();
    crate::inline::write_markup(&mut html, &inlines(&runs[..1], Default::default()));
    assert_eq!(
        html,
        "<ruby style=\"white-space:nowrap;\">漢字<rp>(</rp><rt style=\"font-size:0.5em;line-height:1;\">かんじ</rt><rp>)</rp></ruby>"
    );
}

#[test]
fn a_reading_longer_than_its_base_is_written_smaller_and_tighter() {
    let spans = [Span::new(0..3, Declared::default()).with_ruby("うけたまわ")];
    let runs = runs_with("承る", &spans, &mut square);
    let css = &runs[0].ruby.as_ref().expect("a reading").css;
    assert!(css.starts_with("font-size:0.46em;"), "{css}");
    assert!(css.contains("letter-spacing:-"), "{css}");
}

#[test]
fn a_run_with_a_ground_of_its_own_is_written_with_it_behind() {
    let spans = [Span::new(4..8, Declared::default()).with_fill(Color::rgb(1.0, 1.0, 0.0))];
    let runs = runs("the docs here", &spans);
    assert!(runs[1].css.contains("background-color:"), "{}", runs[1].css);
    assert!(runs[0].css.is_empty() && runs[2].css.is_empty());
}
