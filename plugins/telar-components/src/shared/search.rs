//! A list searched by typing: the field its rows are found with, or the control they are typed into, the status said beside them, and what a query makes of a row. Shared by a `menu`, a `select`, a `combobox` and the `command_menu`, whose rows their host shows by what was typed.

use std::ops::Range;
use std::rc::Rc;
use telar::{
    Children, ConsumedKeys, ControlSize, Key, LayoutError, LayoutItem, LayoutStyle, Reactive,
    ReactiveList, RwSignal, SizeDimension, box_item, focus::FocusId, place_item,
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
            .label(searching.placeholder.clone())
            .label_hidden(true)
            .placeholder(searching.placeholder.clone())
            .size(size)
            .on_key(Rc::new(move |key: &Key, _| keys(key)))
            .consumes_keys(ConsumedKeys::TAB)
            .active_descendant(pointing)
            .controls(controls)
            .focus_id(field)
            .build(),
    )?;
    place_item(input.layout_node(), |style| {
        style.width(SizeDimension::Percent(1.0))
    });
    let shown = Rc::clone(&matches);
    let status = status(
        size,
        searching.empty.clone(),
        None,
        Rc::clone(&matches),
        lead,
        row_height,
    )?;
    Ok(popup::Search {
        field: Some(input),
        status,
        says: Rc::new(move || !shown()),
        matches,
        gap: crate::shared::gap_md(size),
    })
}

/// What a list searched by what is typed into the control it drops from stands beside: no field of its own, and under its rows the status of the search, `empty` while it finds none of them and the localized `telar_components.loading` beside a spinner while `loading` reads true, its rows still shown. `searched` describes the rows and their query as [`head`] takes them.
pub(crate) fn typed(
    searched: Searched,
    empty: Reactive<String>,
    loading: Reactive<bool>,
    size: ControlSize,
) -> Result<popup::Search, LayoutError> {
    let Searched {
        matches,
        lead,
        row_height,
        ..
    } = searched;
    let says = {
        let (matches, loading) = (Rc::clone(&matches), loading.clone());
        Rc::new(move || loading.get() || !matches())
    };
    let status = status(
        size,
        empty,
        Some(loading),
        Rc::clone(&matches),
        lead,
        row_height,
    )?;
    Ok(popup::Search {
        field: None,
        status,
        says,
        matches,
        gap: crate::shared::gap_xs(size),
    })
}

/// What a search says beside its rows.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Said {
    Loading,
    NothingFound,
}

/// The status said beside rows searched by typing, a row as tall as theirs lined up with their labels: that more are on their way while `loading` reads true, else `empty` while `matches` finds none, else nothing.
fn status(
    size: ControlSize,
    empty: Reactive<String>,
    loading: Option<Reactive<bool>>,
    matches: Rc<dyn Fn() -> bool>,
    lead: Rc<dyn Fn() -> f32>,
    row_height: f32,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let said = move || {
        let loading = loading.as_ref().is_some_and(Reactive::get);
        match (loading, matches()) {
            (true, _) => vec![Said::Loading],
            (false, false) => vec![Said::NothingFound],
            (false, true) => Vec::new(),
        }
    };
    let list = ReactiveList::with_style(
        LayoutStyle::column(),
        said,
        |said| *said,
        move |said| {
            let (label, marker) = match said {
                Said::Loading => (
                    Reactive::of(|| strings::text(strings::LOADING)),
                    Children::one(move || {
                        let spinner = crate::spinner(
                            crate::SpinnerProps::props()
                                .label(Reactive::of(|| strings::text(strings::LOADING)))
                                .label_hidden(true)
                                .size(size)
                                .build(),
                        )?;
                        let shown = telar::Container::new(LayoutStyle::row(), vec![spinner])?;
                        Ok(box_item(telar::Accessible::a11y_hidden(shown)))
                    }),
                ),
                Said::NothingFound => (empty.clone(), Children::default()),
            };
            let status = list::status_row(size, label, marker, Rc::clone(&lead), row_height)?;
            Ok(box_item(status))
        },
    )?;
    Ok(box_item(list))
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
