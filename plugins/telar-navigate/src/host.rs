//! [`NavHost`]: the widget that renders whichever page a [`Navigator`](crate::Navigator) names, and keeps the pages behind it alive.

use std::cell::RefCell;
use std::fmt::Debug;
use std::rc::Rc;

use telar::motion::Animated;
use telar::{
    Component, Container, Event, EventResult, Handler, LayoutError, LayoutItem, LayoutStyle,
    NodeId, OwnerId, Props, RenderNode, SizeDimension, Template, absolute_rect, box_item,
    dispose_owner, mark_dirty, new_container, owner_scope, remove_node, set_children, set_display,
    with_owner,
};

use crate::navigator::Navigator;
use crate::page::PagePolicy;
use crate::transition::NavTransition;

/// Builds a page for a route on its first visit, or a [`LayoutError`] if the page's widgets fail to construct.
type PageFactory<R> = dyn Fn(&R) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// What a built page is filed under — the runtime form of [`PagePolicy`].
///
/// A stack only ever mutates at its top (`push`/`pop`/`replace`/`reset` truncate or touch the last entry), so an entry never changes position while it lives: its index is a stable identity, with no per-entry id to mint or to carry through a hot-reload snapshot. The route is part of the key so `replace`, which reuses the top index for a different destination, still rebuilds.
#[derive(Clone, Debug, PartialEq)]
enum PageKey<R> {
    /// [`PagePolicy::KeepAlive`]: one page per route, shared by every stack position naming it.
    Route(R),
    /// [`PagePolicy::Transient`]: one page per stack entry.
    Entry { slot: usize, route: R },
}

impl<R: Clone + Eq> PageKey<R> {
    fn route(&self) -> &R {
        match self {
            PageKey::Route(r) | PageKey::Entry { route: r, .. } => r,
        }
    }

    /// Whether the key still names a live stack entry. A route-keyed page always does — it belongs to the host, not to a position — while an entry-keyed one dies with its slot (popped past, replaced, or reset away).
    fn is_live(&self, stack: &[R]) -> bool {
        match self {
            PageKey::Route(_) => true,
            PageKey::Entry { slot, route } => stack.get(*slot) == Some(route),
        }
    }
}

struct BuiltPage<R> {
    key: PageKey<R>,
    /// Its own cell, so a page is dispatched to while the host's own state is not borrowed — see [`Seen`].
    page: Rc<RefCell<Box<dyn LayoutItem>>>,
    node: NodeId,
    /// Everything the page's build created. A pruned page frees its layout node, so whatever it registered against that node has to go first — and its effects have to stop before they fire at a node that is gone.
    owner: OwnerId,
}

/// A running entrance animation for the page that just became active, plus its direction (forward push vs. back pop) so a slide enters from the correct side.
struct Entrance<R> {
    key: PageKey<R>,
    forward: bool,
    anim: Animated<f32>,
}

/// Everything a reconcile moves, behind one cell.
///
/// **A navigation is state, and state settles when the runtime flushes** — not when an event happens to walk past. The two are the same moment often enough to be mistaken for one, and were: the host reconciled in [`on_event`](Component::on_event) and nowhere else. What broke it is a press on an overlay. The loop offers a positioned event to the overlays first and, when one takes it, **skips the tree walk entirely** — that is the block that keeps a press on a panel off the pane behind it. A route changed from inside such a handler moved the navigator and reached no `on_event`, so the window went on drawing the page it was on, at full rate, until some later event did reach the tree: a menu row that navigates, and a screen that changes when the pointer next moves.
///
/// So the reconcile also happens where the subscription already was — [`view`](Component::view) reads the navigator, and now settles against it before it renders. `on_event` still settles first where it can, which is what keeps a press that *is* dispatched through the tree landing on the frame it was made in.
///
/// What that costs is interior mutability, and the borrows are why a page is its own cell: dispatching to one must not hold this open, or a handler that navigates re-enters it from the flush that follows.
struct Seen<R> {
    pages: Vec<BuiltPage<R>>,
    /// The route currently displayed — the shadow reconciled against `nav.current()`.
    current: R,
    /// Key of the displayed page: which of two pages for the same route is on screen, when the policy makes them distinct.
    current_key: PageKey<R>,
    /// Stack depth at the last applied navigation, to tell a forward push from a back pop.
    prev_depth: usize,
    entrance: Option<Entrance<R>>,
    /// The key whose page failed to build, so the reconcile that follows every event does not rebuild it until the navigator names another page.
    failed_key: Option<PageKey<R>>,
}

