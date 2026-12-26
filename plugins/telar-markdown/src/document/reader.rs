//! A stretch of a Markdown text read into blocks.

use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use pulldown_cmark::{
    Alignment, BlockQuoteKind, BrokenLink, BrokenLinkCallback, CodeBlockKind, CowStr, Event,
    LinkType, Options, Parser, Tag, TagEnd,
};
use telar::HeadingLevel;

use super::emphasis::Divided;
use super::names::{Definition, Definitions, Known, Name};
use super::words::{OpenWords, shown_html};
use super::{
    Alert, Block, BlockId, BlockKind, Blocks, CellAlign, Item, Link, MAX_NESTING, Row, TaskMarker,
    Words,
};

/// What a stretch of a text reads as.
#[derive(Debug, Default)]
pub(super) struct Reading {
    pub(super) blocks: Vec<Rc<Block>>,
    /// The links it names somewhere else, in no order.
    pub(super) asked: Vec<Asked>,
    pub(super) defined: Definitions,
    /// How many of its blocks stand before the first table with more short rows than the parser fills, whose rest it reads by how much it filled.
    pub(super) sound: usize,
}

/// A link written by its name, and what that was found to be.
#[derive(Clone, Debug)]
pub(super) struct Asked {
    pub(super) at: usize,
    pub(super) name: Name,
    pub(super) answer: Option<Link>,
}

/// Reads what is `within` the text `source`, which starts and ends with a line, with what is `known` to be defined elsewhere in it. `given` counts the ids given.
pub(super) fn read(
    source: &str,
    within: Range<usize>,
    known: Known<'_>,
    given: &mut u64,
) -> Reading {
    let stretch = &source[within.clone()];
    let footnotes = known.footnotes_for(stretch);
    let text = match footnotes.is_empty() {
        true => Cow::Borrowed(stretch),
        false => Cow::Owned(format!("{footnotes}{stretch}")),
    };
    let divided = Divided::of(&text);
    let place = |range: Range<usize>| {
        let range = divided.as_written(range);
        let start = range.start.checked_sub(footnotes.len())?;
        Some(within.start + start..within.start + range.end - footnotes.len())
    };
    let asked = RefCell::new(Vec::new());
    let ask = |name: &str, range: Range<usize>, own: Option<Link>| {
        let name = Name::of_link(&divided.undivided(name));
        let answer = known.link(&name).cloned().or(own);
        let at = place(range).map_or(within.start, |range| range.start);
        let link = answer.clone();
        asked.borrow_mut().push(Asked { at, name, answer });
        link
    };
    let undefined = |link: BrokenLink<'_>| {
        let link = ask(&link.reference, link.span, None)?;
        let title = link.title.as_deref().unwrap_or_default().to_owned();
        Some((link.address.to_string().into(), title.into()))
    };
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM;
    let parser = Parser::new_with_broken_link_callback(&divided.text, options, Some(undefined));
    let mut defined = links_defined(&parser, &divided, &place);
    let mut events = parser.into_offset_iter().filter_map(|(event, range)| {
        let event = meaning(undivided(event, &divided), &range, &ask);
        Some((event, place(range)?))
    });
    let mut reader = Reader {
        source,
        given: *given,
        blocks: Vec::new(),
        open: Vec::new(),
        paragraph: None,
        table: None,
        footnotes: Vec::new(),
        sound: None,
    };
    while let Some((event, range)) = events.next() {
        reader.read(event, range, &mut events);
    }
    reader.close_paragraph();
    let footnotes = std::mem::take(&mut reader.footnotes).into_iter();
    footnotes.for_each(|footnote| defined.add_footnote(footnote));
    *given = reader.given;
    let sound = reader.sound.unwrap_or(reader.blocks.len());
    let blocks = reader.blocks;
    drop(events);
    Reading {
        blocks,
        asked: asked.into_inner(),
        defined,
        sound,
    }
}

