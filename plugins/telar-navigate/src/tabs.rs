//! Tabs: one route stack per tab, and the host that shows whichever tab is active.

use std::cell::{Cell, RefCell};
use std::fmt::Debug;
use std::rc::Rc;

use telar::panels::{Kept, Log};
use telar::{
    Children, Component, Event, EventResult, Handler, HoldPlace, LayoutError, LayoutItem, NodeId,
    OwnerId, Props, RenderNode, RwSignal, Template, batch, box_item, dispose_owner, mark_dirty,
    new_container, owner_scope, place_holds, remove_node, set_children, set_display, signal,
    use_absolute_rect, with_owner,
};

use crate::Route;
use crate::around::{Around, Frame, Sections, Unsectioned};
use crate::follow::{Stacks, follow};
use crate::host::{HostSettings, NavHost, filled, filling};
use crate::moves::Cause;
use crate::navigator::Navigator;
use crate::page::{PageEntry, PageIdentity, PagePolicy};
use crate::panel::{Switches, TabsPanel};
use crate::transition::{Entrance, NavTransition};

/// Builds a page inside a given tab. The tab is passed alongside it so an app whose route type is shared between tabs can still tell them apart; an app whose routes already name their tab can ignore it.
type TabPageFactory<T, R> = dyn Fn(&T, PageEntry<R>) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// Builds what a tab shows around its pages, handed the tab and the pages to place.
type TabFrame<T> = dyn Fn(&T, Children) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// Builds what a tab shows while its page waits on the guard.
type TabWaiting<T> = dyn Fn(&T) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// What a [`tab_host`] is handed.
#[derive(Props)]
pub struct TabHostProps<
    T: Clone + Debug + Eq + 'static,
    R: PageIdentity,
    S: Clone + Debug + PartialEq + 'static = Unsectioned,
> {
    /// The tabs, their stacks and which one is active. Selecting a tab or navigating inside one is done on it, from anywhere that holds a copy.
    pub stacks: TabStacks<T, R>,
    /// What a page holds, built from its tab and its [`PageEntry`] on its first visit, and again only as [`policy`](Self::policy) says: a route that changes its parameters alone stays on the page it is. Every page fills its tab.
    #[props(default)]
    pub page: Template<(T, PageEntry<R>)>,
    /// What stands in the place of a tab's page while the guard of its stack answers [`Passage::Wait`](crate::Passage::Wait) for it, handed the tab. Built each time a page waits, and nothing by default.
    #[props(default)]
    pub waiting: Template<T>,
    /// What a tab shows around its pages, built once on the tab's first visit with the tab and its pages, which it places with `children pages`: UI of the app's own that lives as long as the tab, such as an explorer beside its stack, kept as the reader navigates inside the tab and while another tab is on screen. Placed again, as a frame that rearranges itself across a breakpoint places them, the pages move to the newest placement still standing, every page, scroll and field as it was. Not handed (the default), every tab shows its pages alone.
    #[props(default)]
    pub frame: Template<(T, Children)>,
    /// The sections the page of a route sits in inside its tab, outermost first: see [`NavHostProps::sections`](crate::NavHostProps::sections). Each tab has its own, inside its [`frame`](Self::frame).
    #[props(some, default, retypes)]
    pub sections: Option<Handler<fn(R) -> Vec<S>>>,
    /// What a section shows around its pages, handed the section and what goes inside it, which it places with `children pages`: see [`NavHostProps::section`](crate::NavHostProps::section).
    #[props(default)]
    pub section: Template<(S, Children)>,
    /// How the incoming page arrives when navigation moves inside a tab. [`NavTransition::None`] by default.
    #[props(default)]
    pub transition: NavTransition,
    /// How the incoming tab arrives when a different one is selected. [`NavTransition::None`] by default, which is what a tab bar does: selecting a tab swaps context rather than traveling somewhere, and animating it makes a fast switcher feel sluggish. Worth turning on for a rail that reads more like a table of contents than a tab bar.
    #[props(default)]
    pub tab_transition: NavTransition,
    /// How long a built page is kept inside every tab: see [`PagePolicy`]. [`PagePolicy::Transient`] is the page stack's own semantics, and the sane choice here in a way it is not for one shared stack, since each tab's persistence comes from its stack staying alive rather than from pinning its pages. [`PagePolicy::KeepAlive`] by default.
    #[props(default)]
    pub policy: PagePolicy,
    /// Runs when the tab or the page on screen changes, however it was moved: what closes a drawer once a destination in it is chosen.
    #[props(some, default)]
    pub on_navigate: Option<Handler>,
}

