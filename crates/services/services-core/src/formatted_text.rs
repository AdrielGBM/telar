//! [`FormattedText`]: words with what they are, as a copy carries them beside the plain text.

use semantics_core::{Direction, HeadingLevel, Uri};
use wire_core::wire_struct;

/// Words with what they are: titles, lists, tables, links, what is stressed, and none of the colors, faces and sizes they are drawn in, so they take the look of where they are pasted.
///
/// It is HTML that only a [`FormattedWriter`] writes, so its elements close where they should, its words are never read as markup and its links go only where a [`Uri`] may.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormattedText {
    html: String,
}

wire_struct!(FormattedText { html });

impl FormattedText {
    /// What `write` writes.
    ///
    /// ```
    /// use telar_services_core::{FormattedElement, FormattedText};
    ///
    /// let formatted = FormattedText::written(|out| {
    ///     out.within(FormattedElement::Paragraph, |out| {
    ///         out.say("1 < 2 is ");
    ///         out.within(FormattedElement::Strong, |out| out.say("true"));
    ///     });
    /// });
    /// assert_eq!(formatted.html(), "<p>1 &lt; 2 is <strong>true</strong></p>");
    /// ```
    pub fn written(write: impl FnOnce(&mut FormattedWriter)) -> Self {
        let mut out = FormattedWriter {
            html: String::new(),
            direction: Direction::Ltr,
            is_verbatim: false,
            collapses: true,
            last_space: None,
        };
        write(&mut out);
        out.end_line();
        Self { html: out.html }
    }

    /// It as an HTML fragment, in UTF-8 and with no `<html>` or `<body>` around it.
    pub fn html(&self) -> &str {
        &self.html
    }
}

/// What some words of a [`FormattedText`] are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormattedElement {
    /// A paragraph.
    Paragraph,
    /// A title, and how deep.
    Heading(HeadingLevel),
    /// A list whose order says nothing, which holds [`ListItem`](Self::ListItem)s.
    List,
    /// A list whose items are numbered, the first of them as said here.
    NumberedList {
        /// The number of its first item.
        first: u64,
    },
    /// An item of a list.
    ListItem,
    /// What somebody else said.
    Quote,
    /// Lines of code, whose spaces and line breaks are kept as they are.
    Code,
    /// A table, which holds [`Row`](Self::Row)s.
    Table,
    /// A row of a table, which holds [`Cell`](Self::Cell)s and [`ColumnHeader`](Self::ColumnHeader)s.
    Row,
    /// The cell that names a column.
    ColumnHeader,
    /// Any other cell.
    Cell,
    /// Words that weigh more than those around them.
    Strong,
    /// Words that are stressed.
    Emphasis,
    /// Words that hold no longer.
    Strikethrough,
    /// Code among the words of a sentence.
    InlineCode,
    /// Words that go somewhere.
    Link(Uri),
}

impl FormattedElement {
    fn tags(&self) -> (&'static str, &'static str) {
        match self {
            Self::Paragraph => ("<p", "</p>"),
            Self::Heading(HeadingLevel::One) => ("<h1", "</h1>"),
            Self::Heading(HeadingLevel::Two) => ("<h2", "</h2>"),
            Self::Heading(HeadingLevel::Three) => ("<h3", "</h3>"),
            Self::Heading(HeadingLevel::Four) => ("<h4", "</h4>"),
            Self::Heading(HeadingLevel::Five) => ("<h5", "</h5>"),
            Self::Heading(HeadingLevel::Six) => ("<h6", "</h6>"),
            Self::List => ("<ul", "</ul>"),
            Self::NumberedList { .. } => ("<ol", "</ol>"),
            Self::ListItem => ("<li", "</li>"),
            Self::Quote => ("<blockquote", "</blockquote>"),
            Self::Code => ("<pre", "</code></pre>"),
            Self::Table => ("<table", "</table>"),
            Self::Row => ("<tr", "</tr>"),
            Self::ColumnHeader => ("<th", "</th>"),
            Self::Cell => ("<td", "</td>"),
            Self::Strong => ("<strong", "</strong>"),
            Self::Emphasis => ("<em", "</em>"),
            Self::Strikethrough => ("<s", "</s>"),
            Self::InlineCode => ("<code", "</code>"),
            Self::Link(_) => ("<a", "</a>"),
        }
    }

    fn is_among_words(&self) -> bool {
        matches!(
            self,
            Self::Strong | Self::Emphasis | Self::Strikethrough | Self::InlineCode | Self::Link(_)
        )
    }
}

