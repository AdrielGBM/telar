//! A list searched by typing: what its field and its empty state say, and what a query makes of a row. Shared by a `menu`, a `select`, a `combobox` and the `command_menu`, whose rows their host shows by what was typed.

use std::ops::Range;
use telar::{LayoutError, Reactive};

use crate::EmptyContent;
use crate::shared::fuzzy::fuzzy_match;
use crate::strings;

/// What a list searched by typing says: its field's hint, and what stands in place of its rows while the search finds none of them.
#[derive(Clone)]
pub(crate) struct Searching {
    pub(crate) placeholder: Reactive<String>,
    pub(crate) empty: EmptyContent,
    pub(crate) order: FoundOrder,
}

/// The order a host shows the rows its search found in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundOrder {
    /// As their markup declares them: a list a person knows, where a row narrowed to stays among the ones it always stood among.
    Declared,
    /// By how well the query matched each: a list too long to know, reached by typing and run with Enter on the first row.
    BestFirst,
}

impl Searching {
    /// What a caller gave: the field's hint, `None` taking the localized `default_placeholder`, the empty state in place of the rows, and the `order` the rows found stand in.
    pub(crate) fn new(
        placeholder: Option<Reactive<String>>,
        empty: EmptyContent,
        default_placeholder: &'static str,
        order: FoundOrder,
    ) -> Result<Self, LayoutError> {
        empty.check()?;
        Ok(Self {
            placeholder: placeholder
                .unwrap_or_else(|| Reactive::of(move || strings::text(default_placeholder))),
            empty,
            order,
        })
    }

    /// The search `component` puts over its rows when `search` is set, as [`new`](Self::new) takes what a caller gave, showing what it finds as declared; without one, an `empty` written for it is refused, since nothing would ever show it.
    pub(crate) fn when(
        search: bool,
        component: &str,
        placeholder: Option<Reactive<String>>,
        empty: EmptyContent,
    ) -> Result<Option<Self>, LayoutError> {
        match (search, empty.is_written()) {
            (true, _) => {
                let order = FoundOrder::Declared;
                Self::new(placeholder, empty, strings::SEARCH_LIST, order).map(Some)
            }
            (false, true) => Err(LayoutError::Engine(format!(
                "{component}: its `empty` stands in place of the rows a search finds none of, so it goes with `search`"
            ))),
            (false, false) => Ok(None),
        }
    }
}

/// How well a query matched a row, a better match the greater: one of its label before one of a keyword, and one of a keyword before one of the name of a group it is in, each by its [score](crate::FuzzyMatch::score).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rank {
    Heading(i32),
    Keyword(i32),
    Label(i32),
}

/// What `query` makes of a row called `label`, found by `keywords` and by the names of the `headings` it is under too: how well it matched, with the ranges of the label it matched, none where only a keyword or a heading matched, and `None` where it matched none of them. A heading's name is read only once the label and the keywords missed.
pub(crate) fn find<H: AsRef<str>>(
    query: &str,
    label: &str,
    keywords: &[String],
    headings: impl IntoIterator<Item = H>,
) -> Option<(Rank, Vec<Range<usize>>)> {
    let score = |word: &str| fuzzy_match(query, word).map(|found| found.score);
    if let Some(found) = fuzzy_match(query, label) {
        return Some((Rank::Label(found.score), found.ranges));
    }
    let keyword = keywords.iter().filter_map(|keyword| score(keyword)).max();
    let rank = keyword.map(Rank::Keyword).or_else(|| {
        let heading = headings
            .into_iter()
            .filter_map(|heading| score(heading.as_ref()))
            .max();
        heading.map(Rank::Heading)
    })?;
    Some((rank, Vec::new()))
}

/// One entry a host's query found: where it stands among the entries, the ranges of its label the query matched, and the labels of the branches it is inside, outermost first, which a flattened view of every match shows before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// Where the entry stands in the whole collection searched.
    pub(crate) index: usize,
    /// How well the query matched it.
    pub(crate) rank: Rank,
    /// The ranges of its label the query matched: none where a keyword or a heading matched instead.
    pub(crate) ranges: Vec<Range<usize>>,
    /// The labels of the branches it is inside, outermost first: empty at the top.
    pub(crate) path: Vec<String>,
}