/// Shows the top of the active tab's stack, and keeps the other tabs alongside it.
///
/// A tab is built on its first visit, then collapsed out of layout while another tab is on screen. Nothing is torn down on a tab switch, so a tab that was three screens deep with a half-filled form is exactly that when you come back to it. A tab selected from outside the host, a rail or a screen reader activating a rail item, shows on the next frame.
pub fn tab_host<
    T: Clone + Debug + Eq + 'static,
    R: PageIdentity,
    S: Clone + Debug + PartialEq + 'static,
>(
    props: TabHostProps<T, R, S>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let TabHostProps {
        stacks,
        page,
        waiting,
        frame,
        sections,
        section,
        transition,
        tab_transition,
        policy,
        on_navigate,
    } = props;
    let frame: Option<Rc<TabFrame<T>>> = frame.is_handed().then(|| {
        Rc::new(move |tab: &T, pages: Children| filled(frame.build((tab.clone(), pages))?))
            as Rc<TabFrame<T>>
    });
    let host = TabHost::new(
        stacks,
        move |tab: &T, entry| filled(page.build((tab.clone(), entry))?),
        TabSettings {
            waiting: Rc::new(move |tab: &T| filled(waiting.build(tab.clone())?)),
            frame,
            sections: Sections::of_props(sections, section),
            transition,
            policy,
        },
    )?
    .with_tab_transition(tab_transition)
    .on_navigate(on_navigate);
    host.record_in(telar::panels::register(|| TabsPanel {
        stacks: host.stacks.clone(),
        shown: Rc::downgrade(&host.shown),
    }));
    Ok(box_item(host))
}

/// What every tab of a [`TabHost`] is built with, fixed when the host is.
pub(crate) struct TabSettings<T, R, S> {
    pub(crate) waiting: Rc<TabWaiting<T>>,
    pub(crate) frame: Option<Rc<TabFrame<T>>>,
    pub(crate) sections: Option<Sections<R, S>>,
    pub(crate) transition: NavTransition,
    pub(crate) policy: PagePolicy,
}

impl<T, R, S> Default for TabSettings<T, R, S> {
    fn default() -> Self {
        Self {
            waiting: Rc::new(|_| filled(Vec::new())),
            frame: None,
            sections: None,
            transition: NavTransition::None,
            policy: PagePolicy::default(),
        }
    }
}

/// One tab's navigation stack, plus the [`NavHost`] rendering it inside what the tab shows around it — minted on the tab's first visit, then kept for the life of the host. That is the whole point of nested stacks: a tab you leave is still standing where you left it, several screens deep, without any per-route keep-alive policy holding it up.
struct BuiltTab<T, R: PageIdentity, S: Clone + Debug + PartialEq + 'static> {
    tab: T,
    host: Rc<NavHost<R, S>>,
}

/// A tab, as the unsaved work in it is held: another one on screen covers it and takes nothing away.
struct TabPlace<T: Clone + Eq + 'static, R: Clone + 'static> {
    stacks: TabStacks<T, R>,
    tab: T,
}

impl<T: Clone + Eq + 'static, R: Clone + 'static> HoldPlace for TabPlace<T, R> {
    fn show(&self) -> bool {
        let is_away = self.stacks.peek_active() != self.tab;
        if is_away {
            self.stacks.switch_to(self.tab.clone());
        }
        is_away
    }
}

/// A fresh owner beneath `parent`, or beneath the one running now for `None`.
fn mint_owner(parent: Option<OwnerId>) -> OwnerId {
    with_owner(parent, || owner_scope().id())
}

