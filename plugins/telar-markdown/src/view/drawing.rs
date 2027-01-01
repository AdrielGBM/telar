//! What every part of a drawn document is drawn with, handed down from the component to each.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::focus::SetPosition;
use telar::{
    Children, Color, ControlSize, Declared, Destination, Direction, FontStyle, Handler,
    HeadingLevel, ImageSource, LinkTarget, Memo, NodeId, ReadSignal, Template, use_theme_tokens,
};
use telar_components::{Grammars, metrics};

use crate::document::{BlockKind, Blocks, Held, Link, Marks, Picture, TaskMarker};
use crate::handed::{Citation, CodeBlock, FOOTNOTE};
use crate::view::outline::{Outline, words_of};

/// The geometry of a [`markdown`](crate::markdown), which an application's theme supplies through a `#[theme(extension)]` field.
///
/// What it draws takes the colors, the faces and the radii of the pieces it is drawn with. Every field left `None` follows the measure named beside it, read as the document is drawn.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct MarkdownTokens {
    /// Space between two blocks, and between the items of a list whose items stand apart. `None` is [`gap_lg`](telar_components::metrics::gap_lg).
    #[token(or = || metrics::gap_lg(ControlSize::Regular))]
    pub gap: Option<f32>,
    /// Space above a title that follows another block, past the one between two blocks. `None` is [`gap_md`](telar_components::metrics::gap_md).
    #[token(or = || metrics::gap_md(ControlSize::Regular))]
    pub title_gap: Option<f32>,
    /// Space between the items of a list whose items do not stand apart, and between what each holds. `None` is [`gap_xs`](telar_components::metrics::gap_xs).
    #[token(or = || metrics::gap_xs(ControlSize::Regular))]
    pub item_gap: Option<f32>,
    /// Space between the bar of a quote and what it quotes. `None` is [`gap_lg`](telar_components::metrics::gap_lg).
    #[token(or = || metrics::gap_lg(ControlSize::Regular))]
    pub quote_pad: Option<f32>,
    /// Width of the bar of a quote. `None` is twice [`border_width_strong`](telar_components::metrics::border_width_strong).
    #[token(or = || metrics::border_width_strong() * 2.0)]
    pub quote_bar: Option<f32>,
    /// The least height of the place a picture alone in its paragraph will take, while it is on its way. `None` is four times [`control_height`](telar_components::metrics::control_height).
    #[token(or = || metrics::control_height(ControlSize::Regular) * 4.0)]
    pub picture_height: Option<f32>,
    /// How large a code among words is drawn, times the words around it, since a monospace face looks larger than another at the same size. `None` is `0.9`.
    #[token(or = || 0.9)]
    pub code_scale: Option<f32>,
    /// How large the footnotes are drawn, times the text of the document. `None` is `0.875`.
    #[token(or = || 0.875)]
    pub notes_scale: Option<f32>,
    /// How large the number that refers to a footnote is drawn, times the words it follows. `None` is `0.75`.
    #[token(or = || 0.75)]
    pub reference_scale: Option<f32>,
    /// How large the address said after a link to somewhere other than its words read is drawn, times those words. `None` is `0.85`.
    #[token(or = || 0.85)]
    pub address_scale: Option<f32>,
}

/// Which links the application draws itself, and with what.
#[derive(Clone, Copy)]
pub(crate) struct Citations {
    pub(crate) template: Template<Memo<Citation>>,
    pub(crate) is_citation: Option<Handler<fn(Link) -> bool>>,
}

impl Citations {
    /// Whether `link`, which goes to `destination`, is one: every link that leaves the application, where it does not say which are.
    pub(crate) fn take(&self, link: &Link, destination: &Destination) -> bool {
        self.template.is_handed()
            && match &self.is_citation {
                Some(is_citation) => is_citation.run(link.clone()),
                None => matches!(destination, Destination::External(_)),
            }
    }
}

/// Which blocks of code the application draws itself, with what, and what it adds to the others.
#[derive(Clone, Copy)]
pub(crate) struct Fences {
    pub(crate) template: Template<Memo<CodeBlock>>,
    pub(crate) is_own: Option<Handler<fn(Arc<str>) -> bool>>,
    pub(crate) action: Template<Memo<CodeBlock>>,
}

