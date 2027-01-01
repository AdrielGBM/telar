//! The words of a block, drawn as one paragraph: its marks as styles, its links as links, and its references to footnotes as marks among them.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, Destination, HeadingLevel, LayoutError, LayoutItem, LayoutStyle, PageAnchor, Props,
    Reactive, ReadSignal, Role, Text, TextAlign, TextRun, TextWrap, Uri, box_item, memo,
    use_theme_tokens,
};
use telar_components::metrics;

use crate::document::{Held, Link, Marks, Picture, Words};
use crate::handed::Citation;
use crate::view::citation_mark::{CitationMarkProps, citation_mark};
use crate::view::drawing::{Drawing, declared};
use crate::view::external_mark::{ExternalMarkProps, external_mark};
use crate::view::picture_box::{PictureBoxProps, picture_box};
use crate::view::reference_mark::{ReferenceMarkProps, reference_mark};
use crate::view::true_address::{HELD, elsewhere};

/// One stretch of a paragraph, drawn alike.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    /// Words, and where they go.
    Said {
        text: String,
        marks: Marks,
        to: Option<Destination>,
    },
    /// The mark after a link that leaves the application, and where it goes when its words read as an address of somewhere else.
    Leaves { elsewhere: Option<String> },
    /// A link the application draws, and the footnote that goes back to it, for the first reference to one.
    Cites {
        cited: Citation,
        note: Option<usize>,
    },
    /// A picture drawn among the words, and where it goes, for one that is a link.
    Pictured {
        picture: Picture,
        to: Option<Destination>,
    },
    /// The number of a footnote, and whether its note goes back to it.
    Reference { number: usize, is_first: bool },
}

impl Piece {
    /// What a piece in the same place must share with this one to be drawn by the same run.
    fn kind(&self) -> (u8, usize) {
        match self {
            Self::Said { .. } => (0, 0),
            Self::Leaves { .. } => (1, 0),
            Self::Reference { number, .. } => (2, *number),
            Self::Cites { .. } => (3, 0),
            Self::Pictured { .. } => (4, 0),
        }
    }
}

/// `words` cut into what is drawn alike, the pictures among them that `draws` takes drawn.
pub(crate) fn pieces(
    words: &Words,
    drawing: &Drawing,
    draws: impl Fn(&Picture) -> bool,
) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(words.runs.len());
    for (place, run) in words.runs.iter().enumerate() {
        let to = link_of(run.held.as_ref()).and_then(|link| drawing.destination(&link));
        let said = &words.text[run.range.clone()];
        if let (Some(Held::Link(link)), Some(to)) = (&run.held, &to) {
            if let Some(Piece::Cites { cited, .. }) = pieces.last_mut()
                && cited.link == *link
            {
                cited.words = format!("{}{said}", cited.words).into();
                continue;
            }
            if let Some(cited) = drawing.citation(link, said, to) {
                pieces.push(Piece::Cites { cited, note: None });
                continue;
            }
        }
        let number = match &run.held {
            Some(Held::Footnote(label)) => drawing.outline.with(|outline| {
                let number = outline.number(label)?;
                Some((number, outline.goes_back_to(number, words, place)))
            }),
            _ => None,
        };
        pieces.push(match (number, &run.held) {
            (Some((number, is_first)), _) => match drawing.footnote_citation(said, number) {
                Some(cited) => Piece::Cites {
                    cited,
                    note: is_first.then_some(number),
                },
                None => Piece::Reference { number, is_first },
            },
            (None, Some(Held::Picture(picture))) if draws(picture) => Piece::Pictured {
                to: to.filter(|_| picture.link.is_some()),
                picture: picture.clone(),
            },
            (None, Some(Held::Picture(picture))) if said.is_empty() => Piece::Said {
                text: picture.address.to_string(),
                marks: run.marks,
                to,
            },
            _ => Piece::Said {
                text: said.to_owned(),
                marks: run.marks,
                to,
            },
        });
    }
    with_marks(pieces)
}

/// `pieces` with the mark of each link that leaves the application after the last of its words.
fn with_marks(pieces: Vec<Piece>) -> Vec<Piece> {
    let text: String = pieces
        .iter()
        .map(|piece| match piece {
            Piece::Said { text, .. } => text.as_str(),
            Piece::Pictured { picture, .. } => stands_for(picture),
            _ => HELD,
        })
        .collect();
    let mut marked = Vec::with_capacity(pieces.len());
    let mut leaving: Option<(Uri, Range<usize>)> = None;
    let mut at = 0;
    for piece in pieces {
        let (length, to) = match &piece {
            Piece::Said { text, to, .. } => (text.len(), to.as_ref()),
            Piece::Pictured { picture, to } => (stands_for(picture).len(), to.as_ref()),
            _ => (HELD.len(), None),
        };
        let uri = to.and_then(|to| match to {
            Destination::External(uri) => Some(uri.clone()),
            _ => None,
        });
        let is_same = leaving.as_ref().map(|(to, _)| to) == uri.as_ref();
        if !is_same {
            marked.extend(leaving.take().map(|link| mark_of(&text, link)));
        }
        if let Some(uri) = uri {
            leaving.get_or_insert((uri, at..at)).1.end = at + length;
        }
        at += length;
        marked.push(piece);
    }
    marked.extend(leaving.map(|link| mark_of(&text, link)));
    marked
}

/// What a picture drawn is read as, where its words are looked at for an address.
fn stands_for(picture: &Picture) -> &str {
    match &*picture.description {
        "" => HELD,
        words => words,
    }
}

fn mark_of(text: &str, (uri, words): (Uri, Range<usize>)) -> Piece {
    Piece::Leaves {
        elsewhere: elsewhere(text, words, &uri),
    }
}