/// One navigation stack per tab, and which tab is active — the state half of [`tab_host`], and the handle the app's tab bar or rail drives.
///
/// A single [`Navigator`] is a browser: one shared history that every destination pushes onto. This is the model native tab bars use instead, each tab holding a navigation stack of its own, where switching tabs is not a navigation at all: it swaps which stack you are looking at, and each tab keeps its own depth and its own history.
///
/// Cheap to clone (the active-tab signal and the stack table are refcounted), so the rail that selects tabs, the back control, and the pages that push all hold their own handle.
pub struct TabStacks<T: Clone + Eq + 'static, R: Clone + 'static> {
    active: RwSignal<T>,
    navs: Rc<Vec<(T, Navigator<R>)>>,
    /// Tabs visited before the active one, oldest first — `None` when tab history is off (the default). A signal rather than a plain cell so a Back control's enabled state tracks it without extra wiring.
    history: RwSignal<Option<Vec<T>>>,
    /// Whether the active tab was gone back to, until what follows the address has told the platform.
    went_back: Rc<Cell<bool>>,
}

impl<T: Clone + Eq + 'static, R: Clone + 'static> Clone for TabStacks<T, R> {
    fn clone(&self) -> Self {
        Self {
            active: self.active,
            navs: self.navs.clone(),
            history: self.history,
            went_back: self.went_back.clone(),
        }
    }
}

/// How many previous tabs a history keeps. Deep enough that a reading session never notices the bound, small enough that it cannot grow without limit over hours of use.
const TAB_HISTORY_LIMIT: usize = 32;

impl<T: Clone + Eq + 'static, R: Clone + 'static> TabStacks<T, R> {
    /// Mints one stack per entry of `tabs`, in that order, with `active` naming the one on screen.
    ///
    /// `navigator_for` builds each tab's stack: `Navigator::new(root)` for a plain one, or `Navigator::kept(key, root)`, with a key of the tab's own, to keep that tab's history across a hot reload. Minting every stack up front is cheap — a stack is one signal holding a `Vec<R>`; it is the *pages* that are deferred, and [`tab_host`] still builds those on a tab's first visit.
    ///
    /// `active` is clamped into the set, so a tab restored from a hot snapshot (or a deep link) that no longer exists falls back to the first tab rather than leaving the host with no stack to show. An empty `tabs` is read as "just the active one", which keeps the never-empty invariant without a fallible constructor.
    pub fn new(
        active: RwSignal<T>,
        tabs: &[T],
        navigator_for: impl Fn(&T) -> Navigator<R>,
    ) -> Self {
        let owned: Vec<T> = if tabs.is_empty() {
            vec![active.peek()]
        } else {
            tabs.to_vec()
        };
        if !owned.iter().any(|t| *t == active.peek()) {
            active.set(owned[0].clone());
        }
        let navs = owned
            .into_iter()
            .map(|tab| {
                let nav = navigator_for(&tab);
                (tab, nav)
            })
            .collect();
        Self {
            active,
            navs: Rc::new(navs),
            history: signal(None),
            went_back: Rc::default(),
        }
    }

    /// Lets [`back`](Self::back) leave the active tab: once its stack is at its root, the next Back returns to the tab you were on before, and so on until there is nothing left to go back to.
    ///
    /// Off by default, which is iOS tab-bar semantics — tabs are parallel contexts and Back never crosses them. Turn it on for Android (where the platform back button is expected to walk back through tabs, and only then leave the app) and for any rail that reads as a table of contents rather than a tab bar, where "go back to what I was just reading" is what a user means by Back.
    ///
    /// The back of a browser crosses tabs either way, since each one selected is an entry of its history (see [`follow_location`](Self::follow_location)).
    pub fn with_tab_history(self) -> Self {
        self.history.set(Some(Vec::new()));
        self
    }

    /// Records `leaving` as the tab to come back to. Consecutive duplicates are impossible (a switch is only recorded when the tab actually changes), and the history is capped so a long session cannot grow it without bound.
    fn remember(&self, leaving: T) {
        if self.history.peek_with(Option::is_none) {
            return;
        }
        self.history.update(|history| {
            let visited = history.get_or_insert_default();
            visited.push(leaving);
            if visited.len() > TAB_HISTORY_LIMIT {
                visited.remove(0);
            }
        });
    }