/// The links `parser` found defined, in the order they are written.
fn links_defined<'e, F: BrokenLinkCallback<'e>>(
    parser: &Parser<'e, F>,
    divided: &Divided<'_>,
    place: &impl Fn(Range<usize>) -> Option<Range<usize>>,
) -> Definitions {
    let links = parser.reference_definitions().iter();
    let mut links: Vec<Definition<Link>> = links
        .filter_map(|(name, link)| {
            let title = link.title.as_deref().unwrap_or_default();
            Some(Definition {
                at: place(link.span.clone())?.start,
                name: Name::of_link(&divided.undivided(name)),
                says: link_to(&divided.undivided(&link.dest), &divided.undivided(title)),
            })
        })
        .collect();
    links.sort_by_key(|link| link.at);
    let mut defined = Definitions::default();
    links.into_iter().for_each(|link| defined.add_link(link));
    defined
}

fn link_to(address: &str, title: &str) -> Link {
    Link {
        address: address.into(),
        title: (!title.is_empty()).then(|| title.into()),
    }
}

/// `event` with a link written by its name going where that name was first defined to go, which `ask` answers handed where the parser found it to.
fn meaning<'e>(
    event: Event<'e>,
    range: &Range<usize>,
    ask: &impl Fn(&str, Range<usize>, Option<Link>) -> Option<Link>,
) -> Event<'e> {
    let Event::Start(
        Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }
        | Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        },
    ) = &event
    else {
        return event;
    };
    if !matches!(
        link_type,
        LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut
    ) {
        return event;
    }
    let own = link_to(dest_url, title);
    let Some(link) = ask(id, range.clone(), Some(own)) else {
        return event;
    };
    let (link_type, id) = (*link_type, id.clone());
    let dest_url = link.address.to_string().into();
    let title = link.title.as_deref().unwrap_or_default().to_owned().into();
    Event::Start(match event {
        Event::Start(Tag::Image { .. }) => Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        },
        _ => Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        },
    })
}

struct Reader<'a> {
    source: &'a str,
    /// How many ids were given.
    given: u64,
    /// The blocks read so far of the innermost thing that is open, or of the document.
    blocks: Vec<Rc<Block>>,
    open: Vec<Open>,
    paragraph: Option<OpenParagraph>,
    table: Option<OpenTable>,
    footnotes: Vec<Definition<Arc<str>>>,
    /// See [`Reading::sound`].
    sound: Option<usize>,
}

/// Something being read that holds blocks, or items that do.
struct Open {
    id: BlockId,
    kind: OpenKind,
    /// The blocks read before it, of what it stands in.
    before: Vec<Rc<Block>>,
}

enum OpenKind {
    Quote(Option<Alert>),
    List {
        first: Option<u64>,
        loose: bool,
        items: Vec<Item>,
    },
    Item(Option<TaskMarker>),
    Footnote(Arc<str>),
}

/// Words being read: a title's where it has a level.
struct OpenParagraph {
    id: BlockId,
    source: Range<usize>,
    level: Option<HeadingLevel>,
    words: OpenWords,
}

struct OpenTable {
    id: BlockId,
    source: Range<usize>,
    columns: Rc<[Option<CellAlign>]>,
    head: Rc<[Words]>,
    rows: Vec<Row>,
    cells: Vec<Words>,
}

