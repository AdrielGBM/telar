//! [`FetchPages`]: a resource that arrives a page at a time, and [`Pages`], what has arrived of it.

use std::future::Future;
use std::hash::Hash;
use std::rc::Rc;

use reactive_core::{RwSignal, signal};
use serde::{Deserialize, Serialize};

use crate::{Failure, Feed, Fetch, LocalFuture, Policy};

/// A resource that is a list read a page at a time, such as an endless feed: declared as [`Fetch`] is, by the type of its key, and read with [`remote_pages`](crate::remote_pages).
///
/// ```
/// use telar_remote_core::{FetchPages, Page, Policy};
/// # use std::convert::Infallible;
///
/// #[derive(Clone, PartialEq)]
/// struct Message {
///     id: u32,
///     text: String,
/// }
///
/// #[derive(Clone, PartialEq, Eq, Hash)]
/// struct Messages {
///     chat: u32,
/// }
///
/// impl FetchPages for Messages {
///     type Item = Message;
///     type Cursor = u32;
///     type Error = Infallible;
///
///     async fn fetch_page(self, at: Option<u32>) -> Result<Page<Message, u32>, Infallible> {
///         let from = at.unwrap_or(0);
///         let items = (from..from + 20).map(|id| Message { id, text: String::new() });
///         Ok(Page {
///             items: items.collect(),
///             next: Some(from + 20),
///             previous: None,
///         })
///     }
/// }
/// ```
///
/// Whatever takes a [`Fetch`] takes one of these, with [`Pages`] for its data: [`Mutate::changes`](crate::Mutate::changes) names it, a draft edits it and a cache is told of it.
pub trait FetchPages: Clone + Eq + Hash + 'static {
    /// One row. Rows are compared, as [`Fetch::Data`] is.
    type Item: Clone + PartialEq + 'static;

    /// What the server is asked for a page with: an id, an offset, a token.
    type Cursor: Clone + PartialEq + 'static;

    /// Why a page may not arrive.
    type Error: Failure;

    /// Asks for the page `at` a cursor another one named, or for the first.
    fn fetch_page(
        self,
        at: Option<Self::Cursor>,
    ) -> impl Future<Output = Result<Page<Self::Item, Self::Cursor>, Self::Error>> + 'static;

    /// Hears of it by itself: see [`Fetch::follow`].
    fn follow(self, feed: Feed<Self>) -> Option<LocalFuture<Result<(), Self::Error>>> {
        let _ = feed;
        None
    }

    /// When it is asked for again, retried and forgotten: [`Policy::new`] unless it says otherwise.
    fn policy() -> Policy<Self> {
        Policy::new()
    }
}

impl<P: FetchPages> Fetch for P {
    type Data = Pages<P::Item, P::Cursor>;
    type Error = P::Error;

    async fn fetch(self) -> Result<Self::Data, P::Error> {
        self.fetch_page(None).await.map(Pages::from)
    }

    fn follow(self, feed: Feed<Self>) -> Option<LocalFuture<Result<(), P::Error>>> {
        FetchPages::follow(self, feed)
    }

    fn policy() -> Policy<Self> {
        <P as FetchPages>::policy().in_pages(|key, extent, at_most| {
            Box::pin(gather(extent, at_most, move |at| {
                key.clone().fetch_page(at)
            }))
        })
    }
}

/// What a server answers for one page: its rows, and what to ask for the ones around it with. `None` where there are no more.
#[derive(Clone, Debug, PartialEq)]
pub struct Page<T, C> {
    /// Its rows, in the order they are read.
    pub items: Vec<T>,
    /// What the page after it is asked for with.
    pub next: Option<C>,
    /// What the page before it is asked for with. Needed by a list that opens in the middle, and by one that holds [so many pages at most](Policy::at_most).
    pub previous: Option<C>,
}