    /// Where the tab to go back to stands in the history, and which it is: the last that is not the one on screen, which an address may have come back to by itself.
    fn previous(history: &Option<Vec<T>>, active: &T) -> Option<(usize, T)> {
        let visited = history.as_ref()?;
        let at = visited.iter().rposition(|tab| tab != active)?;
        Some((at, visited[at].clone()))
    }

    /// Returns to the previously visited tab, if tab history is on and holds one. The tab being left is *not* recorded, or Back would bounce between two tabs forever instead of walking out.
    fn pop_tab_history(&self) -> bool {
        let active = self.active.peek();
        // Read under its own borrow: `update` re-enters the signal, and writing `active` below flushes effects.
        let Some((at, previous)) = self.history.peek_with(|h| Self::previous(h, &active)) else {
            return false;
        };
        self.forget_from(at);
        self.went_back.set(true);
        self.active.set(previous);
        true
    }

    fn forget_from(&self, at: usize) {
        self.history.update(|history| {
            if let Some(visited) = history {
                visited.truncate(at);
            }
        });
    }

    /// Puts `tab` on screen as a visit to it, to come back from.
    pub(crate) fn switch_to(&self, tab: T) {
        let leaving = self.active.peek();
        if leaving != tab {
            self.went_back.set(false);
            self.remember(leaving);
            self.active.set(tab);
        }
    }

    /// Reactive read of the active tab — what a rail item reads to highlight itself.
    pub fn active(&self) -> T {
        self.active.get()
    }

    /// Non-subscribing read of the active tab, for use inside an event handler.
    pub fn peek_active(&self) -> T {
        self.active.peek()
    }

    /// The backing signal, so an app can make the active tab hot-preserved state (`hot_signal`) or drive it from somewhere else entirely.
    pub fn active_signal(&self) -> RwSignal<T> {
        self.active
    }

    /// Every tab, in the order they were declared.
    pub fn tabs(&self) -> impl Iterator<Item = &T> {
        self.navs.iter().map(|(tab, _)| tab)
    }

    /// The stack belonging to `tab`, or `None` when it names no declared tab.
    pub fn navigator_for(&self, tab: &T) -> Option<Navigator<R>> {
        self.navs
            .iter()
            .find(|(t, _)| t == tab)
            .map(|(_, nav)| *nav)
    }

    /// The active tab's stack — what a control inside a page pushes onto.
    pub fn navigator(&self) -> Navigator<R> {
        let active = self.active.peek();
        self.navigator_for(&active)
            .unwrap_or_else(|| self.navs[0].1)
    }

    /// Pushes a screen onto the active tab's stack.
    pub fn push(&self, route: R) {
        self.navigator().push(route);
    }

    /// One "back" as the user means it: asks the frontmost dialog to close if one is open, else pops the active tab's stack, else — only with [`with_tab_history`](Self::with_tab_history) — returns to the previous tab. Reports whether anything happened, so a hardware back gesture can fall through to the OS when it did not.
    ///
    /// Without tab history, Back stays strictly *within* a tab, which is the difference between a tab bar and browser history.
    pub fn back(&self) -> bool {
        if telar::dismiss_top(telar::CloseCause::Back) {
            return true;
        }
        self.step_back(Cause::App)
    }

    /// [`back`](Self::back) with no regard for what is open over the pages.
    pub(crate) fn step_back(&self, cause: Cause) -> bool {
        self.navigator().pop_as(cause) || self.pop_tab_history()
    }

    /// Reactive read of whether [`back`](Self::back) would move the user: a screen to pop in the active tab, or — with tab history on — a tab to return to. Does *not* count an open dialog; read `use_dismiss_depth` alongside this for a control that lights up for that too.
    pub fn can_pop(&self) -> bool {
        // Subscribe to the tab as well: switching tabs changes which stack this answer comes from.
        let active = self.active.get();
        let in_tab = self.navigator_for(&active).is_some_and(|nav| nav.can_pop());
        in_tab
            || self
                .history
                .with(|history| Self::previous(history, &active).is_some())
    }

    /// Reactive read of the active tab's stack depth (`1` at its root).
    pub fn depth(&self) -> usize {
        let active = self.active.get();
        self.navigator_for(&active).map_or(1, |nav| nav.depth())
    }
}

