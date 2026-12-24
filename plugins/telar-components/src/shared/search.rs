//! A list searched by typing: the field its rows are found with, or the control they are typed into, the status said beside them, and what a query makes of a row. Shared by a `menu`, a `select`, a `combobox` and the `command_menu`, whose rows their host shows by what was typed.

use std::ops::Range;
use std::rc::Rc;
use telar::{
    Children, ConsumedKeys, ControlSize, Key, LayoutError, LayoutItem, LayoutStyle, Reactive,
    ReactiveList, RwSignal, SizeDimension, box_item, focus::FocusId, place_item,
};

use crate::EmptyContent;
use crate::collections::list::list;
use crate::controls::text_input::text_input::{TextInputProps, text_input};
use crate::shared::fuzzy::fuzzy_match;
use crate::shared::popup;
use crate::strings;

/// What a list searched by typing says: its field's hint, and what stands in place of its rows while the search finds none of them.
#[derive(Clone)]
pub(crate) struct Searching {
    pub(crate) placeholder: Reactive<String>,
    pub(crate) empty: EmptyContent,
}

impl Searching {
    /// What a caller gave: the field's hint, `None` taking the localized `default_placeholder`, and the empty state in place of the rows ([`no_results`]).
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

/// What stands in place of the rows of a search of `size` that finds none of them: the empty state `empty` holds, else one titled by the localized `telar_components.no_results` message, its title heard as a status as it appears.
pub(crate) fn no_results(
    empty: &EmptyContent,
    size: ControlSize,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    empty.build(
        || {
            crate::EmptyStateProps::props()
                .title(Reactive::of(|| strings::text(strings::NO_RESULTS)))
                .size(size)
                .build()
        },
        |props| props.announced = true,
    )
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
    /// Whether more rows are on their way, fetched for the query: said under the rows while it reads true, in place of saying none matches.
    pub(crate) loading: Reactive<bool>,
}

/// The field over the rows `searched` describes, and the status said under them while more are on their way or in their place while its query finds none, set apart from the rows by the gap a control keeps from what it heads.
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
        loading,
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
            .track_focus_id(field)
            .build(),
    )?;
    place_item(input.layout_node(), |style| {
        style.width(SizeDimension::Percent(1.0))
    })?;
    let says = {
        let (matches, loading) = (Rc::clone(&matches), loading.clone());
        Rc::new(move || loading.get() || !matches())
    };
    let status = status(
        size,
        Some(searching.empty.clone()),
        loading,
        Rc::clone(&matches),
        lead,
        row_height,
    )?;
    Ok(popup::Search {
        field: Some(input),
        status,
        says,
        matches,
        gap: crate::shared::gap_md(size),
    })
}

/// What a list searched by what is typed into the control it drops from stands beside: no field of its own, and under its rows the status of the search, the empty state `empty` holds ([`no_results`]) while it finds none of them and the localized `telar_components.loading` beside a spinner while `searched` says more are on their way, its rows still shown. `searched` describes the rows and their query as [`head`] takes them.
pub(crate) fn typed(
    searched: Searched,
    empty: EmptyContent,
    size: ControlSize,
) -> Result<popup::Search, LayoutError> {
    let Searched {
        matches,
        lead,
        row_height,
        loading,
        ..
    } = searched;
    beside_rows(size, Some(empty), loading, matches, lead, row_height)
}

/// What a list walked from its trigger alone, searched by nothing, stands beside: under its rows the localized `telar_components.loading` beside a spinner while `loading` reads true, its rows still shown, and nothing else. `matches` says whether it has any row, `lead` and `row_height` how its rows stand, as [`Searched`] says them.
pub(crate) fn loading(
    loading: Reactive<bool>,
    matches: Rc<dyn Fn() -> bool>,
    lead: Rc<dyn Fn() -> f32>,
    row_height: f32,
    size: ControlSize,
) -> Result<popup::Search, LayoutError> {
    beside_rows(size, None, loading, matches, lead, row_height)
}

/// The status said under a list's rows with no field over them, set apart by the gap between a control's parts: that more are on their way while `loading` reads true, else `empty`, if there is one, while `matches` finds none.
fn beside_rows(
    size: ControlSize,
    empty: Option<EmptyContent>,
    loading: Reactive<bool>,
    matches: Rc<dyn Fn() -> bool>,
    lead: Rc<dyn Fn() -> f32>,
    row_height: f32,
) -> Result<popup::Search, LayoutError> {
    let says = {
        let (matches, loading, empty) = (Rc::clone(&matches), loading.clone(), empty.is_some());
        Rc::new(move || loading.get() || (empty && !matches()))
    };
    let status = status(size, empty, loading, Rc::clone(&matches), lead, row_height)?;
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

/// The status said beside rows searched by typing: that more are on their way while `loading` reads true, a row as tall as theirs lined up with their labels, else, while `matches` finds none, what `empty` shows ([`no_results`]), if it is there, else nothing.
fn status(
    size: ControlSize,
    empty: Option<EmptyContent>,
    loading: Reactive<bool>,
    matches: Rc<dyn Fn() -> bool>,
    lead: Rc<dyn Fn() -> f32>,
    row_height: f32,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let says_empty = empty.is_some();
    let said = move || match (loading.get(), says_empty && !matches()) {
        (true, _) => vec![Said::Loading],
        (false, true) => vec![Said::NothingFound],
        (false, false) => Vec::new(),
    };
    let list = ReactiveList::with_style(
        LayoutStyle::column(),
        said,
        |said| *said,
        move |said| match said {
            Said::Loading => {
                let marker = Children::one(move || {
                    let spinner = crate::spinner(
                        crate::SpinnerProps::props()
                            .label(Reactive::of(|| strings::text(strings::LOADING)))
                            .label_hidden(true)
                            .size(size)
                            .build(),
                    )?;
                    let shown = telar::Container::new(LayoutStyle::row(), vec![spinner])?;
                    Ok(box_item(telar::Accessible::a11y_hidden(shown)))
                });
                let label = Reactive::of(|| strings::text(strings::LOADING));
                let status = list::status_row(size, label, marker, Rc::clone(&lead), row_height)?;
                Ok(box_item(status))
            }
            Said::NothingFound => no_results(
                empty
                    .as_ref()
                    .expect("only a list that says when nothing matches says it"),
                size,
            ),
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
