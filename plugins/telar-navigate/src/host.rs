//! [`NavHost`]: the widget that renders whichever page a [`Navigator`](crate::Navigator) names, and keeps the pages behind it alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use telar::{
    Children, Component, Container, Event, EventResult, Handler, HoldPlace, LayoutError,
    LayoutItem, LayoutStyle, NodeId, OwnerId, Props, RenderNode, SizeDimension, Template, box_item,
    dispose_owner, effect, mark_dirty, new_container, owner_scope, place_holds, remove_node,
    set_children, set_display, use_absolute_rect, with_owner,
};

use crate::guard::Standing;
use crate::navigator::{Navigator, Shows};
use crate::page::{KeptPages, PageEntry, PageIdentity, PageKey, PagePolicy};
use crate::transition::{Entrance, NavTransition};

/// Builds a page on its first visit, or a [`LayoutError`] if the page's widgets fail to construct.
type PageFactory<R> = dyn Fn(PageEntry<R>) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// Builds what the host shows while its page waits on the guard.
pub(crate) type WaitingFactory = dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>;

/// What a host built and shows: a page, or what stands in for one.
struct Built {
    /// Its own cell, so it is dispatched to while the host's own state is not borrowed — see [`Seen`].
    item: Rc<RefCell<Box<dyn LayoutItem>>>,
    node: NodeId,
    /// Everything its build created. What is released frees its layout node, so whatever it registered against that node has to go first — and its effects have to stop before they fire at a node that is gone.
    owner: OwnerId,
}

impl Built {
    /// Built under `parent`, the host's own owner, and outside every borrow of the host: building runs the caller's code, and whatever it reads, writes or navigates must find the host as it always is.
    fn under(
        parent: Option<OwnerId>,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        let (owner, item) = with_owner(parent, || {
            let scope = owner_scope();
            (scope.id(), build())
        });
        match item {
            Ok(item) => Ok(Self {
                node: item.layout_node(),
                item: Rc::new(RefCell::new(item)),
                owner,
            }),
            Err(error) => {
                dispose_owner(owner);
                Err(error)
            }
        }
    }

    /// Frees it, once its node is out of the tree. Called with nothing borrowed: what goes with it is every widget it built, and a destructor is code like any other.
    fn release(self) {
        dispose_owner(self.owner);
        remove_node(self.node);
    }
}

struct BuiltPage<R> {
    key: PageKey<R>,
    built: Built,
}

/// Everything a reconcile moves, behind one cell.
///
/// **A navigation is state, and state settles when the runtime flushes** — not when an event happens to walk past. The two are the same moment often enough to be mistaken for one, and were: the host reconciled in [`on_event`](Component::on_event) and nowhere else. What broke it is a press on an overlay. The loop offers a positioned event to the overlays first and, when one takes it, **skips the tree walk entirely** — that is the block that keeps a press on a panel off the pane behind it. A route changed from inside such a handler moved the navigator and reached no `on_event`, so the window went on drawing the page it was on, at full rate, until some later event did reach the tree: a menu row that navigates, and a screen that changes when the pointer next moves.
///
/// So the reconcile also happens where the subscription already was — [`view`](Component::view) reads the navigator, and now settles against it before it renders. `on_event` still settles first where it can, which is what keeps a press that *is* dispatched through the tree landing on the frame it was made in.
///
/// What that costs is interior mutability, and the borrows are why a page is its own cell: dispatching to one must not hold this open, or a handler that navigates re-enters it from the flush that follows.
struct Seen<R> {
    /// In the order they were last shown, the one on screen at the end.
    pages: Vec<BuiltPage<R>>,
    /// The stack as the host last settled against it, which tells whether there is anything to settle.
    stack: Vec<R>,
    /// Key of the displayed page, which is not the top's when that one could not be built.
    current_key: PageKey<R>,
    /// What is shown in place of the current page while the guard has not answered for it.
    waiting: Option<Built>,
    /// Whether what is on screen was last settled for a page that waits.
    waits: bool,
    /// The guard released a page, or had not settled the stack yet, so the next reconcile has something to do though the stack is the same.
    is_unsettled: bool,
}