impl<T: Clone + Eq + 'static, R: PageIdentity> TabStacks<T, R> {
    /// Selects `tab`, or — when it is already the active one — goes to the root its navigator was made with.
    ///
    /// That second behavior is the platform convention (tapping the tab you are already on returns you to the top of it), and it is what makes a tab bar item never inert: pressing it from three screens deep inside that tab takes you home rather than doing nothing.
    pub fn select(&self, tab: T) {
        if self.active.peek() != tab {
            self.switch_to(tab);
        } else if let Some(nav) = self.navigator_for(&tab) {
            nav.go_to_root();
        }
    }
}

impl<T: Clone + Eq + 'static, R: PageIdentity + Route> TabStacks<T, R> {
    /// Makes the active tab's stack the app's address, as [`Navigator::follow_location`] does for an app with one, with `tab_of` saying which tab a page belongs to, or `None` for one any tab can open.
    ///
    /// ```ignore
    /// let stacks = TabStacks::new(signal(Tab::Home), &Tab::ALL, |tab| Navigator::new(tab.root()))
    ///     .follow_location(|page| page.tab());
    /// ```
    ///
    /// The address the app is opened at, a link followed and a back or forward of the browser each go to the tab of the page they name, and to the active one for a page of none. That tab then holds the pages the address has of it, on top of its root, which is there to go back to however deep the address is. The other tabs stay as they were.
    ///
    /// Selecting a tab adds an entry for each page it is deep, so the browser's back returns to the tab left. Whether the app's own [`back`](Self::back) does is [`with_tab_history`](Self::with_tab_history)'s to say. A link to the root of a tab goes to the top of it, whatever it had open.
    pub fn follow_location(self, tab_of: impl Fn(&R) -> Option<T> + 'static) -> Self {
        follow(TabsByAddress {
            stacks: self.clone(),
            tab_of: Rc::new(tab_of),
        });
        self
    }
}

/// The tabs of an app whose address says which of them is on screen.
struct TabsByAddress<T: Clone + Eq + 'static, R: Clone + 'static> {
    stacks: TabStacks<T, R>,
    tab_of: Rc<dyn Fn(&R) -> Option<T>>,
}

impl<T: Clone + Eq + 'static, R: Clone + 'static> Clone for TabsByAddress<T, R> {
    fn clone(&self) -> Self {
        Self {
            stacks: self.stacks.clone(),
            tab_of: self.tab_of.clone(),
        }
    }
}

impl<T: Clone + Eq + 'static, R: PageIdentity + Route> TabsByAddress<T, R> {
    /// The tab `route` belongs to, if it is one there is.
    fn tab_of(&self, route: &R) -> Option<T> {
        (self.tab_of)(route).filter(|tab| self.stacks.navigator_for(tab).is_some())
    }

    /// Opens `route` in its tab, by `open` unless it is the root of that tab, and puts the tab on screen.
    fn open(&self, route: R, open: impl Fn(Navigator<R>, R)) {
        let tab = self
            .tab_of(&route)
            .unwrap_or_else(|| self.stacks.peek_active());
        let nav = self.navigator(&tab);
        let address = route.to_location();
        let is_root = address == nav.root().to_location();
        batch(|| {
            if !is_root {
                open(nav, route);
            } else if !nav.is_showing(&[address]) {
                nav.reset_as(Cause::Link, route);
            }
            self.stacks.switch_to(tab);
        });
    }
}

