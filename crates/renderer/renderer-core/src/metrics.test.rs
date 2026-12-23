use super::*;

struct Fixed(f32);

impl TextMetrics for Fixed {
    fn measure(
        &self,
        text: &str,
        _spans: Option<&[Span]>,
        _max_width: f32,
        _style: &TextStyle,
    ) -> (f32, f32) {
        (text.chars().count() as f32 * self.0, self.0)
    }
    fn min_content(&self, text: &str, spans: Option<&[Span]>, style: &TextStyle) -> (f32, f32) {
        self.measure(text, spans, 0.0, style)
    }
    fn ink_bounds(&self, _text: &str, _max_width: f32, _style: &TextStyle) -> (f32, f32) {
        (0.0, self.0)
    }
    fn laid_lines(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        _max_width: f32,
        style: &TextStyle,
    ) -> Vec<TextLine> {
        unwrapped(text, spans, style, |part| {
            self.measure(part, None, 1.0e6, style).0
        })
    }
    fn line_height(&self, _font_size: f32) -> f32 {
        self.0
    }
    fn placement(
        &self,
        _text: &str,
        spans: Option<&[Span]>,
        _max_width: f32,
        _style: &TextStyle,
    ) -> TextPlacement {
        TextPlacement {
            baseline: self.0,
            boxes: vec![None; spans.map_or(0, |spans| crate::inline_boxes(spans).count())],
        }
    }
}

struct Proportional;

impl TextMetrics for Proportional {
    fn measure(
        &self,
        text: &str,
        _spans: Option<&[Span]>,
        _max_width: f32,
        style: &TextStyle,
    ) -> (f32, f32) {
        let advance = 0.6 * style.font_size + style.letter_spacing;
        let line = style.line_height.factor().unwrap_or(1.2);
        (
            text.chars().count() as f32 * advance,
            line * style.font_size,
        )
    }
    fn min_content(&self, text: &str, spans: Option<&[Span]>, style: &TextStyle) -> (f32, f32) {
        self.measure(text, spans, 0.0, style)
    }
    fn ink_bounds(&self, _text: &str, _max_width: f32, style: &TextStyle) -> (f32, f32) {
        (0.0, style.font_size)
    }
    fn laid_lines(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        _max_width: f32,
        style: &TextStyle,
    ) -> Vec<TextLine> {
        unwrapped(text, spans, style, |part| {
            self.measure(part, None, 1.0e6, style).0
        })
    }
    fn line_height(&self, font_size: f32) -> f32 {
        1.2 * font_size
    }
    fn placement(
        &self,
        _text: &str,
        spans: Option<&[Span]>,
        _max_width: f32,
        style: &TextStyle,
    ) -> TextPlacement {
        TextPlacement {
            baseline: style.font_size,
            boxes: vec![None; spans.map_or(0, |spans| crate::inline_boxes(spans).count())],
        }
    }
}

/// `text` broken only at its `\n`s, each line drawn from the left in the order it is written.
fn unwrapped(
    text: &str,
    spans: Option<&[Span]>,
    style: &TextStyle,
    advance: impl Fn(&str) -> f32,
) -> Vec<TextLine> {
    let cased = crate::case_text(text, spans, style);
    let mut start = 0;
    cased
        .text
        .split('\n')
        .map(|line| {
            let range = start..start + line.len();
            start = range.end + 1;
            TextLine::left_to_right(&cased, text, range, 0.0, &advance)
        })
        .collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0e-3
}

#[test]
fn a_fitted_line_comes_to_the_width_with_its_tracking_scaled_or_held() {
    let in_em =
        |size: f32| TextStyle::new(size, crate::Color::BLACK).with_letter_spacing(-0.04 * size);
    let size = Proportional
        .fitted_size("ADRIEL", None, 336.0, None, &in_em)
        .expect("a line that grows with its size fits");
    assert!(close(size, 336.0 / (6.0 * 0.56)), "{size}");

    let in_px = |size: f32| TextStyle::new(size, crate::Color::BLACK).with_letter_spacing(2.0);
    let size = Proportional
        .fitted_size("ADRIEL", None, 336.0, None, &in_px)
        .expect("a line that grows with its size fits");
    assert!(
        close(
            Proportional.measure("ADRIEL", None, 1.0e6, &in_px(size)).0,
            336.0
        ),
        "tracking in pixels does not scale with the size, and the fit must not pretend it does: {size}"
    );
}

#[test]
fn a_maximum_height_caps_a_fitted_line() {
    let style_at = |size: f32| TextStyle::new(size, crate::Color::BLACK).with_line_height(0.84);
    let size = Proportional
        .fitted_size("AB", None, 600.0, Some(84.0), &style_at)
        .expect("fits");
    assert!(close(size, 100.0), "{size}");
    let size = Proportional
        .fitted_size("AB", None, 60.0, Some(84.0), &style_at)
        .expect("fits");
    assert!(
        close(size, 50.0),
        "a height that does not bind changes nothing: {size}"
    );
}

#[test]
fn a_line_whose_extent_does_not_grow_cannot_be_fitted() {
    let style_at = |size: f32| TextStyle::new(size, crate::Color::BLACK);
    assert_eq!(
        Fixed(8.0).fitted_size("ADRIEL", None, 300.0, None, &style_at),
        None,
        "a cell is a cell whatever the size"
    );
    assert_eq!(
        Proportional.fitted_size("", None, 300.0, None, &style_at),
        None
    );
}

#[test]
fn a_measurer_answers_where_each_cluster_is_drawn() {
    let style = TextStyle::new(14.0, crate::Color::BLACK);
    let lines = Fixed(10.0).laid_lines("ab\nxe\u{301}", None, 1.0e6, &style);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].range, 3..7);
    let bytes: Vec<_> = lines[1].clusters.iter().map(|c| c.bytes.clone()).collect();
    assert_eq!(
        bytes,
        vec![3..4, 4..7],
        "a letter and its mark are one cluster"
    );
}
