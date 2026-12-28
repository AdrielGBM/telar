//! What a page is, what its template is handed, and how long a host keeps it.

use std::fmt::Debug;

use telar::{OwnerCell, Route};

/// Which page a route shows, apart from how it shows it.
///
/// A [`Route`] says it with its address: two routes are one page when their locations have the same segments, so `/products?page=2` is the page `/products` shows, with another parameter. A type with no address outside the process writes one line, and each of its values is a page of its own:
///
/// ```
/// use telar_navigate::PageIdentity;
///
/// #[derive(Clone, Debug, PartialEq)]
/// enum Screen {
///     Inbox,
///     Message(u32),
/// }
///
/// impl PageIdentity for Screen {}
///
/// assert!(!Screen::Message(1).is_same_page(&Screen::Message(2)));
/// ```
#[diagnostic::on_unimplemented(
    message = "a host cannot tell the pages of `{Self}` apart",
    note = "implement `Route` for `{Self}` where its pages have an address, or write `impl PageIdentity for {Self} {{}}` where each value is a page of its own"
)]
pub trait PageIdentity: Clone + PartialEq + Debug + 'static {
    /// Whether `other` shows the same page, perhaps with other parameters.
    fn is_same_page(&self, other: &Self) -> bool {
        self == other
    }
}

impl<R: Route + PartialEq + Debug + 'static> PageIdentity for R {
    fn is_same_page(&self, other: &Self) -> bool {
        // A location is built only for routes that differ, since a host asks this of its whole stack.
        self == other || self.to_location().segments() == other.to_location().segments()
    }
}

/// The page a [`nav_host`](crate::nav_host) or a [`tab_host`](crate::tab_host) is building, as its `page` template is handed it: a `Copy` handle that lasts as long as the page.
///
/// It is no signal, so a template that matches on it is not built again as the page's parameters change.
pub struct PageEntry<R: 'static> {
    route: OwnerCell<R>,
}

// Hand-written, because `#[derive]` would bound these on `R`, which the handle names and never stores.
impl<R: 'static> Clone for PageEntry<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: 'static> Copy for PageEntry<R> {}

impl<R: Clone + 'static> PageEntry<R> {
    pub(crate) fn new(route: R) -> Self {
        Self {
            route: OwnerCell::new(route),
        }
    }

    /// The route the page was opened with, which its template builds from. The parameters it has come to since are on the stack: see [`Navigator::current`](crate::Navigator::current).
    pub fn route(&self) -> R {
        self.route.get()
    }
}

/// How long a [`nav_host`](crate::nav_host) or a [`tab_host`](crate::tab_host) keeps a page it built, set with `policy`.
///
/// Which entries are one page is the same under both: those next to each other on the stack that show [the same page](PageIdentity) share it, so a parameter pushed, popped or replaced leaves it as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PagePolicy {
    /// One page for each page the routes name, kept after the stack leaves it as [`KeptPages`] says. Revisiting reuses that subtree and everything in it: scroll position, form state, in-flight work. A page that appears twice on the stack is the same one in both places.
    KeepAlive(KeptPages),
    /// A page for as long as its entries are on the stack: pushing builds one, popping its last entry releases it, and the same page at two separate depths is two independent instances, the semantics of a native page stack. Going back still finds the screen as it was left, because its entry never went away. Releasing the page drops its widgets, and with them their signals and effects.
    Transient,
}

impl Default for PagePolicy {
    /// The ten pages left last, kept: enough for what a reader goes back to, bounded where each visited address is a page.
    fn default() -> Self {
        PagePolicy::KeepAlive(KeptPages::Last(10))
    }
}

/// Which pages a host keeps once they are off its stack, under [`PagePolicy::KeepAlive`]. A page on the stack is never released.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeptPages {
    /// Every page it built, for the life of the host: for a small fixed set of destinations, since a page for each visited id is never freed.
    All,
    /// This many, the ones shown last. One released is built anew when it is come back to.
    Last(usize),
}

telar::__previews! {
    impl telar::preview::PreviewArg for PagePolicy {
        const CONTROL: telar::preview::ControlKind = telar::preview::ControlKind::Choice {
            variants: &["KeepAlive", "KeepAll", "Transient"],
        };

        fn to_arg_value(&self) -> telar::preview::ArgValue {
            let choice = match self {
                PagePolicy::KeepAlive(KeptPages::Last(_)) => "KeepAlive",
                PagePolicy::KeepAlive(KeptPages::All) => "KeepAll",
                PagePolicy::Transient => "Transient",
            };
            telar::preview::ArgValue::Choice(choice.to_string())
        }

        fn from_arg_value(value: &telar::preview::ArgValue) -> Option<Self> {
            let telar::preview::ArgValue::Choice(choice) = value else {
                return None;
            };
            match choice.as_str() {
                "KeepAlive" => Some(PagePolicy::default()),
                "KeepAll" => Some(PagePolicy::KeepAlive(KeptPages::All)),
                "Transient" => Some(PagePolicy::Transient),
                _ => None,
            }
        }
    }
}

/// Where the run of entries that show the page of `stack[index]` starts: the entries next to each other below it that show the same one.
pub(crate) fn run_start<R: PageIdentity>(stack: &[R], index: usize) -> usize {
    (1..=index)
        .rev()
        .find(|&at| !stack[at - 1].is_same_page(&stack[at]))
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "page.test.rs"]
pub(crate) mod tests;
