//! A list searched by typing: the field its rows are found with, and what stands in their place while nothing is found. Shared by a `menu`, a `select` and the `command_menu`, whose rows the [`ListContext`] they are built in shows and hides by what the field holds.

use std::ops::Range;
use std::rc::Rc;
use telar::{
    ControlSize, Key, LayoutError, LayoutStyle, Reactive, ReactiveList, RwSignal, SizeDimension,
    box_item, focus::FocusId, place_item,
};

use crate::controls::text_input::text_input::{TextInputProps, text_input};
use crate::layout::list::list::{self, ListContext};
use crate::shared::fuzzy::fuzzy_match;
use crate::shared::popup;
use crate::strings;

/// What a list searched by typing says: its field's hint, and what stands in place of its rows while the search finds none of them.
#[derive(Clone)]
pub(crate) struct Searching {
    pub(crate) placeholder: Reactive<String>,
    pub(crate) empty: Reactive<String>,
}

impl Searching {
    /// The words a caller gave, each `None` taking the localized one: `default_placeholder` in the field, the `telar_components.no_results` message in place of the rows.
    pub(crate) fn new(
        placeholder: Option<Reactive<String>>,
        empty: Option<Reactive<String>>,
        default_placeholder: &'static str,
    ) -> Self {
        Self {
            placeholder: placeholder
                .unwrap_or_else(|| Reactive::of(move || strings::text(default_placeholder))),
            empty: empty.unwrap_or_else(|| Reactive::of(|| strings::text(strings::NO_RESULTS))),
        }
    }
}

/// The field over the rows of `list`, and the status said in their place while its query finds none, set apart from the rows by the gap a control keeps from what it heads.
///
/// The field holds what is typed as `list`'s query and answers `keys` before it acts on them itself, so the arrows, Enter and Escape do in it what they do to the list. It points a reader at the row the cursor is on, and names the list `controlled` as the one it controls, only while there is a list to name: while nothing matches there is none. `field` receives its id in the order Tab walks.
pub(crate) fn head(
    list: &ListContext,
    searching: &Searching,
    size: ControlSize,
    keys: Rc<dyn Fn(&Key) -> bool>,
    controlled: RwSignal<Option<FocusId>>,
    field: RwSignal<Option<FocusId>>,
) -> Result<popup::Search, LayoutError> {
    let query = list
        .query()
        .expect("a list searched by typing holds a query");
    let matches: Rc<dyn Fn() -> bool> = {
        let list = list.clone();
        Rc::new(move || list.matches_any())
    };
    let pointed = {
        let (list, matches) = (list.clone(), Rc::clone(&matches));
        Rc::new(move || {
            let at = list.highlighted().get()?;
            matches().then(|| list.focus_of(at)).flatten()
        })
    };
    let controls = {
        let matches = Rc::clone(&matches);
        Rc::new(move || matches().then(|| controlled.get()).flatten())
    };
    let input = text_input(
        TextInputProps::props()
            .value(query)
            .placeholder(searching.placeholder.clone())
            .size(size)
            .on_key(Rc::new(move |key: &Key, _| keys(key)))
            .active_descendant(pointed)
            .controls(controls)
            .focus_id(field)
            .build(),
    )?;
    place_item(input.layout_node(), |style| {
        style.width(SizeDimension::Percent(1.0))
    });
    let empty = {
        let (list, label, matches) = (list.clone(), searching.empty.clone(), Rc::clone(&matches));
        ReactiveList::with_style(
            LayoutStyle::column(),
            move || match matches() {
                true => Vec::new(),
                false => vec![()],
            },
            |_| (),
            move |()| Ok(box_item(list::nothing_found(size, label.clone(), &list)?)),
        )?
    };
    Ok(popup::Search {
        field: input,
        empty: box_item(empty),
        matches,
        gap: crate::shared::gap_md(size),
    })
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
