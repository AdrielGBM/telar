//! A paragraph with spans as a document writes it: one inline element per span, an `<a href>` around the spans of a link, a `<ruby>` for a span with a reading, and plain text between them.

use platform_core::consumed_keys::CONSUMED_KEYS_ATTRIBUTE;
use renderer_core::{ConsumedKeys, Destination, Span, SpanLink, SurfaceLinks, TextStyle};

use crate::inline::{Inline, InlineElement, push_text};

/// The attribute naming the text box an in-paragraph link belongs to, for the click a document takes back.
pub(crate) const RUN_BOX_ATTRIBUTE: &str = "data-telar-run-box";
/// The attribute naming an in-paragraph link by the first of the text's spans it is written as.
pub(crate) const RUN_ATTRIBUTE: &str = "data-telar-run";

/// The style a `<ruby>` holds its base with: on one line, as every other target keeps a base.
pub(crate) const RUBY_STYLE: &str = "white-space:nowrap;";

/// One stretch of a paragraph: its text, what its span declares over the paragraph, where it links, and the reading set above it; or the place of a box set among its words, which the paragraph's element holds there as an element of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub text: String,
    pub css: String,
    pub link: Option<RunLink>,
    pub ruby: Option<RunRuby>,
    pub held: Option<Beside>,
}

/// Whether a line may be broken between a box set among a paragraph's words and what stands on each side of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Beside {
    before: Side,
    after: Side,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// A space or nothing stands there, which breaks as it does anywhere.
    Free,
    /// What touches the box there may go to another line.
    Open,
    /// What touches the box there stays on its line.
    Kept,
}

impl Beside {
    /// What stands around the box of `spans` at `range` of `text`.
    fn of(text: &str, range: std::ops::Range<usize>, span: &Span, spans: &[Span]) -> Self {
        let (before, after) = (&text[..range.start], &text[range.end..]);
        let last = before.chars().next_back();
        let next = after.chars().next();
        let stand_in = renderer_core::OBJECT_REPLACEMENT;
        let side = |touches: Option<char>, is_kept: bool, pair: [Option<char>; 2]| match touches {
            Some(letter) if !letter.is_whitespace() => {
                let pair: String = pair.into_iter().flatten().collect();
                match is_kept || crate::wrap::is_unbroken(&pair) {
                    true => Side::Kept,
                    false => Side::Open,
                }
            }
            _ => Side::Free,
        };
        let is_kept = |held: Option<renderer_core::InlineBox>, words: &str| {
            held.is_some_and(|held| held.is_kept_beside(words))
        };
        let follows = spans
            .iter()
            .find(|span| span.range.start as usize == range.end)
            .and_then(|span| span.inline);
        Self {
            before: side(last, is_kept(span.inline, before), [last, Some(stand_in)]),
            after: side(
                next,
                is_kept(follows, &text[..range.end]),
                [Some(stand_in), next],
            ),
        }
    }

    /// What [`HELD_ATTRIBUTE`](crate::document::HELD_ATTRIBUTE) says of it: each side, or nothing where the browser breaks beside the box as it does by itself.
    pub(crate) fn attribute(self) -> &'static str {
        match (self.before, self.after) {
            (Side::Kept, Side::Kept) => "kept kept",
            (Side::Kept, Side::Open) => "kept open",
            (Side::Kept, Side::Free) => "kept free",
            (Side::Open, Side::Kept) => "open kept",
            (Side::Free, Side::Kept) => "free kept",
            _ => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RunLink {
    pub href: String,
    pub external: bool,
    pub opens_beside: bool,
    /// Whether the paragraph is on a surface that keeps the links followed on it.
    pub caught: bool,
    /// The keys the app keeps while the link holds the keyboard, as its element declares them.
    pub keys: String,
    pub run: u32,
}

/// A reading over a run, as its `<rt>` writes it: the reading, and the size and tightening the run's fit gave it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RunRuby {
    pub reading: String,
    pub css: String,
}

impl Run {
    fn plain(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            css: String::new(),
            link: None,
            ruby: None,
            held: None,
        }
    }
}

/// `text` cut at its spans, in order, with the gaps between them as plain runs. A link's `run` is its first span's index in `spans`, and every run of it says the same link. A link on a surface whose `links` are caught is marked so, and each says the keys the app `consumes` while it holds the keyboard. A size in pixels is written in `rem` of `root_font_size`, as the paragraph's is, and a reading is fitted to its base in the run's style over `style`, the paragraph's, as `width_of` measures the two (see [`renderer_core::RubyStyle::fit`]).
pub(crate) fn runs_of(
    text: &str,
    spans: &[Span],
    style: &TextStyle,
    root_font_size: f32,
    links: SurfaceLinks,
    consumes: ConsumedKeys,
    width_of: &mut dyn FnMut(&str, &TextStyle) -> f32,
) -> Vec<Run> {
    let links_among: Vec<SpanLink<'_>> = renderer_core::links_among(spans).collect();
    let link_of = |index: usize| {
        let among = links_among.partition_point(|link| link.run <= index);
        links_among[..among]
            .last()
            .filter(|link| index < link.run + link.spans.len())
    };
    renderer_core::span_segments(text, spans)
        .map(|segment| {
            let piece = &text[segment.range.clone()];
            let Some((index, span)) = segment.span else {
                return Run::plain(piece);
            };
            if span.inline.is_some() {
                return Run {
                    held: Some(Beside::of(text, segment.range, span, spans)),
                    ..Run::plain(piece)
                };
            }
            let mut css = String::new();
            crate::paint::span_style(&span.over, root_font_size, &mut css);
            if let Some(fill) = span.fill {
                crate::paint::span_ground(fill, &mut css);
            }
            let link = link_of(index).map(|link| RunLink {
                href: platform_core::address_of(link.destination),
                external: matches!(link.destination, Destination::External(_)),
                opens_beside: matches!(link.destination, Destination::External(uri) if uri.is_web()),
                caught: links == SurfaceLinks::Caught,
                keys: consumes.to_names(),
                run: link.run as u32,
            });
            let ruby = span.ruby.as_deref().map(|reading| {
                let run_style = span.over.over(style, geometry_core::Size::ZERO);
                let fit = fit_reading(piece, reading, &run_style, width_of);
                let mut css = String::new();
                crate::paint::reading_style(&fit, run_style.font_size, &mut css);
                RunRuby {
                    reading: reading.to_owned(),
                    css,
                }
            });
            Run {
                text: piece.to_owned(),
                css,
                link,
                ruby,
                held: None,
            }
        })
        .collect()
}