impl Reader<'_> {
    fn id(&mut self) -> BlockId {
        self.given += 1;
        BlockId(self.given)
    }

    /// How many blocks were read of the outermost level, those of what is open aside.
    fn outermost_blocks(&self) -> usize {
        let outermost = self.open.first();
        outermost.map_or(self.blocks.len(), |open| open.before.len())
    }

    /// Reads `event`, and from `after` what is read together with it.
    fn read<'e>(
        &mut self,
        event: Event<'e>,
        source: Range<usize>,
        after: &mut impl Iterator<Item = (Event<'e>, Range<usize>)>,
    ) {
        let goes_on = matches!(
            event,
            Event::Start(Tag::TableHead | Tag::TableRow | Tag::TableCell) | Event::End(_)
        );
        if self.paragraph.is_none() && !goes_on && self.table.is_some() {
            self.sound.get_or_insert(self.outermost_blocks());
            self.close_table(source.start);
        }
        match event {
            Event::Start(tag) => self.start(tag, source, after),
            Event::End(tag) => self.end(tag, source),
            Event::Rule => self.add(source, BlockKind::Rule),
            Event::TaskListMarker(checked) => {
                let item = self.open.last_mut().map(|open| &mut open.kind);
                if let Some(OpenKind::Item(task)) = item {
                    *task = Some(TaskMarker { checked, source });
                }
            }
            words => self.say(words, source),
        }
    }

    fn start<'e>(
        &mut self,
        tag: Tag<'e>,
        source: Range<usize>,
        after: &mut impl Iterator<Item = (Event<'e>, Range<usize>)>,
    ) {
        match tag {
            Tag::Paragraph => {
                // Only a list whose items stand apart has its words in paragraphs.
                if let [.., list, item] = &mut self.open[..]
                    && let (OpenKind::List { loose, .. }, OpenKind::Item(_)) =
                        (&mut list.kind, &item.kind)
                {
                    *loose = true;
                }
                self.open_paragraph(source, None);
            }
            Tag::Heading { level, .. } => self.open_paragraph(source, Some(level_of(level))),
            Tag::TableCell => self.open_paragraph(source, None),
            Tag::BlockQuote(kind) => {
                self.open(OpenKind::Quote(kind.map(alert_of)), source, after);
            }
            Tag::List(first) => {
                let list = OpenKind::List {
                    first,
                    loose: false,
                    items: Vec::new(),
                };
                self.open(list, source, after);
            }
            Tag::Item => self.open(OpenKind::Item(None), source, after),
            Tag::FootnoteDefinition(label) => {
                self.footnotes.push(Definition {
                    at: source.start,
                    name: Name::of_footnote(&label),
                    says: Arc::from(&*label),
                });
                self.open(OpenKind::Footnote(Arc::from(&*label)), source, after);
            }
            Tag::CodeBlock(kind) => {
                let code = gathered(after);
                let block = code_block(&kind, &code, &self.source[source.clone()]);
                self.add(source, block);
            }
            Tag::HtmlBlock => {
                let shown = Words::plain(&shown_html(&gathered(after)));
                if !shown.text.is_empty() {
                    self.add(source, BlockKind::Words(shown));
                }
            }
            Tag::Table(columns) => {
                self.close_paragraph();
                self.table = Some(OpenTable {
                    id: self.id(),
                    source,
                    columns: columns.into_iter().map(align_of).collect(),
                    head: Rc::default(),
                    rows: Vec::new(),
                    cells: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {}
            words => self.say(Event::Start(words), source),
        }
    }

    fn end(&mut self, tag: TagEnd, source: Range<usize>) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => self.close_paragraph(),
            TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item | TagEnd::FootnoteDefinition => {
                self.close(source)
            }
            TagEnd::TableCell => {
                let words = self.paragraph.take().map(|open| open.words.finish());
                if let Some(table) = &mut self.table {
                    table.cells.extend(words);
                }
            }
            TagEnd::TableHead => {
                if let Some(table) = &mut self.table {
                    table.head = std::mem::take(&mut table.cells).into();
                }
            }
            TagEnd::TableRow => {
                let id = self.id();
                let source = self.within_lines(source);
                if let Some(table) = &mut self.table {
                    let cells: Rc<[Words]> = std::mem::take(&mut table.cells).into();
                    // The row the parser gave up filling is read again as words after the table.
                    if cells.len() == table.columns.len() {
                        table.rows.push(Row { id, source, cells });
                    }
                }
            }
            TagEnd::Table => self.close_table(source.end),
            words => self.say(Event::End(words), source),
        }
    }

    /// Ends the table being read, if there is one, at `end`: where it ends, or where the parser, which fills the cells short rows leave out up to a number, gave up and reads on as if still inside it.
    fn close_table(&mut self, end: usize) {
        if let Some(table) = self.table.take() {
            let kind = BlockKind::Table {
                columns: table.columns,
                head: table.head,
                rows: table.rows.into(),
            };
            self.push(table.id, table.source.start..end, kind);
        }
    }

    /// Adds `event` to the words being read, or to new ones: an item of a list whose items stand together holds its words with no paragraph around them.
    fn say(&mut self, event: Event<'_>, source: Range<usize>) {
        if self.paragraph.is_none() {
            self.open_paragraph(source.clone(), None);
        }
        if let Some(open) = &mut self.paragraph {
            open.source.end = open.source.end.max(source.end);
            open.words.read(event);
        }
    }

    fn open_paragraph(&mut self, source: Range<usize>, level: Option<HeadingLevel>) {
        self.close_paragraph();
        self.paragraph = Some(OpenParagraph {
            id: self.id(),
            source,
            level,
            words: OpenWords::default(),
        });
    }

    fn close_paragraph(&mut self) {
        let Some(open) = self.paragraph.take() else {
            return;
        };
        let words = open.words.finish();
        let kind = match (open.level, words.only_picture()) {
            (Some(level), _) => BlockKind::Heading { level, words },
            (None, Some(picture)) => BlockKind::Picture(picture.clone()),
            (None, None) if words.text.is_empty() => return,
            (None, None) => BlockKind::Words(words),
        };
        self.push(open.id, open.source, kind);
    }

    /// Opens what holds blocks, or reads it as plain words where it stands too deep.
    fn open<'e>(
        &mut self,
        kind: OpenKind,
        source: Range<usize>,
        after: &mut impl Iterator<Item = (Event<'e>, Range<usize>)>,
    ) {
        self.close_paragraph();
        let around = self.open.iter();
        let nesting = around.filter(|open| !matches!(open.kind, OpenKind::Item(_)));
        if !matches!(kind, OpenKind::Item(_)) && nesting.count() >= MAX_NESTING {
            skip_to_end(after);
            let written = Words::plain(&self.source[source.clone()]);
            return self.add(source, BlockKind::Words(written));
        }
        let id = self.id();
        self.open.push(Open {
            id,
            kind,
            before: std::mem::take(&mut self.blocks),
        });
    }

    fn close(&mut self, source: Range<usize>) {
        self.close_paragraph();
        let Some(Open { id, kind, before }) = self.open.pop() else {
            return;
        };
        let blocks: Blocks = std::mem::replace(&mut self.blocks, before).into();
        match kind {
            OpenKind::Quote(alert) => self.push(id, source, BlockKind::Quote { alert, blocks }),
            OpenKind::Footnote(label) => {
                self.push(id, source, BlockKind::Footnote { label, blocks });
            }
            OpenKind::List {
                first,
                loose,
                items,
            } => {
                // The parser takes a list as far as the definitions of links under it, which are no part of it.
                let end = items
                    .last()
                    .map_or(source.end, |last: &Item| last.source.end);
                let source = source.start..end;
                let items = items.into();
                let list = BlockKind::List {
                    first,
                    loose,
                    items,
                };
                self.push(id, source, list);
            }
            OpenKind::Item(task) => {
                let source = self.within_lines(source);
                let list = self.open.last_mut().map(|open| &mut open.kind);
                if let Some(OpenKind::List { items, .. }) = list {
                    items.push(Item {
                        id,
                        source,
                        task,
                        blocks,
                    });
                }
            }
        }
    }

    fn add(&mut self, source: Range<usize>, kind: BlockKind) {
        self.close_paragraph();
        let id = self.id();
        self.push(id, source, kind);
    }

    fn push(&mut self, id: BlockId, source: Range<usize>, kind: BlockKind) {
        let source = self.within_lines(source);
        self.blocks.push(Rc::new(Block {
            id,
            source,
            settled: false,
            kind,
        }));
    }

    /// `source` without the end of its last line, nor the empty lines after it.
    fn within_lines(&self, source: Range<usize>) -> Range<usize> {
        let written = self.source[source.clone()].trim_end().len();
        source.start..source.start + written
    }
}

