//! A paragraph with spans as a document writes it: one inline element per span, an `<a href>` for a span that links, a `<ruby>` for a span with a reading, and plain text between them.

use platform_core::consumed_keys::CONSUMED_KEYS_ATTRIBUTE;
use renderer_core::{ConsumedKeys, Destination, Span, SurfaceLinks, TextStyle};

use crate::inline::{Inline, InlineElement, push_text};

/// The attribute naming the text box an in-paragraph link belongs to, for the click a document takes back.
pub(crate) const RUN_BOX_ATTRIBUTE: &str = "data-telar-run-box";
/// The attribute naming which of the text's spans an in-paragraph link is.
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
    pub held: bool,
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
            held: false,
        }
    }
}

/// `text` cut at its spans, in order, with the gaps between them as plain runs. A link's `run` is its span's index in `spans`. A link on a surface whose `links` are caught is marked so, and each says the keys the app `consumes` while it holds the keyboard. A size in pixels is written in `rem` of `root_font_size`, as the paragraph's is, and a reading is fitted to its base in the run's style over `style`, the paragraph's, as `width_of` measures the two (see [`renderer_core::RubyStyle::fit`]).
pub(crate) fn runs_of(
    text: &str,
    spans: &[Span],
    style: &TextStyle,
    root_font_size: f32,
    links: SurfaceLinks,
    consumes: ConsumedKeys,
    width_of: &mut dyn FnMut(&str, &TextStyle) -> f32,
) -> Vec<Run> {
    renderer_core::span_segments(text, spans)
        .map(|segment| {
            let piece = &text[segment.range];
            let Some((index, span)) = segment.span else {
                return Run::plain(piece);
            };
            if span.inline.is_some() {
                return Run {
                    held: true,
                    ..Run::plain(piece)
                };
            }
            let mut css = String::new();
            crate::paint::span_style(&span.over, root_font_size, &mut css);
            let link = span.link.as_ref().map(|destination| RunLink {
                href: platform_core::address_of(destination),
                external: matches!(destination, Destination::External(_)),
                opens_beside: matches!(destination, Destination::External(uri) if uri.is_web()),
                caught: links == SurfaceLinks::Caught,
                keys: consumes.to_names(),
                run: index as u32,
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
                held: false,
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

/// `runs` as the inline elements and text a paragraph of box `owner` holds, the boxes set among them apart.
pub(crate) fn inlines(runs: &[Run], owner: crate::box_key::BoxKey) -> Vec<Inline> {
    let mut out = Vec::new();
    for run in runs.iter().filter(|run| !run.held) {
        let around = around(run, owner);
        let into = |out: &mut Vec<Inline>| match &run.ruby {
            Some(ruby) => out.push(Inline::Element(ruby_element(&run.text, ruby))),
            None => push_text(out, &run.text),
        };
        match around {
            Some(mut element) => {
                into(&mut element.holds);
                out.push(Inline::Element(element));
            }
            None => into(&mut out),
        }
    }
    out
}

/// The element `run` is written inside, where it links or is styled.
fn around(run: &Run, owner: crate::box_key::BoxKey) -> Option<InlineElement> {
    let styled = |tag| match run.css.is_empty() {
        true => InlineElement::new(tag),
        false => InlineElement::new(tag).with("style", &*run.css),
    };
    let Some(link) = &run.link else {
        return (!run.css.is_empty()).then(|| styled("span"));
    };
    let mut element = styled("a").with("href", &*link.href);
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
    Some(
        element
            .with(RUN_BOX_ATTRIBUTE, owner.to_string())
            .with(RUN_ATTRIBUTE, link.run.to_string()),
    )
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
