//! The words of a block as they are read: marks opened and closed, links, pictures, and the runs they cut the text into.

use std::sync::Arc;

use pulldown_cmark::{CowStr, Event, LinkType, Tag, TagEnd};

use super::{Held, Link, Marks, Picture, Run, Words};

/// Words being read.
#[derive(Default)]
pub(super) struct OpenWords {
    text: String,
    runs: Vec<Run>,
    emphasis: usize,
    strong: usize,
    strikethrough: usize,
    link: Option<Link>,
    /// How many links were opened, which tells two that go to one place apart.
    links: usize,
    picture: Option<OpenPicture>,
    /// What the last run may grow by: words marked as it is, inside the link it is in.
    grows: Option<(Marks, Option<usize>)>,
}

/// A picture whose description is being read. What is inside it only adds words to it.
struct OpenPicture {
    address: Arc<str>,
    title: Option<Arc<str>>,
    from: usize,
    pictures_inside: usize,
}

impl OpenWords {
    /// Reads `event`, one of those a paragraph holds.
    pub(super) fn read(&mut self, event: Event<'_>) {
        match event {
            Event::Text(text) => self.say(&text, false),
            Event::Code(code) => self.say(&code, true),
            Event::SoftBreak => self.say(" ", false),
            Event::HardBreak => self.say("\n", false),
            Event::InlineHtml(html) | Event::Html(html) => self.say(&shown_html(&html), false),
            Event::FootnoteReference(label) => self.refer(&label),
            Event::Start(tag) => self.open(tag),
            Event::End(tag) => self.close(tag),
            Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::Rule
            | Event::TaskListMarker(_) => {}
        }
    }

    fn open(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Emphasis => self.emphasis += 1,
            Tag::Strong => self.strong += 1,
            Tag::Strikethrough => self.strikethrough += 1,
            Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            } if self.picture.is_none() => {
                self.links += 1;
                self.link = Some(Link {
                    address: match link_type {
                        LinkType::Email => format!("mailto:{dest_url}").into(),
                        _ => shared(&dest_url),
                    },
                    title: said(&title),
                });
            }
            Tag::Image {
                dest_url, title, ..
            } => match &mut self.picture {
                Some(open) => open.pictures_inside += 1,
                None => {
                    self.picture = Some(OpenPicture {
                        address: shared(&dest_url),
                        title: said(&title),
                        from: self.text.len(),
                        pictures_inside: 0,
                    });
                }
            },
            _ => {}
        }
    }

    fn close(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Emphasis => self.emphasis -= 1,
            TagEnd::Strong => self.strong -= 1,
            TagEnd::Strikethrough => self.strikethrough -= 1,
            TagEnd::Link if self.picture.is_none() => self.link = None,
            TagEnd::Image => match self.picture.take() {
                Some(mut open) if open.pictures_inside > 0 => {
                    open.pictures_inside -= 1;
                    self.picture = Some(open);
                }
                Some(open) => self.hold(open),
                None => {}
            },
            _ => {}
        }
    }

    fn hold(&mut self, open: OpenPicture) {
        let range = open.from..self.text.len();
        let picture = Picture {
            address: open.address,
            description: self.text[range.clone()].into(),
            title: open.title,
            link: self.link.clone(),
        };
        self.runs.push(Run {
            range,
            marks: self.marks(),
            held: Some(Held::Picture(picture)),
        });
        self.grows = None;
    }

    pub(super) fn say(&mut self, words: &str, code: bool) {
        let starts = self.text.is_empty() || self.text.ends_with([' ', '\n']);
        let words = match starts && !code {
            true => words.trim_start_matches(' '),
            false => words,
        };
        let from = self.text.len();
        self.text.push_str(words);
        if self.picture.is_some() || words.is_empty() {
            return;
        }
        let marks = Marks {
            code,
            ..self.marks()
        };
        let like = (marks, self.link.as_ref().map(|_| self.links));
        match self.runs.last_mut().filter(|_| self.grows == Some(like)) {
            Some(last) => last.range.end = self.text.len(),
            None => self.runs.push(Run {
                range: from..self.text.len(),
                marks,
                held: self.link.clone().map(Held::Link),
            }),
        }
        self.grows = Some(like);
    }

    fn refer(&mut self, label: &str) {
        let from = self.text.len();
        self.text.push_str(label);
        if self.picture.is_none() {
            self.runs.push(Run {
                range: from..self.text.len(),
                marks: self.marks(),
                held: Some(Held::Footnote(label.into())),
            });
            self.grows = None;
        }
    }

    fn marks(&self) -> Marks {
        Marks {
            emphasis: self.emphasis > 0,
            strong: self.strong > 0,
            strikethrough: self.strikethrough > 0,
            code: false,
        }
    }

    /// The words read, without the space they end in, and with each bare address among them a link.
    pub(super) fn finish(mut self) -> Words {
        self.trim_end();
        Words {
            runs: super::bare_links::linked(&self.text, self.runs),
            text: self.text.into(),
        }
    }

    fn trim_end(&mut self) {
        let end = self.text.trim_end().len();
        self.text.truncate(end);
        while let Some(mut last) = self.runs.pop() {
            last.range = last.range.start.min(end)..last.range.end.min(end);
            if !last.range.is_empty() || matches!(last.held, Some(Held::Picture(_))) {
                self.runs.push(last);
                break;
            }
        }
    }
}

impl Words {
    /// `text` with nothing set apart.
    pub(super) fn plain(text: &str) -> Self {
        let mut words = OpenWords::default();
        words.say(text, false);
        words.trim_end();
        Self {
            text: words.text.into(),
            runs: words.runs.into(),
        }
    }

    /// The picture these words are, for words that are one picture and nothing else.
    pub(super) fn only_picture(&self) -> Option<&Picture> {
        match &*self.runs {
            [run] => match &run.held {
                Some(Held::Picture(picture)) => Some(picture),
                _ => None,
            },
            _ => None,
        }
    }
}

/// `html` as its reader is shown it: as it is written, but for a break, which breaks the line, and a comment, which is left out. A comment nobody closed is shown, since what follows it would go with it.
pub(super) fn shown_html(html: &str) -> String {
    let mut shown = String::with_capacity(html.len());
    let mut rest = html;
    let mut comments_close = true;
    while let Some(at) = rest.find('<') {
        shown.push_str(&rest[..at]);
        rest = &rest[at..];
        let comment = rest.strip_prefix("<!--").filter(|_| comments_close);
        let (says, length) = match (comment, break_length(rest)) {
            (Some(comment), _) => match comment.find("-->") {
                Some(end) => ("", "<!--".len() + end + "-->".len()),
                None => {
                    comments_close = false;
                    ("<", 1)
                }
            },
            (None, Some(length)) => ("\n", length),
            (None, None) => ("<", 1),
        };
        shown.push_str(says);
        rest = &rest[length..];
    }
    shown.push_str(rest);
    shown
}

/// How many bytes the `<br>` that `html` starts with takes.
fn break_length(html: &str) -> Option<usize> {
    let name = html.get(1..3)?;
    let inside = html.get(3..)?;
    let end = inside
        .find(['>', '<'])
        .filter(|_| name.eq_ignore_ascii_case("br"))?;
    let is_break =
        inside[end..].starts_with('>') && inside[..end].trim_matches([' ', '/']).is_empty();
    is_break.then_some("<br".len() + end + ">".len())
}

fn said(title: &CowStr<'_>) -> Option<Arc<str>> {
    (!title.is_empty()).then(|| shared(title))
}

fn shared(text: &CowStr<'_>) -> Arc<str> {
    Arc::from(&**text)
}