/// Passes over what is left of the element that has just started.
fn skip_to_end<'e>(after: &mut impl Iterator<Item = (Event<'e>, Range<usize>)>) {
    let mut open = 1;
    for (event, _) in after {
        match event {
            Event::Start(_) => open += 1,
            Event::End(_) => open -= 1,
            _ => {}
        }
        if open == 0 {
            return;
        }
    }
}

/// What is written in the element that has just started, which holds only text.
fn gathered<'e>(after: &mut impl Iterator<Item = (Event<'e>, Range<usize>)>) -> String {
    let mut text = String::new();
    for (event, _) in after {
        match event {
            Event::Text(said) | Event::Html(said) => text.push_str(&said),
            Event::End(_) => break,
            _ => {}
        }
    }
    text
}

fn code_block(kind: &CodeBlockKind<'_>, code: &str, written: &str) -> BlockKind {
    let lines = code.lines().count();
    let (info, closed) = match kind {
        CodeBlockKind::Indented => ("", true),
        CodeBlockKind::Fenced(info) => (&**info, written.lines().count() > 1 + lines),
    };
    BlockKind::Code {
        info: info.into(),
        code: code.strip_suffix('\n').unwrap_or(code).into(),
        closed,
    }
}

/// `event` without the dividers written into the text for it to be read.
fn undivided<'e>(event: Event<'e>, divided: &Divided<'_>) -> Event<'e> {
    let clean = |text: CowStr<'e>| match divided.undivided(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(clean) => clean.into(),
    };
    match event {
        Event::Text(text) => Event::Text(clean(text)),
        Event::Code(code) => Event::Code(clean(code)),
        Event::Html(html) => Event::Html(clean(html)),
        Event::InlineHtml(html) => Event::InlineHtml(clean(html)),
        Event::FootnoteReference(label) => Event::FootnoteReference(clean(label)),
        Event::Start(Tag::FootnoteDefinition(label)) => {
            Event::Start(Tag::FootnoteDefinition(clean(label)))
        }
        Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(clean(info))))
        }
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: clean(dest_url),
            title: clean(title),
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: clean(dest_url),
            title: clean(title),
            id,
        }),
        event => event,
    }
}

fn level_of(level: pulldown_cmark::HeadingLevel) -> HeadingLevel {
    use pulldown_cmark::HeadingLevel as Written;
    match level {
        Written::H1 => HeadingLevel::One,
        Written::H2 => HeadingLevel::Two,
        Written::H3 => HeadingLevel::Three,
        Written::H4 => HeadingLevel::Four,
        Written::H5 => HeadingLevel::Five,
        Written::H6 => HeadingLevel::Six,
    }
}

fn alert_of(kind: BlockQuoteKind) -> Alert {
    match kind {
        BlockQuoteKind::Note => Alert::Note,
        BlockQuoteKind::Tip => Alert::Tip,
        BlockQuoteKind::Important => Alert::Important,
        BlockQuoteKind::Warning => Alert::Warning,
        BlockQuoteKind::Caution => Alert::Caution,
    }
}

fn align_of(alignment: Alignment) -> Option<CellAlign> {
    match alignment {
        Alignment::None => None,
        Alignment::Left => Some(CellAlign::Left),
        Alignment::Center => Some(CellAlign::Center),
        Alignment::Right => Some(CellAlign::Right),
    }
}