/// What a [`nav_host`] is handed.
#[derive(Props)]
pub struct NavHostProps<R: Clone + Debug + Eq + 'static> {
    /// The stack whose top the host shows. Navigating is done on it, from anywhere that holds a copy.
    pub nav: Navigator<R>,
    /// What a route's page holds, built from the route on its first visit, and again only as [`policy`](Self::policy) says. Every page fills the host.
    #[props(default)]
    pub page: Template<R>,
    /// How the incoming page arrives when the top of the stack changes. [`NavTransition::None`] by default.
    #[props(default)]
    pub transition: NavTransition,
    /// How long a built page is kept: one per route for the life of the host ([`PagePolicy::KeepAlive`], the default), or one per stack entry, released when it is popped ([`PagePolicy::Transient`]).
    #[props(default)]
    pub policy: PagePolicy,
    /// Runs when the page on screen changes, however the stack was moved: what closes a drawer once a destination in it is chosen.
    #[props(default = Handler::from(|| {}))]
    pub on_navigate: Handler,
}

/// Shows the top of a [`Navigator`]'s stack as a page.
///
/// Pages are built lazily on first visit, and kept as [`policy`](NavHostProps::policy) says. All built pages live in one container; only the active one is displayed, so the rest take no space, and a page left and come back to is as it was left.
pub fn nav_host<R: Clone + Debug + Eq + 'static>(
    props: NavHostProps<R>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let NavHostProps {
        nav,
        page,
        transition,
        policy,
        on_navigate,
    } = props;
    let host = NavHost::new(
        nav,
        move |route: &R| filled(page.build(route.clone())?),
        policy,
    )?
    .with_transition(transition)
    .on_navigate(on_navigate);
    Ok(box_item(host))
}

/// What a template built, in one box that fills the host as a page does.
pub(crate) fn filled(items: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Container::new(filling(), items)?))
}

/// The box a host fills, and each page and tab fills inside it.
pub(crate) fn filling() -> LayoutStyle {
    LayoutStyle::new()
        .flex_column()
        .flex_grow(1.0)
        .min_height(0.0)
        .width(SizeDimension::Percent(1.0))
}

/// The host [`nav_host`] builds: the stack's pages, and the reconcile that keeps the one on screen the one the stack names.
///
/// What happens to a page once built is the host's [`PagePolicy`]. A persistent page is filed under its route and reused forever; a stack page is filed under its stack entry, so pushing builds and popping releases, and the same route pushed twice is two screens. A navigation change is reconciled against the navigator whenever the host is asked for either half of itself — an event or a view — and drives the optional [`NavTransition`] on the incoming page. See `Seen` for why one of those was not enough.
pub(crate) struct NavHost<R: Clone + Debug + Eq + 'static> {
    nav: Navigator<R>,
    factory: Box<PageFactory<R>>,
    content_area: NodeId,
    seen: RefCell<Seen<R>>,
    transition: NavTransition,
    policy: PagePolicy,
    on_navigate: Option<Handler>,
    /// The owner every page is built under: one the host mints for itself, parented to whatever built the host.
    ///
    /// **Not whichever owner happens to be running when a page is wanted.** A page is built during a reconcile, and a reconcile can be reached from inside the page being left — so an ambient parent makes the incoming page a *child* of the outgoing one. [`prune`](Self::prune) then uproots the outgoing owner and every descendant with it, taking the new page's signals, effects and contexts while its layout nodes stay in the tree. What that leaves on screen is a page that draws and composes at full rate, and whose handlers still report events as handled, while nothing they set is read by anybody — a window that looks frozen with no error anywhere.
    ///
    /// Minting rather than capturing is the half that matters in an app: a root is mounted outside every scope, so a host that captured [`current_owner`](telar::current_owner) would hold `None`, and building under `None` changes nothing — [`with_owner`] pushes no frame for it and the ambient owner stays current.
    ///
    /// A page's lifetime is the host's to decide, so the host is what owns it.
    owner: Option<OwnerId>,
}