/// The pages held of a [`FetchPages`], one after another: every row in one list, and where each page of them ends. What a [draft](crate::Drafts) and [`RemoteCache::set`](crate::RemoteCache::set) are handed.
///
/// ```
/// use telar_remote_core::{Page, Pages};
///
/// let mut pages = Pages::from(Page {
///     items: vec!["Milk", "Bread"],
///     next: Some(2),
///     previous: None,
/// });
/// pages.push_front("Eggs");
/// pages.retain(|row| *row != "Milk");
/// assert_eq!(**pages.rows(), ["Eggs", "Bread"]);
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(
    serialize = "T: Serialize, C: Serialize",
    deserialize = "T: Deserialize<'de>, C: Deserialize<'de>"
))]
pub struct Pages<T, C> {
    #[serde(with = "shared_rows")]
    rows: Rc<Vec<T>>,
    parts: Vec<Part<C>>,
}

/// Where one page stands among the rows, and what it named.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Part<C> {
    /// What it was asked for with.
    at: Option<C>,
    len: usize,
    next: Option<C>,
    previous: Option<C>,
}

mod shared_rows {
    use std::rc::Rc;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<T: Serialize, S: Serializer>(
        rows: &Rc<Vec<T>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        rows.as_slice().serialize(serializer)
    }

    pub(super) fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Rc<Vec<T>>, D::Error> {
        Vec::deserialize(deserializer).map(Rc::new)
    }
}

/// The first page alone.
impl<T, C> From<Page<T, C>> for Pages<T, C> {
    fn from(page: Page<T, C>) -> Self {
        let (rows, part) = Part::split(page, None);
        Self {
            rows: Rc::new(rows),
            parts: vec![part],
        }
    }
}

impl<C> Part<C> {
    /// The rows of `page`, and where they stand once they are put among others.
    fn split<T>(page: Page<T, C>, at: Option<C>) -> (Vec<T>, Self) {
        let part = Self {
            at,
            len: page.items.len(),
            next: page.next,
            previous: page.previous,
        };
        (page.items, part)
    }
}

impl<T, C> Pages<T, C> {
    /// Every row held, in order.
    pub fn rows(&self) -> &Rc<Vec<T>> {
        &self.rows
    }

    /// Whether there are more after the last row.
    pub fn has_next(&self) -> bool {
        self.next().is_some()
    }

    /// Whether there are more before the first row: a list where new rows arrive at the top takes one only where this says there are none.
    pub fn has_previous(&self) -> bool {
        self.previous().is_some()
    }

    fn next(&self) -> Option<&C> {
        self.parts.last()?.next.as_ref()
    }

    fn previous(&self) -> Option<&C> {
        self.parts.first()?.previous.as_ref()
    }
}

impl<T: Clone, C> Pages<T, C> {
    /// Every row, to be edited in place.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        Rc::make_mut(&mut self.rows).iter_mut()
    }

    /// Leaves out the rows `stays` answers no for.
    pub fn retain(&mut self, mut stays: impl FnMut(&T) -> bool) {
        let mut rows = std::mem::take(Rc::make_mut(&mut self.rows)).into_iter();
        let mut kept = Vec::with_capacity(rows.len());
        for part in &mut self.parts {
            let before = kept.len();
            kept.extend(rows.by_ref().take(part.len).filter(&mut stays));
            part.len = kept.len() - before;
        }
        self.rows = Rc::new(kept);
    }

    /// Puts `row` before every other.
    pub fn push_front(&mut self, row: T) {
        Rc::make_mut(&mut self.rows).insert(0, row);
        if let Some(first) = self.parts.first_mut() {
            first.len += 1;
        }
    }

    /// Puts `row` after every other.
    pub fn push_back(&mut self, row: T) {
        Rc::make_mut(&mut self.rows).push(row);
        if let Some(last) = self.parts.last_mut() {
            last.len += 1;
        }
    }

    fn add_after(&mut self, at: Option<C>, page: Page<T, C>) {
        let (rows, part) = Part::split(page, at);
        self.parts.push(part);
        Rc::make_mut(&mut self.rows).extend(rows);
    }

    fn add_before(&mut self, at: Option<C>, page: Page<T, C>) {
        let (rows, part) = Part::split(page, at);
        self.parts.insert(0, part);
        Rc::make_mut(&mut self.rows).splice(0..0, rows);
    }

    /// Lets go of pages at the start while there are more than `at_most`, but of none there would be no way back to.
    fn trim_start(&mut self, at_most: Option<usize>) {
        while at_most.is_some_and(|pages| self.parts.len() > pages)
            && self.parts[1].previous.is_some()
        {
            let gone = self.parts.remove(0);
            Rc::make_mut(&mut self.rows).drain(..gone.len);
        }
    }

    /// [`trim_start`](Self::trim_start) at the end.
    fn trim_end(&mut self, at_most: Option<usize>) {
        while at_most.is_some_and(|pages| self.parts.len() > pages)
            && self.parts[self.parts.len() - 2].next.is_some()
        {
            self.parts.pop();
            let left = self.parts.iter().map(|part| part.len).sum();
            Rc::make_mut(&mut self.rows).truncate(left);
        }
    }
}