impl<R: PageIdentity> Seen<R> {
    /// Makes the page filed under `key` the one on screen, and the last one shown.
    fn show(&mut self, key: PageKey<R>) {
        if let Some(at) = self.pages.iter().position(|page| page.key.is_same(&key)) {
            self.pages[at..].rotate_left(1);
        }
        self.current_key = key;
    }

    /// The nodes of everything built, in the order the container holds them.
    fn nodes(&self) -> Vec<NodeId> {
        let pages = self.pages.iter().map(|page| page.built.node);
        pages
            .chain(self.waiting.iter().map(|waiting| waiting.node))
            .collect()
    }

    /// Takes out the pages `policy` keeps no longer: those off the stack, but for the ones it keeps of them, shown last.
    fn take_released(&mut self, policy: PagePolicy) -> Vec<BuiltPage<R>> {
        let kept = match policy {
            PagePolicy::KeepAlive(KeptPages::All) => return Vec::new(),
            PagePolicy::KeepAlive(KeptPages::Last(kept)) => kept,
            PagePolicy::Transient => 0,
        };
        let stack = &self.stack;
        let left = self.pages.iter().filter(|page| !page.key.is_on(stack));
        let mut excess = left.count().saturating_sub(kept);
        self.pages
            .extract_if(.., |page| {
                let is_released = excess > 0 && !page.key.is_on(stack);
                excess -= usize::from(is_released);
                is_released
            })
            .collect()
    }
}

impl<R: PageIdentity> Shows<R> for RefCell<Seen<R>> {
    fn leaving(&self, now: &[R], next: &[R]) -> Vec<OwnerId> {
        let seen = self.borrow();
        let mut leaving: Vec<(usize, OwnerId)> = seen
            .pages
            .iter()
            .filter(|page| !page.key.is_on(next))
            .filter_map(|page| Some((page.key.entry_in(now)?, page.built.owner)))
            .collect();
        leaving.sort_unstable_by_key(|(entry, _)| std::cmp::Reverse(*entry));
        leaving.into_iter().map(|(_, owner)| owner).collect()
    }
}

/// A page of the stack, as the unsaved work on it is held.
struct PagePlace<R: PageIdentity> {
    nav: Navigator<R>,
    key: PageKey<R>,
    seen: Weak<RefCell<Seen<R>>>,
}

impl<R: PageIdentity> HoldPlace for PagePlace<R> {
    fn stands(&self) -> bool {
        self.nav.with_stack(|stack| self.key.is_on(stack))
    }

    fn covered_by(&self) -> Vec<OwnerId> {
        let stack = self.nav.peek_stack(<[R]>::to_vec);
        let entry = self.key.entry_in(&stack);
        entry
            .zip(self.seen.upgrade())
            .map_or_else(Vec::new, |(entry, seen)| {
                seen.leaving(&stack, &stack[..=entry])
            })
    }

    fn show(&self) -> bool {
        let entry = self.nav.peek_stack(|stack| self.key.entry_in(stack));
        entry.is_some_and(|entry| self.nav.uncover(entry))
    }
}

/// What a [`nav_host`] is handed.
#[derive(Props)]
pub struct NavHostProps<R: PageIdentity> {
    /// The stack whose top the host shows. Navigating is done on it, from anywhere that holds a copy.
    pub navigator: Navigator<R>,
    /// What a page holds, built from its [`PageEntry`] on its first visit, and again only as [`policy`](Self::policy) says: a route that changes its parameters alone stays on the page it is. Every page fills the host.
    #[props(default)]
    pub page: Template<PageEntry<R>>,
    /// What stands in the place of a page while the guard of [`navigator`](Self::navigator) answers [`Passage::Wait`](crate::Passage::Wait) for it, as while a session is being restored. Built each time a page waits, and nothing by default.
    #[props(default)]
    pub waiting: Children,
    /// How the incoming page arrives when the page on top of the stack changes. [`NavTransition::None`] by default.
    #[props(default)]
    pub transition: NavTransition,
    /// How long a built page is kept: one per page, the ten left last once they are off the stack ([`PagePolicy::KeepAlive`], the default) or as many as it says, or as long as its entries are on the stack, released as the last is popped ([`PagePolicy::Transient`]).
    #[props(default)]
    pub policy: PagePolicy,
    /// Runs when the page on screen changes, however the stack was moved: what closes a drawer once a destination in it is chosen.
    #[props(some, default)]
    pub on_navigate: Option<Handler>,
}