impl<R: Clone + Debug + Eq + 'static> NavHost<R> {
    /// Starts a host over `nav`, building the page for its current route at once, so a factory error surfaces here rather than on the first navigation.
    pub(crate) fn new(
        nav: Navigator<R>,
        factory: impl Fn(&R) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        policy: PagePolicy,
    ) -> Result<Self, LayoutError> {
        let content_area = new_container(filling(), &[])?;
        let root = nav.current();
        let prev_depth = nav.depth();
        let host = Self {
            nav,
            factory: Box::new(factory),
            content_area,
            seen: RefCell::new(Seen {
                pages: Vec::new(),
                current: root.clone(),
                current_key: PageKey::Route(root.clone()),
                prev_depth,
                entrance: None,
                failed_key: None,
            }),
            transition: NavTransition::None,
            policy,
            on_navigate: None,
            // Minted here, not read off the ambient scope: mounting an app root runs outside every owner, so a host that only captured one would find `None` and go on parenting pages to the caller of the moment.
            owner: Some({
                let scope = owner_scope();
                let id = scope.id();
                drop(scope);
                id
            }),
        };
        let key = host.key_for(&root);
        host.seen.borrow_mut().current_key = key.clone();
        if let Err(error) = host.ensure_built(key) {
            remove_node(host.content_area);
            return Err(error);
        }
        host.refresh_display();
        Ok(host)
    }

    /// Sets the animation played on the incoming page when navigation changes the current route.
    pub(crate) fn with_transition(mut self, transition: NavTransition) -> Self {
        self.transition = transition;
        self
    }

    /// Sets what runs when the page on screen changes. A tab's host has none: its [`TabHost`](crate::tabs::TabHost) says so for every tab.
    pub(crate) fn on_navigate(mut self, on_navigate: Handler) -> Self {
        self.on_navigate = Some(on_navigate);
        self
    }

    /// The key a route's page is filed under right now: its stack slot when pages are transient, the route itself when they are kept. Only the top of the stack is ever displayed, so the slot is the current depth minus one.
    fn key_for(&self, route: &R) -> PageKey<R> {
        match self.policy {
            PagePolicy::KeepAlive => PageKey::Route(route.clone()),
            PagePolicy::Transient => PageKey::Entry {
                slot: self.nav.peek_stack(|s| s.len().saturating_sub(1)),
                route: route.clone(),
            },
        }
    }

    /// The page filed under `key`, or nothing when it has not been built.
    ///
    /// Handed back as its own handle rather than an index into [`Seen::pages`], because what the caller does with it is call into it — and a page's own handler may navigate, which comes straight back here.
    fn page_at(&self, key: &PageKey<R>) -> Option<Rc<RefCell<Box<dyn LayoutItem>>>> {
        let seen = self.seen.borrow();
        let found = seen.pages.iter().find(|p| &p.key == key)?;
        Some(found.page.clone())
    }

    /// Builds and caches the page for `key` if it isn't already, appending its node to the container.
    fn ensure_built(&self, key: PageKey<R>) -> Result<(), LayoutError> {
        if self.page_at(&key).is_some() {
            return Ok(());
        }
        // Built under the host's own owner, and outside every borrow of `seen`: building a page runs the caller's code, and whatever it reads, writes or navigates must find this host as it always is.
        let (owner, page) = with_owner(self.owner, || {
            let scope = owner_scope();
            let owner = scope.id();
            let page = (self.factory)(key.route());
            drop(scope);
            (owner, page)
        });
        let page = match page {
            Ok(page) => page,
            Err(error) => {
                dispose_owner(owner);
                return Err(error);
            }
        };
        let node = page.layout_node();
        let mut seen = self.seen.borrow_mut();
        seen.pages.push(BuiltPage {
            key,
            page: Rc::new(RefCell::new(page)),
            node,
            owner,
        });
        let nodes: Vec<NodeId> = seen.pages.iter().map(|p| p.node).collect();
        drop(seen);
        set_children(self.content_area, &nodes)?;
        Ok(())
    }

    fn refresh_display(&self) {
        let seen = self.seen.borrow();
        for p in &seen.pages {
            set_display(p.node, p.key == seen.current_key);
        }
    }

    /// Makes `route` the displayed page: build it if needed, toggle visibility, mark the container dirty (the runner's `relayout_if_dirty` re-lays the host-owned root — never `compute_layout` here), start the entrance animation, and say the page changed.
    ///
    /// Reports whether the page was built and shown. A build error is logged once and remembered, and leaves the previous page on screen.
    fn apply(&self, route: R) -> bool {
        let new_depth = self.nav.depth();
        let key = self.key_for(&route);
        if let Err(error) = self.ensure_built(key.clone()) {
            tracing::error!(route = ?route, "the page could not be built, so the previous page stays: {error}");
            self.seen.borrow_mut().failed_key = Some(key);
            return false;
        }
        let forward = {
            let mut seen = self.seen.borrow_mut();
            seen.failed_key = None;
            let forward = new_depth >= seen.prev_depth;
            seen.prev_depth = new_depth;
            seen.current = route.clone();
            seen.current_key = key.clone();
            forward
        };
        self.refresh_display();
        mark_dirty(self.content_area).ok();

        if let Some(anim) = self.transition.start() {
            self.seen.borrow_mut().entrance = Some(Entrance {
                key: key.clone(),
                forward,
                anim,
            });
        }

        self.prune();
        if let Some(on_navigate) = &self.on_navigate {
            on_navigate.run();
        }
        true
    }

    /// Releases every entry-keyed page whose stack entry is gone — popped past, replaced, or reset away. Route-keyed pages ([`PagePolicy::KeepAlive`]) belong to the host and are never pruned.
    ///
    /// Mirrors `ReactiveList`'s unmount order: detach the survivors first so a disposed node is out of the tree before it is freed, then free it, then let the page drop. That last drop is the point of the whole policy — it releases the page's widgets, and with them their signals and effects.
    fn prune(&self) {
        let live = self.nav.peek_stack(|s| s.to_vec());
        let mut seen = self.seen.borrow_mut();
        if seen.pages.iter().all(|p| p.key.is_live(&live)) {
            return;
        }
        let (keep, disposed): (Vec<_>, Vec<_>) = std::mem::take(&mut seen.pages)
            .into_iter()
            .partition(|p| p.key.is_live(&live));
        seen.pages = keep;
        let nodes: Vec<NodeId> = seen.pages.iter().map(|p| p.node).collect();
        drop(seen);
        set_children(self.content_area, &nodes).ok();
        // Dropped with nothing borrowed: what goes with a page is every widget it built, and a destructor is code like any other.
        for page in disposed {
            dispose_owner(page.owner);
            remove_node(page.node);
        }
    }

    /// Reconciles the displayed page against the navigator's current route, building and animating in the new page when they diverge.
    ///
    /// Both halves of [`Component`] call this — [`on_event`](Component::on_event) for a press dispatched through the tree, [`view`](Component::view) for every other way the navigator can move, an overlay's own handler among them (see `Seen`).
    ///
    /// Reports whether it actually navigated. Takes `&self` so a view can settle before it renders, this host's own and a [`TabHost`](crate::tabs::TabHost)'s around it.
    pub(crate) fn sync(&self) -> bool {
        let top = self.nav.current();
        // Compared by key, not by route: pushing the route already on screen is still a new stack entry, and under [`PagePolicy::Transient`] that entry gets its own page.
        let key = self.key_for(&top);
        let mut seen = self.seen.borrow_mut();
        if key == seen.current_key {
            seen.failed_key = None;
            return false;
        }
        if seen.failed_key.as_ref() == Some(&key) {
            return false;
        }
        drop(seen);
        self.apply(top)
    }

    fn current_page(&self) -> Option<Rc<RefCell<Box<dyn LayoutItem>>>> {
        let key = self.seen.borrow().current_key.clone();
        self.page_at(&key)
    }

    /// The current (top) route being displayed.
    #[cfg(test)]
    pub(crate) fn current(&self) -> R {
        self.seen.borrow().current.clone()
    }

    /// Every page built so far, for the tests that count them and for no one else.
    #[cfg(test)]
    fn built(&self) -> std::cell::Ref<'_, Vec<BuiltPage<R>>> {
        std::cell::Ref::map(self.seen.borrow(), |seen| &seen.pages)
    }

    /// Hands `event` to the page on screen, then settles: what [`on_event`](Component::on_event) does, through a shared reference so a [`TabHost`](crate::tabs::TabHost) can reach a tab's host without holding it.
    pub(crate) fn dispatch(&self, event: &Event) -> EventResult {
        // Nothing of the host is borrowed while the page answers: a handler that navigates comes straight back through `sync`, and on an unbatched runtime it does so before this call has returned.
        let handled = match self.current_page() {
            Some(page) => page.borrow_mut().on_event(event),
            None => EventResult::Ignored,
        };
        self.sync();
        handled
    }

    fn wrap_transition(&self, child: RenderNode, progress: f32, forward: bool) -> RenderNode {
        let width = absolute_rect(self.content_area)
            .map(|r| r.width)
            .unwrap_or(0.0);
        self.transition.wrap(child, progress, forward, width)
    }
}