impl Fences {
    /// Whether the application draws a block whose fence says `info`.
    pub(crate) fn take(&self, info: &Arc<str>) -> bool {
        let is_own = |is_own: &Handler<fn(Arc<str>) -> bool>| is_own.run(Arc::clone(info));
        self.template.is_handed() && self.is_own.as_ref().is_none_or(is_own)
    }

    /// The controls it adds to `block`, not handed where it adds none.
    pub(crate) fn action_of(&self, block: Memo<CodeBlock>) -> Children {
        let action = self.action;
        match action.is_handed() {
            true => Children::new(move || action.build(block)),
            false => Children::default(),
        }
    }
}

/// What the application says of where a link goes.
#[derive(Clone, Copy, Default)]
pub(crate) struct Resolve(pub(crate) Option<Handler<fn(Link) -> Option<Destination>>>);

impl Resolve {
    /// Where `link` goes: where the application says, a title of the document `has_title` knows, or an outside address. `None` where it goes nowhere the application opens.
    pub(crate) fn destination(
        self,
        link: &Link,
        has_title: impl FnOnce(&str) -> bool,
    ) -> Option<Destination> {
        let resolved = self.0.and_then(|resolve| resolve.run(link.clone()));
        let read = || match link.address.strip_prefix('#') {
            Some(name) => has_title(name).then(|| Destination::page_anchor(name)),
            None => link.uri().map(Destination::External),
        };
        let destination = resolved.or_else(read)?;
        let is_open = match &destination {
            Destination::External(uri) => telar::surface_uri_schemes().check(uri).is_ok(),
            _ => true,
        };
        is_open.then_some(destination)
    }
}

/// Where the application has the pictures of a text, for one that fetches them.
#[derive(Clone, Copy)]
pub(crate) struct Pictures(pub(crate) Option<Handler<fn(Picture) -> ImageSource>>);

impl Pictures {
    /// Where `picture` stands, followed: not to be had where the application fetches none.
    pub(crate) fn source(self, picture: &Picture) -> ImageSource {
        self.0
            .map_or(ImageSource::Failed, |source| source.run(picture.clone()))
    }

    /// Whether `picture` is drawn, here or on its way, and not its words in its place.
    pub(crate) fn draw(self, picture: &Picture) -> bool {
        self.source(picture) != ImageSource::Failed
    }
}

/// What a document is drawn with, wherever in it.
#[derive(Clone)]
pub(crate) struct Drawing {
    pub(crate) languages: Rc<Grammars>,
    /// Whether code shows the numbers of its lines.
    pub(crate) line_numbers: bool,
    /// What a title of the first level is drawn and heard as.
    pub(crate) heading_level: HeadingLevel,
    /// Whether a title is a place on the page.
    pub(crate) anchors: bool,
    /// Whether the rows its blocks stand in are the places on the page, which they are built or not, and not the boxes in them.
    pub(crate) in_rows: bool,
    pub(crate) resolve: Resolve,
    pub(crate) pictures: Pictures,
    pub(crate) citations: Citations,
    pub(crate) fences: Fences,
    pub(crate) on_task: Option<Handler<fn(TaskMarker)>>,
    pub(crate) outline: Memo<Rc<Outline>>,
    /// The box the document is drawn in, which tells its footnotes from those of another document on the page.
    pub(crate) root: ReadSignal<Option<NodeId>>,
}

impl Drawing {
    /// The level a title written at `level` is drawn and heard at.
    pub(crate) fn level(&self, level: HeadingLevel) -> HeadingLevel {
        let shifted = level.get() + self.heading_level.get() - 1;
        HeadingLevel::new(shifted).unwrap_or(HeadingLevel::Six)
    }

    /// Where `link` goes, as [`Resolve::destination`] says.
    pub(crate) fn destination(&self, link: &Link) -> Option<Destination> {
        let has_title = |name: &str| self.outline.with(|outline| outline.has_title(name));
        self.resolve.destination(link, has_title)
    }

    /// `link`, which goes to `destination`, as the citation its `words` are, where the application draws it as one.
    pub(crate) fn citation(
        &self,
        link: &Link,
        words: &str,
        destination: &Destination,
    ) -> Option<Citation> {
        if !self.citations.take(link, destination) {
            return None;
        }
        let number = self.outline.with(|outline| outline.cited(link))?;
        Some(self.cited(link.clone(), words, number, destination.clone()))
    }

