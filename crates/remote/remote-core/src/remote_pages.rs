//! [`remote_pages`]: reading a list a page at a time from a component.

use std::panic::Location;
use std::rc::Rc;

use reactive_core::RwSignal;

use crate::pages::Wants;
use crate::remote::read;
use crate::{Activity, FetchPages, Pages, Remote, RemoteState};

/// A list read a page at a time by the component that made this, as [`Remote`] reads what arrives whole.
pub struct RemotePages<P: FetchPages>(Remote<P>);

// Hand-written, because `#[derive]` would demand them of `P`, which names what is read and never what the handle stores.
impl<P: FetchPages> Clone for RemotePages<P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: FetchPages> Copy for RemotePages<P> {}

/// Two handles are equal when one was copied from the other, whatever they read.
impl<P: FetchPages> PartialEq for RemotePages<P> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<P: FetchPages> Eq for RemotePages<P> {}

/// Reads the list `key` names a page at a time, and the one it names next whenever a signal it read changes. Its first page is asked for now, and the others as they are [called for](RemotePages::load_next).
///
/// ```
/// use telar_remote_core::{FetchPages, Page, remote_pages};
/// # use std::convert::Infallible;
/// #
/// # #[derive(Clone, PartialEq, Eq, Hash)]
/// # struct Messages { chat: u32 }
/// #
/// # impl FetchPages for Messages {
/// #     type Item = String;
/// #     type Cursor = u32;
/// #     type Error = Infallible;
/// #     async fn fetch_page(self, _: Option<u32>) -> Result<Page<String, u32>, Infallible> {
/// #         Ok(Page { items: Vec::new(), next: None, previous: None })
/// #     }
/// # }
///
/// let chat = reactive_core::signal(1);
/// let messages = remote_pages(move || Messages { chat: chat.get() });
/// let reached_the_end = move || messages.load_next();
/// ```
#[track_caller]
pub fn remote_pages<P: FetchPages>(key: impl Fn() -> P + 'static) -> RemotePages<P> {
    RemotePages(read(move || Some(key()), Location::caller()))
}

/// [`remote_pages`] for what may have nothing to ask for yet, as [`remote_when`](crate::remote_when) is.
#[track_caller]
pub fn remote_pages_when<P: FetchPages>(key: impl Fn() -> Option<P> + 'static) -> RemotePages<P> {
    RemotePages(read(key, Location::caller()))
}

type Rows<P> = RemoteState<Rc<Vec<<P as FetchPages>::Item>>, <P as FetchPages>::Error>;

fn rows_of<P: FetchPages>(state: RemoteState<Rc<Pages<P::Item, P::Cursor>>, P::Error>) -> Rows<P> {
    match state {
        RemoteState::Idle => RemoteState::Idle,
        RemoteState::Loading => RemoteState::Loading,
        RemoteState::Ready(pages) => RemoteState::Ready(Rc::clone(pages.rows())),
        RemoteState::Failed(error) => RemoteState::Failed(error),
    }
}

impl<P: FetchPages> RemotePages<P> {
    /// Shows the rows of the key it read last while the next one loads: see [`Remote::keep_previous`].
    #[track_caller]
    pub fn keep_previous(self) -> Self {
        Self(self.0.keep_previous())
    }

    /// Whether what is shown is of the key before: see [`Remote::is_previous`].
    #[track_caller]
    pub fn is_previous(&self) -> bool {
        self.0.is_previous()
    }

    /// Every row that has arrived, following it.
    #[track_caller]
    pub fn get(&self) -> Rows<P> {
        rows_of::<P>(self.0.get())
    }

    /// [`get`](Self::get) without following it, for an event handler.
    #[track_caller]
    pub fn peek(&self) -> Rows<P> {
        rows_of::<P>(self.0.peek())
    }

    /// The rows alone, `None` until the first page arrives. Follows them as [`get`](Self::get) does.
    #[track_caller]
    pub fn data(&self) -> Option<Rc<Vec<P::Item>>> {
        self.get().into_ready()
    }

    /// Asks for the page after the last row. Nothing happens where there is none, or before the first page has arrived, and a page already asked for is not asked for twice, so a list calls this as often as its end comes near.
    #[track_caller]
    pub fn load_next(&self) {
        self.0.extend(Pages::has_next, |wants| wants.next);
    }

    /// Asks for the page before the first row, as [`load_next`](Self::load_next) does for the one after the last.
    #[track_caller]
    pub fn load_previous(&self) {
        self.0.extend(Pages::has_previous, |wants| wants.previous);
    }

    /// Whether there are more rows after the last, following it.
    #[track_caller]
    pub fn has_next(&self) -> bool {
        self.0.is_held(Pages::has_next)
    }

    /// Whether there are more rows before the first, following it.
    #[track_caller]
    pub fn has_previous(&self) -> bool {
        self.0.is_held(Pages::has_previous)
    }

    /// Whether the page after the last row is being asked for, following it.
    #[track_caller]
    pub fn is_loading_next(&self) -> bool {
        self.is_loading(|wants| wants.next)
    }

    /// Whether the page before the first row is being asked for, following it.
    #[track_caller]
    pub fn is_loading_previous(&self) -> bool {
        self.is_loading(|wants| wants.previous)
    }

    #[track_caller]
    fn is_loading(&self, end: impl Fn(Wants) -> RwSignal<bool>) -> bool {
        self.0.is_wanted(end) && self.activity() != Activity::Idle
    }

    /// Whether any of it is being asked for, following it.
    #[track_caller]
    pub fn activity(&self) -> Activity {
        self.0.activity()
    }

    /// Why the last request failed, be it for another page or for the ones held, while those are still shown: see [`Remote::refresh_error`].
    #[track_caller]
    pub fn refresh_error(&self) -> Option<P::Error> {
        self.0.refresh_error()
    }

    /// Asks for the pages held again, one after another from the first of them, and shows them together once all have arrived.
    #[track_caller]
    pub fn refresh(&self) {
        self.0.refresh();
    }
}

#[cfg(test)]
#[path = "remote_pages.test.rs"]
mod tests;