impl<T: Clone + Eq + 'static, R: PageIdentity + Route> Stacks for TabsByAddress<T, R> {
    type Route = R;
    type Key = T;

    fn on_screen(&self) -> T {
        self.stacks.active()
    }

    fn navigator(&self, tab: &T) -> Navigator<R> {
        self.stacks
            .navigator_for(tab)
            .unwrap_or_else(|| self.stacks.navigator())
    }

    fn place(&self, mut routes: Vec<R>) -> (T, Vec<R>) {
        let tab = routes
            .iter()
            .rev()
            .find_map(|route| self.tab_of(route))
            .unwrap_or_else(|| self.stacks.peek_active());
        let is_elsewhere = |route: &R| self.tab_of(route).is_some_and(|other| other != tab);
        let start = routes.iter().rposition(is_elsewhere).map_or(0, |at| at + 1);
        let mut stack = routes.split_off(start);
        let root = self.navigator(&tab).root();
        if !stack[0].is_same_page(&root) {
            stack.insert(0, root);
        }
        (tab, stack)
    }

    fn bring(&self, tab: &T) {
        let stacks = &self.stacks;
        let leaving = stacks.peek_active();
        if leaving == *tab {
            return;
        }
        stacks.went_back.set(false);
        let previous = |history: &Option<Vec<T>>| TabStacks::<T, R>::previous(history, &leaving);
        match stacks.history.peek_with(previous) {
            Some((at, previous)) if previous == *tab => stacks.forget_from(at),
            _ => stacks.remember(leaving),
        }
        stacks.active.set(tab.clone());
    }

    fn take_went_back(&self) -> bool {
        self.stacks.went_back.take()
    }

    fn push(&self, route: R) {
        self.open(route, |nav, route| nav.visit(Cause::Link, route));
    }

    fn replace(&self, route: R) {
        let is_here = self
            .tab_of(&route)
            .is_none_or(|tab| tab == self.stacks.peek_active());
        self.open(route, |nav, route| match is_here {
            true => nav.replace_as(Cause::Link, route),
            false => nav.visit(Cause::Link, route),
        });
    }

    fn prepare(&self, route: R) {
        let tab = self.tab_of(&route);
        let tab = tab.unwrap_or_else(|| self.stacks.peek_active());
        self.navigator(&tab).prepare(route);
    }

    fn back(&self) -> bool {
        self.stacks.step_back(Cause::App)
    }

    fn can_back(&self) -> bool {
        self.stacks.can_pop()
    }
}

/// The host [`tab_host`] builds: one [`NavHost`] per tab, and the reconcile that keeps the tab on screen the active one.
///
/// A switch is reconciled whenever the host is asked for either half of itself, an event or a view, as [`NavHost`] reconciles a navigation: a tab selected from outside this host's subtree — a shell rail, or a screen reader activating a rail item, which sends no event at all — shows on the next frame.
pub(crate) struct TabHost<
    T: Clone + Debug + Eq + 'static,
    R: PageIdentity,
    S: Clone + Debug + PartialEq + 'static = Unsectioned,
> {
    stacks: TabStacks<T, R>,
    factory: Rc<TabPageFactory<T, R>>,
    settings: TabSettings<T, R, S>,
    /// Played on the tab just switched to, forward when it sits later in declaration order than the one it replaces, so a slide enters from the side the tab bar suggests.
    entrance: Entrance,
    on_navigate: Option<Handler>,
    content_area: NodeId,
    shown: Rc<RefCell<Shown<T, R, S>>>,
    /// Where the switches it settles are written down for the devtools.
    switches: Switches,
    /// The owner every tab is built under, minted here for the reason [`NavHost`] mints its own: a tab is built during a reconcile, and whatever happens to be running then is no owner for something that lives as long as this host.
    owner: Option<OwnerId>,
}

/// Everything a reconcile moves, behind one cell, so the view can settle before it renders. No borrow of it is held while a tab's host runs, since a page is the app's code and may select a tab.
pub(crate) struct Shown<T, R: PageIdentity, S: Clone + Debug + PartialEq + 'static> {
    tabs: Vec<BuiltTab<T, R, S>>,
    /// The tab currently displayed — the shadow reconciled against `stacks.active()`.
    current: T,
    /// The tab whose host failed to build, so the reconcile that follows every event does not retry it until the active tab changes.
    failed_tab: Option<T>,
}

impl<T: PartialEq, R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Shown<T, R, S> {
    /// `tab`'s host, once it has been built.
    pub(crate) fn host_of(&self, tab: &T) -> Option<Rc<NavHost<R, S>>> {
        let built = self.tabs.iter().find(|built| built.tab == *tab)?;
        Some(built.host.clone())
    }
}

