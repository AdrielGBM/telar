//! Boxes set among a paragraph's words: the room a line makes for one, the baseline it stands on, the line it moves to whole, and the place it keeps in a line read right to left.

use crate::TextShaper;
use geometry_core::{Color, Rect};
use renderer_core::{Declared, FontFamily, InlineBox, Span, TextStyle};

const TEST_FACE: &[u8] = include_bytes!("../../test-fonts/TelarTest.ttf");

fn style() -> TextStyle {
    let _installing = crate::fonts::FACES_STABLE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let families = crate::fonts::install_face(TEST_FACE.to_vec())
        .expect("the bundled face must load, or text is drawn in whatever the machine has");
    TextStyle::new(20.0, Color::BLACK)
        .with_font_family(FontFamily::Named(families[0].as_str().into()))
}

/// `before`, a box, then `after`, with the span holding the box.
fn holding(before: &str, after: &str, held: InlineBox) -> (String, Vec<Span>) {
    let at = before.len() as u32;
    let text = format!("{before}\u{FFFC}{after}");
    let span = Span::new(at..at + 3, Declared::default()).holding(held);
    (text, vec![span])
}

/// The left edge of the first cluster written at byte `at`, wherever its line put it.
fn x_of(sh: &mut TextShaper, text: &str, spans: &[Span], width: f32, at: usize) -> f32 {
    sh.laid_lines(text, Some(spans), width, &style())
        .iter()
        .flat_map(|line| line.clusters.iter())
        .find(|cluster| cluster.bytes.start == at)
        .map(|cluster| cluster.x)
        .expect("every byte a cluster starts at is on a line")
}

#[test]
fn a_box_takes_its_width_in_the_line() {
    let mut sh = TextShaper::new();
    let style = style();
    let (words, _) = sh.measure_text("Press  to search", None, 1000.0, &style);
    let (text, spans) = holding("Press ", " to search", InlineBox::new(40.0, 10.0, 10.0));
    let (with_box, _) = sh.measure_text(&text, Some(&spans), 1000.0, &style);
    assert!(
        (with_box - words - 40.0).abs() < 1.0,
        "the line is its words and the box: {with_box} against {words}"
    );
}

#[test]
fn a_box_taller_than_its_line_grows_it_and_a_short_one_does_not() {
    let mut sh = TextShaper::new();
    let style = style();
    let (_, line) = sh.measure_text("Press  to search", None, 1000.0, &style);
    let (short, spans) = holding("Press ", " to search", InlineBox::new(20.0, 8.0, 8.0));
    let (_, kept) = sh.measure_text(&short, Some(&spans), 1000.0, &style);
    let (tall, spans) = holding("Press ", " to search", InlineBox::new(20.0, 60.0, 50.0));
    let (_, grown) = sh.measure_text(&tall, Some(&spans), 1000.0, &style);
    assert_eq!(kept, line, "a box the line holds leaves it as tall");
    assert!(grown >= 60.0, "the line holds all of the box: {grown}");
}

#[test]
fn a_box_stands_on_the_baseline_of_its_line() {
    let mut sh = TextShaper::new();
    let style = style();
    let held = InlineBox::new(30.0, 40.0, 32.0);
    let (text, spans) = holding("Press ", " to search", held);
    let placement = sh.placement(&text, Some(&spans), 1000.0, &style);
    let (_, top) = placement.boxes[0].expect("the box is on the line");
    assert!(
        (top + held.baseline - placement.baseline).abs() < 0.01,
        "its baseline is the line's: {} against {}",
        top + held.baseline,
        placement.baseline
    );
}

#[test]
fn a_box_that_does_not_fit_moves_to_the_next_line_whole() {
    let mut sh = TextShaper::new();
    let style = style();
    let (text, spans) = holding(
        "Press the keys ",
        " to search",
        InlineBox::new(60.0, 10.0, 10.0),
    );
    let (first_line, _) = sh.measure_text("Press the keys", None, 1000.0, &style);
    let width = first_line + 30.0;
    let placement = sh.placement(&text, Some(&spans), width, &style);
    let (x, top) = placement.boxes[0].expect("the box is on a line");
    assert!(
        top > placement.baseline,
        "the box starts below the first line"
    );
    assert!(
        x < 1.0,
        "and opens the next line rather than being cut: {x}"
    );
}

#[test]
fn a_box_keeps_its_place_between_the_words_of_a_line_read_right_to_left() {
    let mut sh = TextShaper::new();
    let (text, spans) = holding("אחת ", " שתיים", InlineBox::new(30.0, 10.0, 10.0));
    let at = "אחת ".len();
    let first = x_of(&mut sh, &text, &spans, 1000.0, 0);
    let held = x_of(&mut sh, &text, &spans, 1000.0, at);
    let last = x_of(&mut sh, &text, &spans, 1000.0, at + 4);
    assert!(
        last < held && held < first,
        "read right to left, the box is left of the word before it and right of the word after it: {last} {held} {first}"
    );
}

#[test]
fn the_stand_in_for_a_box_is_never_drawn() {
    let mut sh = TextShaper::new();
    let style = style();
    let spans = [Span::new(0..3, Declared::default()).holding(InlineBox::new(30.0, 20.0, 20.0))];
    let (pixels, width, height) = sh.rasterize(
        "\u{FFFC}",
        Some(&spans),
        Rect::new(0.0, 0.0, 40.0, 30.0),
        &style,
    );
    assert!(width > 0 && height > 0);
    assert!(
        pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0),
        "the box draws itself, so its place in the text draws nothing"
    );
}