/// Which ends of a list a page is wanted at: raised by whoever reads it, and lowered once what they asked for has ended.
#[derive(Clone, Copy)]
pub(crate) struct Wants {
    pub(crate) next: RwSignal<bool>,
    pub(crate) previous: RwSignal<bool>,
}

impl Wants {
    pub(crate) fn none() -> Self {
        Self {
            next: signal(false),
            previous: signal(false),
        }
    }

    pub(crate) fn is_any(&self) -> bool {
        self.next.peek() || self.previous.peek()
    }

    pub(crate) fn lower(&self) {
        self.next.set_if_changed(false);
        self.previous.set_if_changed(false);
    }
}

/// What a request for a list starts from.
pub struct Extent<T> {
    pub(crate) held: Option<Rc<T>>,
    /// Whether what is held is left as it is, and only what is wanted at its ends is asked for.
    pub(crate) is_extension: bool,
    pub(crate) wants: Wants,
}

/// Asks for the pages that are held, from the first of them on and each with what the one before it names now, since rows may have come and gone between two; and then for what is wanted at either end, be it before this started or while it runs.
pub(crate) async fn gather<T, C, E, F>(
    extent: Extent<Pages<T, C>>,
    at_most: Option<usize>,
    fetch: impl Fn(Option<C>) -> F,
) -> Result<Pages<T, C>, E>
where
    T: Clone,
    C: Clone,
    F: Future<Output = Result<Page<T, C>, E>>,
{
    let mut pages = match extent.held {
        Some(held) if extent.is_extension => (*held).clone(),
        held => {
            let first = held.as_ref().and_then(|held| held.parts.first());
            let first = first.and_then(|first| first.at.clone());
            let mut pages = Pages {
                rows: Rc::default(),
                parts: Vec::new(),
            };
            pages.add_after(first.clone(), fetch(first).await?);
            let held = held.map_or(1, |held| held.parts.len());
            while pages.parts.len() < held
                && let Some(at) = pages.next().cloned()
            {
                pages.add_after(Some(at.clone()), fetch(Some(at)).await?);
            }
            pages
        }
    };
    let (mut asks_after, mut asks_before) = (true, true);
    loop {
        if extent.wants.next.peek() && std::mem::take(&mut asks_after) {
            if let Some(at) = pages.next().cloned() {
                pages.add_after(Some(at.clone()), fetch(Some(at)).await?);
                pages.trim_start(at_most);
            }
        } else if extent.wants.previous.peek() && std::mem::take(&mut asks_before) {
            if let Some(at) = pages.previous().cloned() {
                pages.add_before(Some(at.clone()), fetch(Some(at)).await?);
                pages.trim_end(at_most);
            }
        } else {
            return Ok(pages);
        }
    }
}

#[cfg(test)]
#[path = "pages.test.rs"]
mod tests;