/// Some words of a sentence and what they are, for [`FormattedWriter::say_runs`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormattedRun {
    /// The words.
    pub words: String,
    /// The elements around them, outermost first.
    pub within: Vec<FormattedElement>,
}

impl FormattedRun {
    /// `words` that are nothing in particular.
    pub fn plain(words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            within: Vec::new(),
        }
    }
}

/// Writes a [`FormattedText`], one piece after another.
#[derive(Debug)]
pub struct FormattedWriter {
    html: String,
    /// What the words read in where nothing says otherwise.
    direction: Direction,
    is_verbatim: bool,
    /// Whether HTML would drop a space said now, for one before it or for the start of a line.
    collapses: bool,
    /// Where the last thing said is, while that is a plain space, which HTML would drop at the end of a line.
    last_space: Option<usize>,
}

const KEPT_SPACE: &str = "&nbsp;";

impl FormattedWriter {
    /// Says `words` as they are: nothing in them is read as markup, a line break in them breaks the line, and no space is lost.
    pub fn say(&mut self, words: &str) {
        for letter in words.chars() {
            match letter {
                _ if self.is_verbatim => self.push(letter),
                '\n' => {
                    self.end_line();
                    self.html.push_str("<br>");
                }
                ' ' | '\t' if self.collapses => {
                    self.html.push_str(KEPT_SPACE);
                    (self.collapses, self.last_space) = (false, None);
                }
                ' ' | '\t' => {
                    self.last_space = Some(self.html.len());
                    self.collapses = true;
                    self.html.push(' ');
                }
                _ => {
                    self.push(letter);
                    (self.collapses, self.last_space) = (false, None);
                }
            }
        }
    }

    /// Says `runs` one after another, in one element those beside each other that are in the same one.
    pub fn say_runs(&mut self, runs: &[FormattedRun]) {
        self.say_from(runs, 0);
    }

    fn say_from(&mut self, runs: &[FormattedRun], depth: usize) {
        for alike in runs.chunk_by(|a, b| a.within.get(depth) == b.within.get(depth)) {
            match alike[0].within.get(depth) {
                Some(element) => {
                    self.within(element.clone(), |out| out.say_from(alike, depth + 1));
                }
                None => alike.iter().for_each(|run| self.say(&run.words)),
            }
        }
    }

    /// Writes `element` around what `fill` writes, read in the direction of what is around it.
    pub fn within(&mut self, element: FormattedElement, fill: impl FnOnce(&mut Self)) {
        self.within_reading(self.direction, element, fill);
    }

    /// [`within`](Self::within) for an element that reads in `direction`, as everything inside it then does.
    pub fn within_reading(
        &mut self,
        direction: Direction,
        element: FormattedElement,
        fill: impl FnOnce(&mut Self),
    ) {
        let is_among_words = element.is_among_words();
        if !is_among_words {
            self.end_line();
        }
        let (opens, closes) = element.tags();
        self.html.push_str(opens);
        if direction != self.direction {
            self.attribute("dir", direction.as_str());
        }
        match &element {
            FormattedElement::NumberedList { first } if *first != 1 => {
                self.attribute("start", &first.to_string());
            }
            FormattedElement::Link(uri) => self.attribute("href", uri.as_str()),
            _ => {}
        }
        self.html.push('>');
        let is_code = element == FormattedElement::Code;
        if is_code {
            self.html.push_str("<code>");
        }
        let around = (self.direction, self.is_verbatim);
        self.direction = direction;
        self.is_verbatim |= is_code;
        fill(self);
        (self.direction, self.is_verbatim) = around;
        if !is_among_words {
            self.end_line();
        }
        self.html.push_str(closes);
    }

    /// Adds all of `formatted`.
    pub fn add(&mut self, formatted: &FormattedText) {
        self.end_line();
        self.html.push_str(&formatted.html);
    }

    fn end_line(&mut self) {
        if let Some(at) = self.last_space.take() {
            self.html.replace_range(at..=at, KEPT_SPACE);
        }
        self.collapses = true;
    }

    fn attribute(&mut self, name: &str, value: &str) {
        self.html.push(' ');
        self.html.push_str(name);
        self.html.push_str("=\"");
        value.chars().for_each(|letter| self.push(letter));
        self.html.push('"');
    }

    fn push(&mut self, letter: char) {
        match letter {
            '&' => self.html.push_str("&amp;"),
            '<' => self.html.push_str("&lt;"),
            '>' => self.html.push_str("&gt;"),
            '"' => self.html.push_str("&quot;"),
            letter => self.html.push(letter),
        }
    }
}

#[cfg(test)]
#[path = "formatted_text.test.rs"]
mod tests;