/// Where what a run holds goes: a picture that is no link of its own, to itself.
fn link_of(held: Option<&Held>) -> Option<Link> {
    match held? {
        Held::Link(link) => Some(link.clone()),
        Held::Picture(picture) => Some(link_to(picture)),
        Held::Footnote(_) => None,
    }
}

/// Where `picture` goes as its words.
pub(crate) fn link_to(picture: &Picture) -> Link {
    picture.link.clone().unwrap_or_else(|| Link {
        address: Arc::clone(&picture.address),
        title: picture.title.clone(),
    })
}

/// `picture` in the words that describe it, which go to it.
pub(crate) fn words_for(picture: &Picture) -> Words {
    let text = match picture.description.is_empty() {
        true => Arc::clone(&picture.address),
        false => Arc::clone(&picture.description),
    };
    let run = crate::document::Run {
        range: 0..text.len(),
        marks: Marks::default(),
        held: Some(Held::Picture(picture.clone())),
    };
    Words {
        text,
        runs: Rc::new([run]),
    }
}

/// What a [`paragraph`] draws.
#[derive(Props)]
pub(crate) struct ParagraphProps {
    #[props(into)]
    pub(crate) words: Reactive<Words>,
    pub(crate) drawing: Drawing,
    /// The title it is, for one that is.
    #[props(some, default)]
    pub(crate) heading: Option<Reactive<HeadingLevel>>,
    /// The name it is reached by.
    #[props(some, default)]
    pub(crate) anchor: Option<Reactive<Arc<str>>>,
    /// Which side its lines keep to.
    #[props(default)]
    pub(crate) align: TextAlign,
}

/// Words as one text that wraps, in the style of the text around it, or in a title's.
pub(crate) fn paragraph(props: ParagraphProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ParagraphProps {
        words,
        drawing,
        heading,
        anchor,
        align,
    } = props;
    let held = drawing.clone();
    let source = move || {
        let pieces = pieces(&words.get(), &drawing, |picture| {
            drawing.pictures.draw(picture)
        });
        pieces.into_iter().enumerate().collect::<Vec<_>>()
    };
    let runs = TextRun::each(
        source,
        |(place, piece): &(usize, Piece)| (*place, piece.kind()),
        move |piece| run(piece, &held),
    );
    let layout = LayoutStyle::new().shrink(1.0).min_width(0.0);
    let text = Text::runs(vec![runs], layout, move |inherited| {
        let style = inherited
            .with_text_wrap(TextWrap::Wrap)
            .with_text_align(align);
        match heading {
            Some(level) => {
                let size = style.font_size * metrics::heading_scale(level.get());
                style
                    .with_font_size(size)
                    .with_font_weight(metrics::strong_weight())
            }
            None => style,
        }
    })?;
    let text = match heading {
        Some(level) => text.a11y_role(Reactive::of(move || Role::Heading(level.get()))),
        None => text,
    };
    Ok(match anchor {
        Some(anchor) => box_item(text.page_anchor(move || anchor.get())),
        None => box_item(text),
    })
}

/// The run that draws `piece`, and follows it while it stays of its kind.
fn run(piece: ReadSignal<(usize, Piece)>, drawing: &Drawing) -> Result<Vec<TextRun>, LayoutError> {
    let run = match piece.peek().1.clone() {
        Piece::Said { .. } => TextRun::new(move || {
            piece.with(|(_, piece)| match piece {
                Piece::Said { text, .. } => text.clone(),
                _ => String::new(),
            })
        })
        .declaring(move || {
            piece.with(|(_, piece)| match piece {
                Piece::Said { marks, to, .. } => declared(*marks, to.is_some()),
                _ => Default::default(),
            })
        })
        .fill(move || {
            let is_code =
                piece.with(|(_, piece)| matches!(piece, Piece::Said { marks, .. } if marks.code));
            is_code.then(|| use_theme_tokens().surface_alt())
        })
        .to(move || {
            piece.with(|(_, piece)| match piece {
                Piece::Said { to, .. } => to.clone(),
                _ => None,
            })
        }),
        Piece::Leaves { .. } => {
            let props = ExternalMarkProps::props().elsewhere(Reactive::of(move || {
                piece.with(|(_, piece)| match piece {
                    Piece::Leaves { elsewhere } => elsewhere.clone(),
                    _ => None,
                })
            }));
            TextRun::holding(external_mark(props.build())?)
        }
        Piece::Cites { cited, .. } => {
            let now = memo(move || match piece.get().1 {
                Piece::Cites { cited, .. } => cited,
                _ => cited.clone(),
            });
            let props = CitationMarkProps::props()
                .cited(now)
                .note(Reactive::of(move || {
                    piece.with(|(_, piece)| match piece {
                        Piece::Cites { note, .. } => *note,
                        _ => None,
                    })
                }))
                .drawing(drawing.clone());
            TextRun::holding(citation_mark(props.build())?)
        }
        Piece::Pictured { picture, .. } => {
            let now = memo(move || match piece.get().1 {
                Piece::Pictured { picture, .. } => picture,
                _ => picture.clone(),
            });
            let props = PictureBoxProps::props()
                .picture(now)
                .among_words(true)
                .drawing(drawing.clone());
            TextRun::holding(picture_box(props.build())?)
        }
        Piece::Reference { number, .. } => {
            let props = ReferenceMarkProps::props()
                .number(number)
                .is_first(Reactive::of(move || {
                    piece
                        .with(|(_, piece)| matches!(piece, Piece::Reference { is_first: true, .. }))
                }))
                .drawing(drawing.clone());
            TextRun::holding(reference_mark(props.build())?)
        }
    };
    Ok(vec![run])
}
