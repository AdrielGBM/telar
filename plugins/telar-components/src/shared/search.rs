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
}

impl Searching {
    /// What a caller gave: the field's hint, `None` taking the localized `default_placeholder`, and the empty state in place of the rows.
    pub(crate) fn new(
        placeholder: Option<Reactive<String>>,
        empty: EmptyContent,
        default_placeholder: &'static str,
    ) -> Result<Self, LayoutError> {
        empty.check()?;
        Ok(Self {
            placeholder: placeholder
                .unwrap_or_else(|| Reactive::of(move || strings::text(default_placeholder))),
            empty,
        })
    }

    /// The search `component` puts over its rows when `search` is set, as [`new`](Self::new) takes what a caller gave; without one, an `empty` written for it is refused, since nothing would ever show it.
    pub(crate) fn when(
        search: bool,
        component: &str,
        placeholder: Option<Reactive<String>>,
        empty: EmptyContent,
    ) -> Result<Option<Self>, LayoutError> {
        match (search, empty.is_written()) {
            (true, _) => Self::new(placeholder, empty, strings::SEARCH_LIST).map(Some),
            (false, true) => Err(LayoutError::Engine(format!(
                "{component}: its `empty` stands in place of the rows a search finds none of, so it goes with `search`"
            ))),
            (false, false) => Ok(None),
        }
    }
}

/// The ranges of a row's label a query matched, `None` while the query finds the row nowhere.
pub(crate) type Matched = Option<Vec<Range<usize>>>;

/// What `query` makes of a row called `label`, found by `keywords` and by the names of the `headings` it is under too: the ranges of the label it matched, none where only a keyword or a heading matched, and `None` where it matched none of them. A heading's name is read only once the label and the keywords missed.
pub(crate) fn find<H: AsRef<str>>(
    query: &str,
    label: &str,
    keywords: &[String],
    headings: impl IntoIterator<Item = H>,
) -> Matched {
    match fuzzy_match(query, label) {
        Some(found) => Some(found.ranges),
        None => {
            let matches = |word: &str| fuzzy_match(query, word).is_some();
            let found = keywords.iter().any(|keyword| matches(keyword))
                || headings
                    .into_iter()
                    .any(|heading| matches(heading.as_ref()));
            found.then(Vec::new)
        }
    }
}

/// One entry a host's query found: where it stands among the entries, the ranges of its label the query matched, and the labels of the branches it is inside, outermost first, which a flattened view of every match shows before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// Where the entry stands in the whole collection searched.
    pub(crate) index: usize,
    /// The ranges of its label the query matched: none where a keyword or a heading matched instead.
    pub(crate) ranges: Vec<Range<usize>>,
    /// The labels of the branches it is inside, outermost first: empty at the top.
    pub(crate) path: Vec<String>,
}
