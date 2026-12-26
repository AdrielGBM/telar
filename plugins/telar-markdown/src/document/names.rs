//! The names a text gives its links and footnotes, and what it defines them as.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use unicase::UniCase;

use super::Link;

/// A name as it is looked up: its case and how its words are spaced say nothing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Name(UniCase<String>);

impl Name {
    /// The name of a link, `label` with its spaces already one each.
    pub(super) fn of_link(label: &str) -> Self {
        Self(UniCase::new(label.to_owned()))
    }

    /// The name of a footnote as `label` spells it, which inside a quote may go on past the mark its next line starts with.
    pub(super) fn of_footnote(label: &str) -> Self {
        let words = label.split(|letter: char| letter.is_whitespace() || letter == '>');
        let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
        Self(UniCase::new(words.join(" ")))
    }
}

/// Something a text defines, and the byte it is written at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Definition<T> {
    pub(super) at: usize,
    pub(super) name: Name,
    pub(super) says: T,
}

/// What a stretch of a text defines, the first definition of a name being the one that counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Definitions {
    links: Vec<Definition<Link>>,
    /// Each footnote by its label as it is written.
    footnotes: Vec<Definition<Arc<str>>>,
    link_named: HashMap<Name, usize>,
    footnote_named: HashMap<Name, usize>,
}

impl Definitions {
    pub(super) fn add_link(&mut self, link: Definition<Link>) {
        let at = self.links.len();
        self.link_named.entry(link.name.clone()).or_insert(at);
        self.links.push(link);
    }

    pub(super) fn add_footnote(&mut self, footnote: Definition<Arc<str>>) {
        let at = self.footnotes.len();
        self.footnote_named
            .entry(footnote.name.clone())
            .or_insert(at);
        self.footnotes.push(footnote);
    }

    /// Those written before `end`, leaving the rest.
    pub(super) fn split_before(&mut self, end: usize) -> Self {
        let (mut before, mut rest) = (Self::default(), Self::default());
        for link in std::mem::take(&mut self.links) {
            let side = match link.at < end {
                true => &mut before,
                false => &mut rest,
            };
            side.add_link(link);
        }
        for footnote in std::mem::take(&mut self.footnotes) {
            let side = match footnote.at < end {
                true => &mut before,
                false => &mut rest,
            };
            side.add_footnote(footnote);
        }
        *self = rest;
        before
    }

    pub(super) fn extend(&mut self, more: Self) {
        more.links.into_iter().for_each(|link| self.add_link(link));
        let footnotes = more.footnotes.into_iter();
        footnotes.for_each(|footnote| self.add_footnote(footnote));
    }
}

/// What is defined outside a stretch being read, in the order it is written.
#[derive(Clone, Copy)]
pub(super) struct Known<'a>(pub(super) &'a [&'a Definitions]);

impl<'a> Known<'a> {
    pub(super) fn link(self, name: &Name) -> Option<&'a Link> {
        self.0.iter().find_map(|defined| {
            let at = *defined.link_named.get(name)?;
            Some(&defined.links[at].says)
        })
    }

    pub(super) fn has_footnote(self, name: &Name) -> bool {
        self.footnote(name).is_some()
    }

    fn footnote(self, name: &Name) -> Option<&'a str> {
        self.0.iter().find_map(|defined| {
            let at = *defined.footnote_named.get(name)?;
            Some(&*defined.footnotes[at].says)
        })
    }

    /// Definitions of the footnotes `text` names, to be read before it: the parser reads a reference only to a footnote it saw defined. A line across after them keeps `text` out of the last.
    pub(super) fn footnotes_for(self, text: &str) -> String {
        let mut before = String::new();
        for label in footnotes_named(text)
            .iter()
            .filter_map(|name| self.footnote(name))
        {
            before.push_str(&format!("[^{label}]: .\n\n"));
        }
        if !before.is_empty() {
            before.push_str("***\n\n");
        }
        before
    }
}

/// Every name `text` writes as a footnote's, once each, wherever it writes it: in code it names nothing, which reading it again finds.
pub(super) fn footnotes_named(text: &str) -> Vec<Name> {
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("[^") {
        rest = &rest[at + "[^".len()..];
        let Some(end) = label_length(rest) else {
            continue;
        };
        let name = Name::of_footnote(&rest[..end]);
        if seen.insert(name.clone()) {
            names.push(name);
        }
        rest = &rest[end..];
    }
    names
}

/// How many letters a label may have, which bounds what is looked through for its end.
const LONGEST_LABEL: usize = 1_000;

/// How many bytes the label `text` starts with takes, up to the bracket that closes it.
fn label_length(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (at, letter) in text.char_indices().take(LONGEST_LABEL + 1) {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => return None,
            ']' => return Some(at),
            _ => {}
        }
    }
    None
}