/// How `reading` is set over `base`, a run in `run_style`, with each measured by `width_of`.
pub(crate) fn fit_reading(
    base: &str,
    reading: &str,
    run_style: &TextStyle,
    width_of: &mut dyn FnMut(&str, &TextStyle) -> f32,
) -> renderer_core::RubyFit {
    let nominal = run_style.ruby.nominal(run_style.font_size);
    let reading_style = TextStyle {
        letter_spacing: 0.0,
        ..run_style.clone().with_font_size(nominal)
    };
    let letters = unicode_segmentation::UnicodeSegmentation::graphemes(reading, true).count();
    run_style.ruby.fit(
        run_style.font_size,
        width_of(base, run_style),
        width_of(reading, &reading_style),
        letters,
    )
}

/// `runs` as the inline elements and text a paragraph of box `owner` holds, the boxes set among them apart: the runs of one link inside its one `<a>`.
pub(crate) fn inlines(runs: &[Run], owner: crate::box_key::BoxKey) -> Vec<Inline> {
    let mut out = Vec::new();
    let is_one_link = |a: &Run, b: &Run| a.held.is_none() && a.link.is_some() && a.link == b.link;
    for together in runs.chunk_by(is_one_link) {
        match together {
            [run] if run.held.is_some() => {}
            [run] => match &run.link {
                Some(link) => {
                    let mut anchor = styled(anchor_of(link, owner), run);
                    push_words(&mut anchor.holds, run);
                    out.push(Inline::Element(anchor));
                }
                None => push_run(&mut out, run),
            },
            runs => {
                let Some(link) = &runs[0].link else {
                    continue;
                };
                let mut anchor = anchor_of(link, owner);
                for run in runs {
                    push_run(&mut anchor.holds, run);
                }
                out.push(Inline::Element(anchor));
            }
        }
    }
    out
}

/// Adds the words of `run` to `out`, inside a `<span>` where it is styled.
fn push_run(out: &mut Vec<Inline>, run: &Run) {
    if run.css.is_empty() {
        return push_words(out, run);
    }
    let mut span = styled(InlineElement::new("span"), run);
    push_words(&mut span.holds, run);
    out.push(Inline::Element(span));
}

fn push_words(out: &mut Vec<Inline>, run: &Run) {
    match &run.ruby {
        Some(ruby) => out.push(Inline::Element(ruby_element(&run.text, ruby))),
        None => push_text(out, &run.text),
    }
}

fn styled(element: InlineElement, run: &Run) -> InlineElement {
    match run.css.is_empty() {
        true => element,
        false => element.with("style", &*run.css),
    }
}

/// The empty `<a>` of `link`.
fn anchor_of(link: &RunLink, owner: crate::box_key::BoxKey) -> InlineElement {
    let mut element = InlineElement::new("a").with("href", &*link.href);
    if link.opens_beside {
        element = element.with("target", "_blank");
    }
    if link.external {
        element = element.with("rel", "noopener");
    }
    if link.caught {
        element = element.with(crate::document::CAUGHT_ATTRIBUTE, "");
    }
    if !link.keys.is_empty() {
        element = element.with(CONSUMED_KEYS_ATTRIBUTE, &*link.keys);
    }
    element
        .with(RUN_BOX_ATTRIBUTE, owner.to_string())
        .with(RUN_ATTRIBUTE, link.run.to_string())
}

/// `<ruby>base<rp>(</rp><rt>reading</rt><rp>)</rp></ruby>`: the parentheses are what a browser that sets no ruby shows, and what a screen reader reading the text aloud says around the reading.
fn ruby_element(base: &str, ruby: &RunRuby) -> InlineElement {
    let mut holds = Vec::new();
    push_text(&mut holds, base);
    holds.extend(
        [
            InlineElement::new("rp").saying("("),
            InlineElement::new("rt")
                .with("style", &*ruby.css)
                .saying(&ruby.reading),
            InlineElement::new("rp").saying(")"),
        ]
        .map(Inline::Element),
    );
    InlineElement::new("ruby")
        .with("style", RUBY_STYLE)
        .holding(holds)
}

#[cfg(test)]
#[path = "runs.test.rs"]
mod tests;