/// Shows the top of a [`Navigator`]'s stack as a page.
///
/// Pages are built lazily on first visit, and kept as [`policy`](NavHostProps::policy) says. All built pages live in one container; only the active one is displayed, so the rest take no space, and a page left and come back to is as it was left.
pub fn nav_host<R: PageIdentity>(
    props: NavHostProps<R>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let NavHostProps {
        navigator,
        page,
        waiting,
        transition,
        policy,
        on_navigate,
    } = props;
    let host = NavHost::new(
        navigator,
        move |entry| filled(page.build(entry)?),
        move || filled(waiting.build()?),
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
        .grow(1.0)
        .min_height(0.0)
        .width(SizeDimension::Percent(1.0))
}

/// The host [`nav_host`] builds: the stack's pages, and the reconcile that keeps the one on screen the one the stack names.
///
/// What happens to a page once built is the host's [`PagePolicy`]. A navigation change is reconciled against the navigator whenever the host is asked for either half of itself — an event or a view — and drives the optional [`NavTransition`] on the incoming page. See `Seen` for why one of those was not enough.
pub(crate) struct NavHost<R: PageIdentity> {
    nav: Navigator<R>,
    factory: Box<PageFactory<R>>,
    waiting: Box<WaitingFactory>,
    content_area: NodeId,
    seen: Rc<RefCell<Seen<R>>>,
    entrance: Entrance,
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

impl<R: PageIdentity> NavHost<R> {
    /// Starts a host over `nav`, building its current page at once, so a factory error surfaces here rather than on the first navigation.
    pub(crate) fn new(
        nav: Navigator<R>,
        factory: impl Fn(PageEntry<R>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        waiting: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        policy: PagePolicy,
    ) -> Result<Self, LayoutError> {
        let content_area = new_container(filling(), &[])?;
        let stack = nav.peek_stack(<[R]>::to_vec);
        let key = PageKey::of_top(&stack, policy);
        let standing = telar::untrack(|| nav.standing(key.route()));
        let host = Self {
            nav,
            factory: Box::new(factory),
            waiting: Box::new(waiting),
            content_area,
            seen: Rc::new(RefCell::new(Seen {
                pages: Vec::new(),
                stack,
                current_key: key.clone(),
                waiting: None,
                waits: standing == Standing::Waiting,
                is_unsettled: standing == Standing::Refused,
            })),
            entrance: Entrance::new(NavTransition::None, None),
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
        let shows: Rc<dyn Shows<R>> = host.seen.clone();
        nav.shown_by(Rc::downgrade(&shows));
        let built = match standing {
            Standing::Open => host.ensure_built(key),
            Standing::Waiting => host.ensure_waiting(),
            Standing::Refused => Ok(false),
        };
        if let Err(error) = built {
            remove_node(host.content_area);
            return Err(error);
        }
        host.refresh_display();
        Ok(host)
    }

    /// Sets the animation played on the incoming page when navigation changes the page on screen.
    pub(crate) fn with_transition(mut self, transition: NavTransition) -> Self {
        self.entrance = Entrance::new(transition, self.owner);
        self
    }

    /// Sets what runs when the page on screen changes. A tab's host has none: its [`TabHost`](crate::tabs::TabHost) says so for every tab.
    pub(crate) fn on_navigate(mut self, on_navigate: Option<Handler>) -> Self {
        self.on_navigate = on_navigate;
        self
    }

    /// The page filed under `key`, or nothing when it has not been built.
    ///
    /// Handed back as its own handle rather than an index into [`Seen::pages`], because what the caller does with it is call into it — and a page's own handler may navigate, which comes straight back here.
    fn page_at(&self, key: &PageKey<R>) -> Option<Rc<RefCell<Box<dyn LayoutItem>>>> {
        let seen = self.seen.borrow();
        let found = seen.pages.iter().find(|p| p.key.is_same(key))?;
        Some(found.built.item.clone())
    }

    /// Builds and caches the page for `key` if it isn't already, appending its node to the container, and reports whether it had to.
    fn ensure_built(&self, key: PageKey<R>) -> Result<bool, LayoutError> {
        if self.page_at(&key).is_some() {
            return Ok(false);
        }
        let place = PagePlace {
            nav: self.nav,
            key: key.clone(),
            seen: Rc::downgrade(&self.seen),
        };
        let built = Built::under(self.owner, || {
            place_holds(place);
            (self.factory)(PageEntry::new(self.nav, key.clone()))
        })?;
        let owner = built.owner;
        let route = key.route().clone();
        self.seen.borrow_mut().pages.push(BuiltPage { key, built });
        self.place_built()?;
        self.release_once_refused(owner, route);
        Ok(true)
    }

    /// Builds what stands in for a page that waits if it isn't already, and reports whether it had to.
    fn ensure_waiting(&self) -> Result<bool, LayoutError> {
        if self.seen.borrow().waiting.is_some() {
            return Ok(false);
        }
        let built = Built::under(self.owner, || (self.waiting)())?;
        self.seen.borrow_mut().waiting = Some(built);
        self.place_built()?;
        Ok(true)
    }

    fn place_built(&self) -> Result<(), LayoutError> {
        let nodes = self.seen.borrow().nodes();
        set_children(self.content_area, &nodes)
    }

    /// Releases the page `owner` holds as soon as the guard stops allowing `route`, on screen, beneath another or kept off the stack.
    fn release_once_refused(&self, owner: OwnerId, route: R) {
        let (nav, content_area, seen) = (self.nav, self.content_area, self.seen.clone());
        with_owner(Some(owner), || {
            effect(move || {
                if nav.standing(&route) == Standing::Open {
                    return;
                }
                let refused = {
                    let mut seen = seen.borrow_mut();
                    let at = seen.pages.iter().position(|page| page.built.owner == owner);
                    let Some(at) = at else {
                        return;
                    };
                    seen.is_unsettled = true;
                    seen.pages.remove(at)
                };
                let nodes = seen.borrow().nodes();
                set_children(content_area, &nodes).ok();
                refused.built.release();
            });
        });
    }

    fn refresh_display(&self) {
        let seen = self.seen.borrow();
        for page in &seen.pages {
            let is_shown = seen.waiting.is_none() && page.key.is_same(&seen.current_key);
            set_display(page.built.node, is_shown);
        }
    }

    /// Makes the page on top of `stack`, filed under `key`, the displayed one, or what stands in for it while it `waits`: build it if needed, toggle visibility, mark the container dirty (the runner's `relayout_if_dirty` re-lays the host-owned root — never `compute_layout` here), and, when the page is another one, start the entrance animation and say so.
    ///
    /// Reports whether another page was built and shown. A build error is logged and leaves the previous page on screen until the stack moves again.
    fn apply(&self, key: PageKey<R>, stack: Vec<R>, waits: bool) -> bool {
        let built = match waits {
            true => self.ensure_waiting(),
            false => self.ensure_built(key.clone()),
        };
        let is_new = match built {
            Ok(is_new) => is_new,
            Err(error) => {
                tracing::error!(route = ?key.route(), "the page could not be built, so the previous page stays: {error}");
                self.seen.borrow_mut().stack = stack;
                return false;
            }
        };
        let (forward, is_another, waited) = {
            let mut seen = self.seen.borrow_mut();
            let forward = stack.len() >= seen.stack.len();
            let is_another = !key.is_same(&seen.current_key);
            seen.stack = stack;
            seen.show(key);
            let waited = if waits { None } else { seen.waiting.take() };
            (forward, is_another, waited)
        };
        if is_another || is_new || waited.is_some() {
            if let Some(waited) = waited {
                self.place_built().ok();
                waited.release();
            }
            self.refresh_display();
            mark_dirty(self.content_area).ok();
        }
        if !is_another {
            self.prune();
            return false;
        }

        self.entrance.play(forward);

        self.prune();
        if let Some(on_navigate) = &self.on_navigate {
            on_navigate.run();
        }
        true
    }

    /// Releases every page the policy keeps no longer, of those popped past, replaced, or reset away.
    ///
    /// Mirrors `ReactiveList`'s unmount order: detach the survivors first so a disposed node is out of the tree before it is freed, then free it, then let the page drop. That last drop is the point of the whole policy — it releases the page's widgets, and with them their signals and effects.
    fn prune(&self) {
        let mut seen = self.seen.borrow_mut();
        let released = seen.take_released(self.policy);
        if released.is_empty() {
            return;
        }
        drop(seen);
        self.place_built().ok();
        for page in released {
            page.built.release();
        }
    }

    /// Reconciles the displayed page against the navigator's stack, building and animating in the new page when the top shows another one, and what stands in for it while the guard has not answered. A move inside the page on screen settles nothing on it.
    ///
    /// Both halves of [`Component`] call this — [`on_event`](Component::on_event) for a press dispatched through the tree, [`view`](Component::view) for every other way the navigator can move, an overlay's own handler among them (see `Seen`).
    ///
    /// Reports whether it actually navigated. Takes `&self` so a view can settle before it renders, this host's own and a [`TabHost`](crate::tabs::TabHost)'s around it.
    pub(crate) fn sync(&self) -> bool {
        let standing = self.nav.standing(&self.nav.current());
        // The stack is about to move off this page, which is then what there is to settle.
        if standing == Standing::Refused {
            return false;
        }
        let waits = standing == Standing::Waiting;
        let unsettled = self.nav.with_stack(|stack| {
            let mut seen = self.seen.borrow_mut();
            let was_unsettled = std::mem::take(&mut seen.is_unsettled);
            let waited = std::mem::replace(&mut seen.waits, waits);
            (was_unsettled || waited != waits || stack != seen.stack).then(|| stack.to_vec())
        });
        let Some(stack) = unsettled else {
            return false;
        };
        let key = PageKey::of_top(&stack, self.policy);
        self.apply(key, stack, waits)
    }

    fn current_page(&self) -> Option<Rc<RefCell<Box<dyn LayoutItem>>>> {
        let seen = self.seen.borrow();
        if let Some(waiting) = &seen.waiting {
            return Some(waiting.item.clone());
        }
        let key = seen.current_key.clone();
        drop(seen);
        self.page_at(&key)
    }

    /// The route the page on screen was built from.
    #[cfg(test)]
    pub(crate) fn current(&self) -> R {
        self.seen.borrow().current_key.route().clone()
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

    fn width(&self) -> f32 {
        use_absolute_rect(self.content_area).map_or(0.0, |rect| rect.width)
    }
}

impl<R: PageIdentity> Component for NavHost<R> {
    fn view(&self) -> RenderNode {
        // Reconciled here as well as in `on_event`, and this is the half that catches everything else. Subscribing to the navigator makes this run again on every navigation, and settling first is what makes the page it renders the one the navigator names.
        self.sync();
        let Some(page) = self.current_page() else {
            return RenderNode::Empty;
        };
        let page_view = page.borrow().view();
        self.entrance.wrap(page_view, || self.width())
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.dispatch(event)
    }
}

impl<R: PageIdentity> LayoutItem for NavHost<R> {
    fn layout_node(&self) -> NodeId {
        self.content_area
    }
}

impl<R: PageIdentity> Drop for NavHost<R> {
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

#[cfg(test)]
#[path = "host.pages.test.rs"]
mod pages_tests;
