//! The words a copy takes of a paragraph, cut where what they are changes: the plain text of a copy is these words, and its formatted version says of each what it is.

use std::ops::Range;

use geometry_core::Size;
use layout_core::NodeId;
use platform_core::{Destination, Uri, absolute_address_of};
use renderer_core::{FontFamily, FontStyle, TextStyle, span_segments};
use rustc_hash::FxHashSet;
use services_core::{FormattedElement as Element, FormattedRun};

use super::{CopiedAs, Paragraph, copied_as, paragraph, paragraphs_in};

/// The weight from which words are strong whatever the theme's own strong weight is.
const STRONG: u16 = 600;

/// What the theme around a paragraph draws strong words and code in.
struct Told {
    strong: u16,
    mono: Option<FontFamily>,
}

impl Told {
    fn at(node: NodeId) -> Self {
        let builder = layout_reactive::node_builder(node);
        let (strong, mono) = reactive_core::with_owner(builder, || {
            let theme = theme_core::use_theme_tokens();
            (theme.font_weight_strong(), theme.font_family_mono())
        });
        let around = crate::use_font_family().unwrap_or_default();
        Self {
            strong: strong.min(STRONG),
            // An interface set in one monospace face throughout says nothing of code with it.
            mono: (around != mono && around != FontFamily::Monospace).then_some(mono),
        }
    }

    fn run(&self, words: &str, style: &TextStyle, link: Option<Uri>) -> FormattedRun {
        let family = &style.font_family;
        let is_mono = |mono: &FontFamily| family == mono || *family == FontFamily::Monospace;
        let is_code = self.mono.as_ref().is_some_and(is_mono);
        let within = [
            link.map(Element::Link),
            (style.font_style != FontStyle::Normal).then_some(Element::Emphasis),
            style
                .decoration
                .strikethrough
                .then_some(Element::Strikethrough),
            is_code.then_some(Element::InlineCode),
            (style.font_weight >= self.strong).then_some(Element::Strong),
        ];
        FormattedRun {
            words: words.to_owned(),
            within: within.into_iter().flatten().collect(),
        }
    }
}

/// What a copy takes of the bytes `range` of what `paragraph` says: a box set among its words as the words it shows, a space between those of one text and the next, and a box that copies words of its own as those.
pub(super) fn runs_of(
    paragraph: &Paragraph,
    range: Range<usize>,
    controls: &FxHashSet<NodeId>,
) -> Vec<FormattedRun> {
    if range.is_empty() {
        return Vec::new();
    }
    let around = link_around(paragraph.node);
    if let Some(words) = paragraph.said() {
        return vec![FormattedRun {
            words: words.to_string(),
            within: around.map(Element::Link).into_iter().collect(),
        }];
    }
    let (text, style) = (paragraph.text(), paragraph.style());
    let told = Told::at(paragraph.node);
    let spans = paragraph.spans().unwrap_or_default();
    let boxes = layout_reactive::children(paragraph.node);
    let mut held = 0;
    let mut runs = Vec::new();
    for segment in span_segments(&text, &spans) {
        let within = segment.range.start.max(range.start)..segment.range.end.min(range.end);
        let span = segment.span.map(|(_, span)| span);
        let inline = span.filter(|span| span.inline.is_some()).and_then(|_| {
            held += 1;
            boxes.get(held - 1)
        });
        if within.is_empty() {
            continue;
        }
        let link = span
            .and_then(|span| address_of(span.link.as_ref()?))
            .or_else(|| around.clone());
        match inline {
            Some(&inline) => runs.extend(shown_in(inline, link, controls)),
            None => {
                let own = span.map(|span| span.over.over(&style, Size::ZERO));
                let style = own.as_ref().unwrap_or(&style);
                runs.push(told.run(&text[within], style, link));
            }
        }
    }
    runs.retain(|run| !run.words.is_empty());
    runs
}

/// The words shown in the box `held` set among the words of a paragraph, those of one text and the next with a space between them, linking to `link` where nothing in it links elsewhere.
fn shown_in(held: NodeId, link: Option<Uri>, controls: &FxHashSet<NodeId>) -> Vec<FormattedRun> {
    let link = link_around(held).or(link);
    let mut shown = Vec::new();
    for paragraph in paragraphs_in(held, controls)
        .into_iter()
        .filter_map(paragraph)
    {
        let runs = runs_of(&paragraph, 0..paragraph.text().len(), controls);
        if runs.iter().all(|run| run.words.trim().is_empty()) {
            continue;
        }
        if !shown.is_empty() {
            shown.push(FormattedRun::plain(" "));
        }
        shown.extend(runs);
    }
    if let Some(link) = link {
        for run in &mut shown {
            if !matches!(run.within.first(), Some(Element::Link(_))) {
                run.within.insert(0, Element::Link(link.clone()));
            }
        }
    }
    shown
}

/// Where the box `node`, or the nearest around it that goes anywhere, goes.
fn link_around(node: NodeId) -> Option<Uri> {
    let to = crate::input_region::lineage(node).find_map(|at| match copied_as(at) {
        Some(CopiedAs::Link(to)) => Some(to),
        _ => crate::link::destination_of(at),
    });
    address_of(&to?)
}

fn address_of(destination: &Destination) -> Option<Uri> {
    absolute_address_of(&crate::link::admitted(Some(destination.clone()))?)
}
