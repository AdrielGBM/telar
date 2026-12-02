//! A list searched by typing: the field its rows are found with, what stands in their place while nothing is found, and what a query makes of a row. Shared by a `menu`, a `select` and the `command_menu`, whose rows their host shows by what the field holds.

use std::ops::Range;
use std::rc::Rc;
use telar::{
    ControlSize, Key, LayoutError, LayoutStyle, Reactive, ReactiveList, RwSignal, SizeDimension,
    box_item, focus::FocusId, place_item,
};

use crate::controls::text_input::text_input::{TextInputProps, text_input};
use crate::layout::list::list;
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

/// What a host searched by typing hands the field over its rows.
pub(crate) struct Searched {
    /// What is typed: the host's query.
    pub(crate) query: RwSignal<String>,
    /// Whether the query finds any row, read as it changes.
    pub(crate) matches: Rc<dyn Fn() -> bool>,
    /// The control of the row the cursor rests on, while it is built: what the field points a reader at.
    pub(crate) pointed: Rc<dyn Fn() -> Option<FocusId>>,
    /// How far past a row's padding the rows' labels start, which what is said in their place lines up with.
    pub(crate) lead: Rc<dyn Fn() -> f32>,
    /// How tall a row stands, which what is said in their place stands as.
    pub(crate) row_height: f32,
}

/// The field over the rows `searched` describes, and the status said in their place while its query finds none, set apart from the rows by the gap a control keeps from what it heads.
///
/// The field holds what is typed as the host's query and answers `keys` before it acts on them itself, so the arrows, Enter and Escape do in it what they do to the list. It points a reader at the row the cursor is on, and names the list `controlled` as the one it controls, only while there is a list to name: while nothing matches there is none. `field` receives its id in the order Tab walks.
pub(crate) fn head(
    searched: Searched,
    searching: &Searching,
    size: ControlSize,
    keys: Rc<dyn Fn(&Key) -> bool>,
    controlled: RwSignal<Option<FocusId>>,
    field: RwSignal<Option<FocusId>>,
) -> Result<popup::Search, LayoutError> {
    let Searched {
        query,
        matches,
        pointed,
        lead,
        row_height,
    } = searched;
    let pointing = {
        let matches = Rc::clone(&matches);
        Rc::new(move || matches().then(|| pointed()).flatten())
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
            .active_descendant(pointing)
            .controls(controls)
            .focus_id(field)
            .build(),
    )?;
    place_item(input.layout_node(), |style| {
        style.width(SizeDimension::Percent(1.0))
    });
    let empty = {
        let (label, matches) = (searching.empty.clone(), Rc::clone(&matches));
        ReactiveList::with_style(
            LayoutStyle::column(),
            move || match matches() {
                true => Vec::new(),
                false => vec![()],
            },
            |_| (),
            move |()| {
                let status =
                    list::nothing_found(size, label.clone(), Rc::clone(&lead), row_height)?;
                Ok(box_item(status))
            },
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