impl<T: Clone + Debug + Eq + 'static, R: PageIdentity, S: Clone + Debug + PartialEq + 'static>
    TabHost<T, R, S>
{
    /// Starts a host over `stacks`, building the active tab's host at once, so a factory or frame error surfaces here rather than on the first tab switch.
    pub(crate) fn new(
        stacks: TabStacks<T, R>,
        factory: impl Fn(&T, PageEntry<R>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        settings: TabSettings<T, R, S>,
    ) -> Result<Self, LayoutError> {
        let content_area = new_container(filling(), &[])?;
        let current = stacks.peek_active();
        let host = Self {
            stacks,
            factory: Rc::new(factory),
            settings,
            entrance: Entrance::new(NavTransition::None, None),
            on_navigate: None,
            content_area,
            shown: Rc::new(RefCell::new(Shown {
                tabs: Vec::new(),
                current: current.clone(),
                failed_tab: None,
            })),
            switches: Switches::default(),
            owner: Some(mint_owner(None)),
        };
        if let Err(error) = host.ensure_built(&current) {
            remove_node(host.content_area);
            return Err(error);
        }
        host.refresh_display();
        Ok(host)
    }

    /// Sets the animation played on the incoming tab when a different one is selected.
    pub(crate) fn with_tab_transition(mut self, transition: NavTransition) -> Self {
        self.entrance = Entrance::new(transition, self.owner);
        self
    }

    /// Sets what runs when the tab or the page on screen changes.
    pub(crate) fn on_navigate(mut self, on_navigate: Option<Handler>) -> Self {
        self.on_navigate = on_navigate;
        self
    }

    /// `tab`'s host, handed out on its own so nothing of this host is borrowed while it runs.
    fn host_of(&self, tab: &T) -> Option<Rc<NavHost<R, S>>> {
        self.shown.borrow().host_of(tab)
    }

    /// Writes the switches it settles from now on in `log`, which is told once, and the moves of every tab, built or not.
    pub(crate) fn record_in(&self, log: Log) {
        self.switches.tell_in(log);
        for tab in self.stacks.tabs() {
            if let Some(nav) = self.stacks.navigator_for(tab) {
                nav.tell_moves_in(log, || Some(format!("{tab:?}")));
            }
        }
    }

    fn current_host(&self) -> Option<Rc<NavHost<R, S>>> {
        let current = self.shown.borrow().current.clone();
        self.host_of(&current)
    }

    /// Where a tab sits in declaration order — the tab bar's own left-to-right order, which is the only thing a directional switch animation can key off (tabs have no depth to compare).
    fn order_of(&self, tab: &T) -> usize {
        self.stacks.tabs().position(|t| t == tab).unwrap_or(0)
    }

    /// Builds `tab`'s host if this is its first visit, appending that to the container. Deferring this is what keeps an app with twenty tabs from constructing twenty screens at boot.
    fn ensure_built(&self, tab: &T) -> Result<(), LayoutError> {
        if self.host_of(tab).is_some() {
            return Ok(());
        }
        let Some(nav) = self.stacks.navigator_for(tab) else {
            return Err(LayoutError::Engine(
                "TabHost: the active tab names no declared stack".into(),
            ));
        };
        let owner = mint_owner(self.owner);
        let host = match with_owner(Some(owner), || self.build_tab(tab, nav)) {
            Ok(host) => host,
            Err(error) => {
                dispose_owner(owner);
                return Err(error);
            }
        };
        let nodes: Vec<NodeId> = {
            let mut shown = self.shown.borrow_mut();
            shown.tabs.push(BuiltTab {
                tab: tab.clone(),
                host: Rc::new(host),
            });
            shown
                .tabs
                .iter()
                .map(|built| built.host.layout_node())
                .collect()
        };
        set_children(self.content_area, &nodes)?;
        Ok(())
    }

    fn build_tab(&self, tab: &T, nav: Navigator<R>) -> Result<NavHost<R, S>, LayoutError> {
        place_holds(TabPlace {
            stacks: self.stacks.clone(),
            tab: tab.clone(),
        });
        let frame = self.settings.frame.clone().map(|frame| {
            let tab = tab.clone();
            Rc::new(move |pages| frame(&tab, pages)) as Rc<Frame>
        });
        let waiting = {
            let (waiting, tab) = (self.settings.waiting.clone(), tab.clone());
            Rc::new(move || waiting(&tab))
        };
        let (factory, tab) = (self.factory.clone(), tab.clone());
        NavHost::new(
            nav,
            move |entry| factory(&tab, entry),
            HostSettings {
                waiting,
                around: Around {
                    frame,
                    sections: self.settings.sections.clone(),
                },
                transition: self.settings.transition,
                policy: self.settings.policy,
                on_navigate: None,
            },
        )
    }

    fn refresh_display(&self) {
        let shown = self.shown.borrow();
        for built in &shown.tabs {
            set_display(built.host.layout_node(), built.tab == shown.current);
        }
    }

    /// Reconciles the displayed tab against the active one, and the displayed page against that tab's stack.
    ///
    /// [`on_event`](Component::on_event) and [`view`](Component::view) call this, and it says so through `on_navigate` when the displayed tab or page changed, which it also reports.
    pub(crate) fn sync(&self) -> bool {
        let active = self.stacks.peek_active();
        let switched = {
            let mut shown = self.shown.borrow_mut();
            let switched = active != shown.current;
            if !switched {
                shown.failed_tab = None;
            } else if shown.failed_tab.as_ref() == Some(&active) {
                return false;
            }
            switched
        };
        if switched {
            if let Err(error) = self.ensure_built(&active) {
                tracing::error!(tab = ?active, "the tab's host could not be built, so the previous tab stays: {error}");
                self.shown.borrow_mut().failed_tab = Some(active);
                return false;
            }
            let forward = {
                let shown = self.shown.borrow();
                self.order_of(&active) >= self.order_of(&shown.current)
            };
            let left = {
                let mut shown = self.shown.borrow_mut();
                shown.failed_tab = None;
                let left = Kept::new(|| shown.current.clone());
                shown.current = active.clone();
                left
            };
            self.switches.record(&left, &active);
            self.entrance.play(forward);
            self.refresh_display();
            mark_dirty(self.content_area).ok();
        }
        // A background tab's stack can move while it is off screen (a deep link, a guard redirect), so the incoming tab reconciles its own stack on the way in.
        let navigated = self.current_host().is_some_and(|host| host.sync());
        let moved = switched || navigated;
        if moved && let Some(on_navigate) = &self.on_navigate {
            on_navigate.run();
        }
        moved
    }

    /// The tab currently on screen.
    #[cfg(test)]
    pub(crate) fn current_tab(&self) -> T {
        self.shown.borrow().current.clone()
    }

    /// The route on top of the active tab's stack.
    #[cfg(test)]
    pub(crate) fn current_route(&self) -> Option<R> {
        self.current_host().map(|host| host.current())
    }
}

impl<T: Clone + Debug + Eq + 'static, R: PageIdentity, S: Clone + Debug + PartialEq + 'static>
    Component for TabHost<T, R, S>
{
    fn view(&self) -> RenderNode {
        // Subscribing to the active tab makes this run again on every switch, however it was made, and settling first is what makes the tab it renders the one that is active.
        let _subscribe = self.stacks.active();
        self.sync();
        let Some(host) = self.current_host() else {
            return RenderNode::Empty;
        };
        let tab_view = host.view();
        self.entrance.wrap(tab_view, || {
            use_absolute_rect(self.content_area).map_or(0.0, |rect| rect.width)
        })
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let handled = self
            .current_host()
            .map_or(EventResult::Ignored, |host| host.dispatch(event));
        self.sync();
        handled
    }
}

impl<T: Clone + Debug + Eq + 'static, R: PageIdentity, S: Clone + Debug + PartialEq + 'static>
    LayoutItem for TabHost<T, R, S>
{
    fn layout_node(&self) -> NodeId {
        self.content_area
    }
}

impl<T: Clone + Debug + Eq + 'static, R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Drop
    for TabHost<T, R, S>
{
    /// Releases the owner [`new`](Self::new) minted, and every tab built under it. A host built outside any scope is a root with no ancestor to be uprooted by, so nothing else would ever free it.
    fn drop(&mut self) {
        if let Some(owner) = self.owner {
            dispose_owner(owner);
        }
    }
}

#[cfg(test)]
#[path = "tabs.test.rs"]
mod tests;

#[cfg(test)]
#[path = "tabs.frames.test.rs"]
mod frames;

#[cfg(test)]
#[path = "tabs.location.test.rs"]
mod location_tests;