    /// The reference to the footnote of `label`, numbered `number`, as a citation, where the application draws it as one.
    pub(crate) fn footnote_citation(&self, label: &str, number: usize) -> Option<Citation> {
        let link = Link {
            address: format!("{FOOTNOTE}{label}").into(),
            title: None,
        };
        let destination = Destination::page_anchor(&*self.note_name(number));
        let is_one = self.citations.take(&link, &destination);
        is_one.then(|| self.cited(link, label, number, destination))
    }

    fn cited(&self, link: Link, words: &str, number: usize, destination: Destination) -> Citation {
        let site = match &destination {
            Destination::External(uri) => crate::view::true_address::site(uri),
            _ => None,
        };
        Citation {
            link,
            words: words.into(),
            number,
            destination,
            site,
        }
    }

    /// The name the footnote of `number` is reached by.
    pub(crate) fn note_name(&self, number: usize) -> Arc<str> {
        format!("note-{}-{number}", self.place()).into()
    }

    /// The name the place the footnote of `number` is referred to from is reached by.
    pub(crate) fn reference_name(&self, number: usize) -> Arc<str> {
        format!("note-{}-{number}-from", self.place()).into()
    }

    /// A link to that place, from the footnote.
    pub(crate) fn back_from(&self, number: usize) -> LinkTarget {
        let drawing = self.clone();
        LinkTarget::of(move || Destination::page_anchor(drawing.reference_name(number)))
    }

    /// Which of the page's boxes the document is drawn in: the lower half of the node's number, which no two boxes there at once share.
    fn place(&self) -> u32 {
        self.root.get().map_or(0, |node| u64::from(node) as u32)
    }
}

/// What a run marked as `marks` declares over the words around it, underlined where it is a link.
pub(crate) fn declared(marks: Marks, is_link: bool) -> Declared {
    let mut over = Declared::default();
    if marks.emphasis {
        over = over.with_font_style(FontStyle::Italic);
    }
    if marks.strong {
        over = over.with_font_weight(metrics::strong_weight());
    }
    if marks.strikethrough {
        over = over.with_strikethrough(true);
    }
    if marks.code {
        over = over
            .with_font_family(use_theme_tokens().font_family_mono())
            .with_font_size(telar::TextLength::Em(
                MarkdownTokens::current().code_scale(),
            ));
    }
    if is_link {
        over = over.with_underline(true).with_color(link_ink());
    }
    over
}

/// Where the item at `index` stands among `count`, in a list `depth` others hold, as a reader counts them.
pub(crate) fn place(depth: usize, index: usize, count: usize) -> SetPosition {
    let counted =
        |n: usize| NonZeroU32::new(u32::try_from(n).unwrap_or(u32::MAX)).unwrap_or(NonZeroU32::MIN);
    SetPosition {
        level: counted(depth + 1),
        position: counted(index + 1),
        size: Some(counted(count)),
    }
}

/// The ink of what goes somewhere: the theme's `primary`, taken toward the ink as far as it must go to read.
pub(crate) fn link_ink() -> Color {
    let theme = use_theme_tokens();
    metrics::readable_on(theme.primary(), theme.surface())
}

/// The direction `kind` reads in: that of the first letter in it that has one. `None` where none does, and for code, which says its own.
pub(crate) fn direction(kind: &BlockKind) -> Option<Direction> {
    match kind {
        BlockKind::Quote { blocks, .. } | BlockKind::Footnote { blocks, .. } => {
            direction_of(blocks)
        }
        BlockKind::List { items, .. } => items.iter().find_map(|item| direction_of(&item.blocks)),
        BlockKind::Picture(picture) => Direction::of_text(&picture.description),
        kind => words_of(kind).find_map(|words| {
            words
                .runs
                .iter()
                .filter(|run| !run.marks.code && !matches!(run.held, Some(Held::Footnote(_))))
                .find_map(|run| Direction::of_text(&words.text[run.range.clone()]))
        }),
    }
}

pub(crate) fn direction_of(blocks: &Blocks) -> Option<Direction> {
    blocks.iter().find_map(|block| direction(&block.kind))
}

/// The words `blocks` start with, for what stands beside them and is named by them.
pub(crate) fn first_words(blocks: &Blocks) -> Option<String> {
    let words = blocks.iter().find_map(|block| match &block.kind {
        BlockKind::Quote { blocks, .. } => first_words(blocks),
        kind => words_of(kind).next().map(|words| words.text.to_string()),
    })?;
    (!words.trim().is_empty()).then_some(words)
}