impl<R: Clone + Debug + Eq + 'static> Component for NavHost<R> {
    fn view(&self) -> RenderNode {
        // Reconciled here as well as in `on_event`, and this is the half that catches everything else. Subscribing to the navigator makes this run again on every navigation, and settling first is what makes the page it renders the one the navigator names.
        self.sync();
        let Some(page) = self.current_page() else {
            return RenderNode::Empty;
        };
        let page_view = page.borrow().view();
        let seen = self.seen.borrow();
        if let Some(entrance) = &seen.entrance
            && entrance.key == seen.current_key
            && !entrance.anim.is_settled()
        {
            // Reading the animated value subscribes this view to the ticker, so it re-renders each frame until the page settles at its resting identity transform.
            let progress = entrance.anim.get();
            let forward = entrance.forward;
            drop(seen);
            return self.wrap_transition(page_view, progress, forward);
        }
        page_view
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.dispatch(event)
    }
}

impl<R: Clone + Debug + Eq + 'static> LayoutItem for NavHost<R> {
    fn layout_node(&self) -> NodeId {
        self.content_area
    }
}

impl<R: Clone + Debug + Eq + 'static> Drop for NavHost<R> {
    /// Releases the owner [`new`](Self::new) minted, and every page owner under it. A host built outside any scope is a root with no ancestor to be uprooted by, so nothing else would ever free it.
    fn drop(&mut self) {
        if let Some(owner) = self.owner {
            dispose_owner(owner);
        }
    }
}

#[cfg(test)]
#[path = "host.test.rs"]
mod tests;
