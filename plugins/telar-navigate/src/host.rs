//! [`NavHost`]: the widget that renders whichever page a [`Navigator`](crate::Navigator) names, and keeps the pages behind it alive.

use std::cell::{Cell, RefCell};
use std::fmt::Debug;
use std::rc::{Rc, Weak};

use telar::{
    Children, Component, Container, Event, EventResult, Handler, HoldPlace, LayoutError,
    LayoutItem, LayoutStyle, Movable, NodeId, OwnerId, Props, RenderNode, RwSignal, SizeDimension,
    Template, box_item, dispose_owner, effect, holds_in_force, mark_dirty, new_container,
    owner_scope, owner_within, place_holds, remove_node, set_children, set_display, signal,
    use_absolute_rect, with_owner,
};

use crate::around::{Area, Around, Layer, Path, Sections, Unsectioned};
use crate::guard::Standing;
use crate::navigator::{Navigator, Shows};
use crate::page::{KeptPages, PageEntry, PageIdentity, PageKey, PagePolicy};
use crate::panel::{Holding, KeptPage, Made, StackPanel, Stage};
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

struct BuiltPage<R, S> {
    key: PageKey<R>,
    /// What it was built inside.
    path: Path<S>,
    built: Built,
}

/// A layer around some of the pages, built once for all of them.
struct BuiltLayer<S> {
    /// The layers it was built inside, and itself last.
    path: Path<S>,
    /// The box of its [`Area`], which holds the pages and the layers right inside it.
    area: NodeId,
    built: Built,
}

/// Everything a reconcile moves, behind one cell.
///
/// **A navigation is state, and state settles when the runtime flushes** — not when an event happens to walk past. The two are the same moment often enough to be mistaken for one, and were: the host reconciled in [`on_event`](Component::on_event) and nowhere else. What broke it is a press on an overlay. The loop offers a positioned event to the overlays first and, when one takes it, **skips the tree walk entirely** — that is the block that keeps a press on a panel off the pane behind it. A route changed from inside such a handler moved the navigator and reached no `on_event`, so the window went on drawing the page it was on, at full rate, until some later event did reach the tree: a menu row that navigates, and a screen that changes when the pointer next moves.
///
/// So the reconcile also happens where the subscription already was — [`view`](Component::view) reads the navigator, and now settles against it before it renders. `on_event` still settles first where it can, which is what keeps a press that *is* dispatched through the tree landing on the frame it was made in.
///
/// What that costs is interior mutability, and the borrows are why a page is its own cell: dispatching to one must not hold this open, or a handler that navigates re-enters it from the flush that follows.
struct Seen<R, S> {
    /// In the order they were last shown, the one on screen at the end.
    pages: Vec<BuiltPage<R, S>>,
    /// In the order they were built, so one comes after what it is inside.
    layers: Vec<BuiltLayer<S>>,
    /// The stack as the host last settled against it, which tells whether there is anything to settle.
    stack: Vec<R>,
    /// Key of the displayed page, which is not the top's when that one could not be built.
    current_key: PageKey<R>,
    /// The layers on screen, around the page or around what stands in for it.
    shown_in: Path<S>,
    /// What is shown in place of the current page while the guard has not answered for it.
    waiting: Option<Built>,
    /// Whether what is on screen was last settled for a page that waits.
    waits: bool,
    /// The guard released a page, or had not settled the stack yet, so the next reconcile has something to do though the stack is the same.
    is_unsettled: bool,
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq> Seen<R, S> {
    /// Makes the page filed under `key` the one on screen, and the last one shown.
    fn show(&mut self, key: PageKey<R>) {
        if let Some(at) = self.pages.iter().position(|page| page.key.is_same(&key)) {
            self.pages[at..].rotate_left(1);
        }
        self.current_key = key;
    }

    /// The nodes of what is right inside the area at `path`. What stands in for a page goes where `waiting_in` says.
    fn nodes_in(&self, path: &[Layer<S>], waiting_in: &[Layer<S>]) -> Vec<NodeId> {
        let pages = self.pages.iter().filter(|page| page.path == path);
        let layers = self.layers.iter().filter(|layer| {
            let outside = layer.path.split_last();
            outside.is_some_and(|(_, outside)| outside == path)
        });
        let waiting = self.waiting.iter().filter(|_| waiting_in == path);
        pages
            .map(|page| page.built.node)
            .chain(layers.map(|layer| layer.built.node))
            .chain(waiting.map(|waiting| waiting.node))
            .collect()
    }

    /// What the area at `path` shows: the next layer in, or the page there, or what stands in for it.
    fn shown_at(&self, path: &[Layer<S>]) -> Option<&Built> {
        let inside = self.shown_in.strip_prefix(path)?;
        if let Some((next, _)) = inside.split_first() {
            let is_next = |layer: &&BuiltLayer<S>| layer.path.split_last() == Some((next, path));
            return self.layers.iter().find(is_next).map(|layer| &layer.built);
        }
        self.waiting.as_ref().or_else(|| {
            let shown = |page: &&BuiltPage<R, S>| page.key.is_same(&self.current_key);
            self.pages.iter().find(shown).map(|page| &page.built)
        })
    }

    /// Takes out the pages `policy` keeps no longer: those off the stack, but for the ones it keeps of them, shown last.
    fn take_released(&mut self, policy: PagePolicy) -> Vec<BuiltPage<R, S>> {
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

    /// Takes out the layers around no page left, neither built nor among those of `stack`, the innermost first.
    fn take_emptied(&mut self, stack: &[Path<S>]) -> Vec<BuiltLayer<S>> {
        let pages = &self.pages;
        let is_empty = |layer: &mut BuiltLayer<S>| {
            let built = pages.iter().map(|page| &page.path);
            !built.chain(stack).any(|path| path.starts_with(&layer.path))
        };
        let mut emptied: Vec<BuiltLayer<S>> = self.layers.extract_if(.., is_empty).collect();
        emptied.reverse();
        emptied
    }
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Shows<R> for Pages<R, S> {
    fn leaving(&self, now: &[R], next: &[R]) -> Vec<OwnerId> {
        let seen = self.seen.borrow();
        let pages = seen
            .pages
            .iter()
            .filter(|page| !page.key.is_on(next))
            .filter_map(|page| Some((page.key.entry_in(now)?, page.built.owner)));
        let layers = seen
            .layers
            .iter()
            .rev()
            .filter(|layer| self.entry_within(&layer.path, next).is_none())
            .filter_map(|layer| Some((self.entry_within(&layer.path, now)?, layer.built.owner)));
        let mut leaving: Vec<(usize, OwnerId)> = pages.chain(layers).collect();
        leaving.sort_by_key(|(entry, _)| std::cmp::Reverse(*entry));
        leaving.into_iter().map(|(_, owner)| owner).collect()
    }
}

/// A page of the stack, or a section of it, as the unsaved work on it is held.
struct StackPlace<R: PageIdentity, F> {
    nav: Navigator<R>,
    shows: Weak<dyn Shows<R>>,
    /// The topmost entry of a stack that shows it.
    entry_in: F,
}

impl<R: PageIdentity, F: Fn(&[R]) -> Option<usize>> HoldPlace for StackPlace<R, F> {
    fn stands(&self) -> bool {
        self.nav
            .with_stack(|stack| (self.entry_in)(stack).is_some())
    }

    fn covered_by(&self) -> Vec<OwnerId> {
        let stack = self.nav.peek_stack(<[R]>::to_vec);
        let entry = (self.entry_in)(&stack);
        entry
            .zip(self.shows.upgrade())
            .map_or_else(Vec::new, |(entry, shows)| {
                shows.leaving(&stack, &stack[..=entry])
            })
    }

    fn show(&self) -> bool {
        let entry = self.nav.peek_stack(|stack| (self.entry_in)(stack));
        entry.is_some_and(|entry| self.nav.uncover(entry))
    }
}

/// What a [`nav_host`] is handed.
#[derive(Props)]
pub struct NavHostProps<R: PageIdentity, S: Clone + Debug + PartialEq + 'static = Unsectioned> {
    /// The stack whose top the host shows. Navigating is done on it, from anywhere that holds a copy.
    pub navigator: Navigator<R>,
    /// What a page holds, built from its [`PageEntry`] on its first visit, and again only as [`policy`](Self::policy) says: a route that changes its parameters alone stays on the page it is. Every page fills the host.
    #[props(default)]
    pub page: Template<PageEntry<R>>,
    /// The sections the page of a route sits in, outermost first, for an area of an application that has UI of its own around its pages, as a settings screen has a menu. What it answers depends on the page and not on its parameters: two routes that show one page sit in the same sections. The devtools call one what its `Debug` writes. None by default.
    #[props(some, default, retypes)]
    pub sections: Option<Handler<fn(R) -> Vec<S>>>,
    /// What a section shows around its pages, handed the section and what goes inside it, which it places with `children pages`: the next section in, or the page. It is built once, on the first visit to one of its pages, and lives while the stack or a page kept has one, so moving between them changes only what is inside. Not handed (the default), the pages are shown alone, whatever [`sections`](Self::sections) says.
    #[props(default)]
    pub section: Template<(S, Children)>,
    /// What stands in the place of a page while the guard of [`navigator`](Self::navigator) answers [`Passage::Wait`](crate::Passage::Wait) for it, as while a session is being restored. It is shown in no section, since the guard has not said yet that the person may see one. Built each time a page waits, and nothing by default.
    #[props(default)]
    pub waiting: Children,
    /// How the incoming page arrives when the page on top of the stack changes: with the outermost section it brings with it, so a move inside one does not animate it. [`NavTransition::None`] by default.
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
/// Pages are built lazily on first visit, and kept as [`policy`](NavHostProps::policy) says. All built pages live in the host, or in the section they sit in; only the active one is displayed, so the rest take no space, and a page left and come back to is as it was left.
pub fn nav_host<R: PageIdentity, S: Clone + Debug + PartialEq + 'static>(
    props: NavHostProps<R, S>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let NavHostProps {
        navigator,
        page,
        sections,
        section,
        waiting,
        transition,
        policy,
        on_navigate,
    } = props;
    let host = NavHost::new(
        navigator,
        move |entry| filled(page.build(entry)?),
        HostSettings {
            waiting: Rc::new(move || filled(waiting.build()?)),
            around: Around {
                frame: None,
                sections: Sections::of_props(sections, section),
            },
            transition,
            policy,
            on_navigate,
        },
    )?;
    let log = telar::panels::register(|| StackPanel {
        nav: navigator,
        pages: Rc::downgrade(&host.0),
    });
    navigator.tell_moves_in(log, || None);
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

/// What a [`NavHost`] is built with besides its pages.
pub(crate) struct HostSettings<R, S> {
    pub(crate) waiting: Rc<WaitingFactory>,
    pub(crate) around: Around<R, S>,
    pub(crate) transition: NavTransition,
    pub(crate) policy: PagePolicy,
    /// What runs when the page on screen changes. A tab's host has none: its [`TabHost`](crate::tabs::TabHost) says so for every tab.
    pub(crate) on_navigate: Option<Handler>,
}

impl<R, S> Default for HostSettings<R, S> {
    fn default() -> Self {
        Self {
            waiting: Rc::new(|| filled(Vec::new())),
            around: Around::default(),
            transition: NavTransition::None,
            policy: PagePolicy::default(),
            on_navigate: None,
        }
    }
}

/// The sections among `path`, outermost first, as the panel writes them.
fn sections_in<S: Debug>(path: &[Layer<S>]) -> String {
    let sections = path
        .iter()
        .filter(|layer| matches!(layer, Layer::Section(_)));
    sections.map(Layer::told).collect::<Vec<_>>().join(" / ")
}

/// The host [`nav_host`] builds: the stack's pages, and the reconcile that keeps the one on screen the one the stack names.
///
/// What happens to a page once built is the host's [`PagePolicy`]. A navigation change is reconciled against the navigator whenever the host is asked for either half of itself — an event or a view — and drives the optional [`NavTransition`] on the incoming page. See `Seen` for why one of those was not enough.
pub(crate) struct NavHost<R: PageIdentity, S: Clone + Debug + PartialEq + 'static = Unsectioned>(
    Rc<Pages<R, S>>,
);

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> NavHost<R, S> {
    /// Starts a host over `nav`, building its current page at once, so a factory error surfaces here rather than on the first navigation.
    pub(crate) fn new(
        nav: Navigator<R>,
        factory: impl Fn(PageEntry<R>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        settings: HostSettings<R, S>,
    ) -> Result<Self, LayoutError> {
        Pages::open(nav, Box::new(factory), settings).map(Self)
    }

    /// [`Pages::made_of`], for the panel of a [`TabHost`](crate::tabs::TabHost) around it.
    pub(crate) fn made_of(&self, stack: &[R]) -> Made {
        self.0.made_of(stack)
    }

    /// [`Pages::sync`], for a [`TabHost`](crate::tabs::TabHost) around it.
    pub(crate) fn sync(&self) -> bool {
        self.0.sync()
    }

    /// Hands `event` to the page on screen, then settles: what [`on_event`](Component::on_event) does, through a shared reference so a [`TabHost`](crate::tabs::TabHost) can reach a tab's host without holding it.
    pub(crate) fn dispatch(&self, event: &Event) -> EventResult {
        // Nothing of the host is borrowed while the page answers: a handler that navigates comes straight back through `sync`, and on an unbatched runtime it does so before this call has returned.
        let handled = self.0.offer(&[], event);
        self.sync();
        handled
    }

    /// The route the page on screen was built from.
    #[cfg(test)]
    pub(crate) fn current(&self) -> R {
        self.0.seen.borrow().current_key.route().clone()
    }

    /// Every page built so far, for the tests that count them and for no one else.
    #[cfg(test)]
    fn built(&self) -> std::cell::Ref<'_, Vec<BuiltPage<R, S>>> {
        std::cell::Ref::map(self.0.seen.borrow(), |seen| &seen.pages)
    }
}

/// The pages of a [`NavHost`] and what is around them. Each [`Area`] inside it holds it weakly, since it is what builds and keeps them.
pub(crate) struct Pages<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> {
    nav: Navigator<R>,
    factory: Box<PageFactory<R>>,
    waiting: Rc<WaitingFactory>,
    around: Around<R, S>,
    content_area: NodeId,
    seen: RefCell<Seen<R, S>>,
    entrance: Entrance,
    /// How many layers were on screen already around what last entered, which is what the entrance plays on.
    entered_at: Cell<usize>,
    /// Counts the moves settled, for each [`Area`] to render again after them.
    moves: RwSignal<usize>,
    policy: PagePolicy,
    on_navigate: Option<Handler>,
    /// The owner every page is built under: one the host mints for itself, parented to whatever built the host.
    ///
    /// **Not whichever owner happens to be running when a page is wanted.** A page is built during a reconcile, and a reconcile can be reached from inside the page being left — so an ambient parent makes the incoming page a *child* of the outgoing one. [`prune`](Self::prune) then uproots the outgoing owner and every descendant with it, taking the new page's signals, effects and contexts while its layout nodes stay in the tree. What that leaves on screen is a page that draws and composes at full rate, and whose handlers still report events as handled, while nothing they set is read by anybody — a window that looks frozen with no error anywhere.
    ///
    /// Minting rather than capturing is the half that matters in an app: a root is mounted outside every scope, so a host that captured [`current_owner`](telar::current_owner) would hold `None`, and building under `None` changes nothing — [`with_owner`] pushes no frame for it and the ambient owner stays current.
    ///
    /// A page's lifetime is the host's to decide, so the host is what owns it.
    owner: OwnerId,
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Pages<R, S> {
    fn open(
        nav: Navigator<R>,
        factory: Box<PageFactory<R>>,
        settings: HostSettings<R, S>,
    ) -> Result<Rc<Self>, LayoutError> {
        let content_area = new_container(filling(), &[])?;
        let stack = nav.peek_stack(<[R]>::to_vec);
        let key = PageKey::of_top(&stack, settings.policy);
        nav.prefetch_opened(&stack);
        let standing = telar::untrack(|| nav.standing(key.route()));
        // Minted here, not read off the ambient scope: mounting an app root runs outside every owner, so a host that only captured one would find `None` and go on parenting pages to the caller of the moment.
        let owner = owner_scope().id();
        let pages = Rc::new(Self {
            nav,
            factory,
            waiting: settings.waiting,
            around: settings.around,
            content_area,
            seen: RefCell::new(Seen {
                pages: Vec::new(),
                layers: Vec::new(),
                stack,
                current_key: key.clone(),
                shown_in: Vec::new(),
                waiting: None,
                waits: standing == Standing::Waiting,
                is_unsettled: standing == Standing::Refused,
            }),
            entrance: Entrance::new(settings.transition, Some(owner)),
            entered_at: Cell::new(0),
            moves: with_owner(Some(owner), || signal(0)),
            policy: settings.policy,
            on_navigate: settings.on_navigate,
            owner,
        });
        let shows: Weak<dyn Shows<R>> = pages.shows();
        nav.shown_by(shows);
        let built = match standing {
            Standing::Open => pages.ensure_built(&key),
            Standing::Waiting => pages.ensure_waiting(),
            Standing::Refused => Ok(Vec::new()),
        };
        let shown_in = match built {
            Ok(shown_in) => shown_in,
            Err(error) => {
                pages.release_layers(|seen| {
                    seen.layers.reverse();
                    std::mem::take(&mut seen.layers)
                });
                remove_node(content_area);
                return Err(error);
            }
        };
        pages.seen.borrow_mut().shown_in = shown_in;
        pages.refresh_display();
        pages.moved();
        Ok(pages)
    }

    fn shows(self: &Rc<Self>) -> Weak<dyn Shows<R>> {
        let pages: Rc<dyn Shows<R>> = self.clone();
        Rc::downgrade(&pages)
    }

    /// The topmost entry of `stack` whose page sits inside the layers of `path`.
    fn entry_within(&self, path: &[Layer<S>], stack: &[R]) -> Option<usize> {
        let is_within = |route: &R| self.around.of(route.clone()).starts_with(path);
        stack.iter().rposition(is_within)
    }

    /// What the host has made of `stack`, for its panel.
    pub(crate) fn made_of(&self, stack: &[R]) -> Made {
        let seen = self.seen.borrow();
        let kept = seen.pages.iter().filter(|page| !page.key.is_on(stack));
        let sections_of = |route: &R| sections_in(&self.around.of(route.clone()));
        Made {
            stages: self.stages(stack),
            sections: stack.iter().map(sections_of).collect(),
            kept: kept
                .map(|page| KeptPage {
                    page: page.key.route().page_name(),
                    parameters: page.key.route().page_parameters(),
                    sections: sections_in(&page.path),
                })
                .collect(),
            holding: self.holding(),
        }
    }

    /// Where the unsaved work held in the host lies, a page or what is around some.
    fn holding(&self) -> Vec<Holding> {
        let held = holds_in_force();
        let seen = self.seen.borrow();
        let place_of = |held: OwnerId| {
            let page = seen
                .pages
                .iter()
                .find(|page| owner_within(held, page.built.owner));
            let around = || {
                let holds = |layer: &&BuiltLayer<S>| owner_within(held, layer.built.owner);
                seen.layers.iter().rfind(holds)
            };
            match page {
                Some(page) => Some(crate::moves::place_of(page.key.route())),
                None => around().and_then(|layer| Some(layer.path.last()?.told())),
            }
        };
        let mut holding: Vec<Holding> = Vec::new();
        for lies_in in held.into_iter().filter_map(place_of) {
            match holding.iter_mut().find(|held| held.lies_in == lies_in) {
                Some(held) => held.count += 1,
                None => holding.push(Holding { lies_in, count: 1 }),
            }
        }
        holding
    }

    /// What the host has made of each entry of `stack`.
    fn stages(&self, stack: &[R]) -> Vec<Stage> {
        let seen = self.seen.borrow();
        let shown = seen.current_key.entry_in(stack);
        let stage_of = |index| {
            let key = PageKey::of_entry(stack, index, self.policy);
            if seen.waits && index + 1 == stack.len() {
                Stage::Waiting
            } else if !seen.waits && shown == Some(index) {
                Stage::OnScreen
            } else if seen.pages.iter().any(|page| page.key.is_same(&key)) {
                Stage::Built
            } else {
                Stage::NotBuilt
            }
        };
        (0..stack.len()).map(stage_of).collect()
    }

    /// What the page filed under `key` was built inside, or `None` when it has not been built.
    fn page_at(&self, key: &PageKey<R>) -> Option<Path<S>> {
        let seen = self.seen.borrow();
        let found = seen.pages.iter().find(|page| page.key.is_same(key))?;
        Some(found.path.clone())
    }

    /// Builds the page for `key`, and the layers around it, where they are not built already, and answers with those layers.
    fn ensure_built(self: &Rc<Self>, key: &PageKey<R>) -> Result<Path<S>, LayoutError> {
        if let Some(path) = self.page_at(key) {
            return Ok(path);
        }
        let path = self.around.of(key.route().clone());
        self.ensure_layers(&path)?;
        let place = {
            let key = key.clone();
            self.place(move |stack| key.entry_in(stack))
        };
        let built = Built::under(Some(self.owner_in(&path)), || {
            place_holds(place);
            (self.factory)(PageEntry::new(self.nav, key.clone()))
        })?;
        let owner = built.owner;
        self.seen.borrow_mut().pages.push(BuiltPage {
            key: key.clone(),
            path: path.clone(),
            built,
        });
        self.place_built(&path)?;
        self.release_once_refused(owner, key.route().clone());
        Ok(path)
    }

    /// Builds what stands in for a page that waits, and what is around every page, where they are not built already, and answers with the latter.
    fn ensure_waiting(self: &Rc<Self>) -> Result<Path<S>, LayoutError> {
        let path = self.around.always();
        if self.seen.borrow().waiting.is_some() {
            return Ok(path);
        }
        self.ensure_layers(&path)?;
        let built = Built::under(Some(self.owner_in(&path)), || (self.waiting)())?;
        self.seen.borrow_mut().waiting = Some(built);
        self.place_built(&path)?;
        Ok(path)
    }

    /// Builds each layer of `path` that is not built already, from the outside in.
    fn ensure_layers(self: &Rc<Self>, path: &[Layer<S>]) -> Result<(), LayoutError> {
        for depth in 0..path.len() {
            let (outside, layer) = (&path[..depth], &path[..=depth]);
            if self.area_of(layer).is_some() {
                continue;
            }
            let built = self.build_layer(outside, layer)?;
            self.seen.borrow_mut().layers.push(built);
            self.place_built(outside)?;
        }
        Ok(())
    }

    fn build_layer(
        self: &Rc<Self>,
        outside: &[Layer<S>],
        path: &[Layer<S>],
    ) -> Result<BuiltLayer<S>, LayoutError> {
        let place = {
            let (pages, path) = (Rc::downgrade(self), path.to_vec());
            self.place(move |stack| pages.upgrade()?.entry_within(&path, stack))
        };
        let area = Cell::new(None);
        let built = Built::under(Some(self.owner_in(outside)), || {
            place_holds(place);
            // Built once and shown wherever the layer places it, so one that rearranges itself moves what is inside rather than building it again.
            let inside = Movable::new(|| {
                let node = new_container(filling(), &[])?;
                area.set(Some(node));
                Ok(box_item(Area::new(
                    Rc::downgrade(self),
                    path.to_vec(),
                    node,
                )))
            })?;
            self.around.build(
                &path[outside.len()],
                Children::one(move || Ok(box_item(inside.outlet(filling())?))),
            )
        })?;
        Ok(BuiltLayer {
            path: path.to_vec(),
            area: area.get().expect("a layer is built with its area"),
            built,
        })
    }

    /// Where the work held on a page or a layer stands, which the topmost entry `entry_in` finds shows.
    fn place(
        self: &Rc<Self>,
        entry_in: impl Fn(&[R]) -> Option<usize> + 'static,
    ) -> impl HoldPlace + 'static {
        StackPlace {
            nav: self.nav,
            shows: self.shows(),
            entry_in,
        }
    }

    /// The box holding what is right inside the layers of `path`, or `None` while they are not built.
    fn area_of(&self, path: &[Layer<S>]) -> Option<NodeId> {
        if path.is_empty() {
            return Some(self.content_area);
        }
        let seen = self.seen.borrow();
        let built = seen.layers.iter().find(|layer| layer.path == path)?;
        Some(built.area)
    }

    /// The owner of what is built right inside the layers of `path`, for it to find what they provide.
    fn owner_in(&self, path: &[Layer<S>]) -> OwnerId {
        let seen = self.seen.borrow();
        let around = seen.layers.iter().find(|layer| layer.path == path);
        around.map_or(self.owner, |layer| layer.built.owner)
    }

    fn place_built(&self, path: &[Layer<S>]) -> Result<(), LayoutError> {
        let Some(area) = self.area_of(path) else {
            return Ok(());
        };
        let nodes = self.seen.borrow().nodes_in(path, &self.around.always());
        set_children(area, &nodes)
    }

    /// Releases the page `owner` holds as soon as the guard stops allowing `route`, on screen, beneath another or kept off the stack.
    fn release_once_refused(self: &Rc<Self>, owner: OwnerId, route: R) {
        let (nav, pages) = (self.nav, Rc::downgrade(self));
        with_owner(Some(owner), || {
            effect(move || {
                if nav.standing(&route) != Standing::Open
                    && let Some(pages) = pages.upgrade()
                {
                    pages.release_refused(owner);
                }
            });
        });
    }

    fn release_refused(&self, owner: OwnerId) {
        let refused = {
            let mut seen = self.seen.borrow_mut();
            let at = seen.pages.iter().position(|page| page.built.owner == owner);
            let Some(at) = at else {
                return;
            };
            seen.is_unsettled = true;
            seen.pages.remove(at)
        };
        self.place_built(&refused.path).ok();
        refused.built.release();
    }

    fn refresh_display(&self) {
        let seen = self.seen.borrow();
        for page in &seen.pages {
            let is_shown = seen.waiting.is_none() && page.key.is_same(&seen.current_key);
            set_display(page.built.node, is_shown);
        }
        for layer in &seen.layers {
            set_display(layer.built.node, seen.shown_in.starts_with(&layer.path));
        }
    }

    /// Makes the page on top of `stack`, filed under `key`, the displayed one, or what stands in for it while it `waits`: build it if needed, toggle visibility, mark the container dirty (the runner's `relayout_if_dirty` re-lays the host-owned root — never `compute_layout` here), and, when the page is another one, start the entrance animation and say so.
    ///
    /// Reports whether another page was built and shown. A build error is logged and leaves the previous page on screen until the stack moves again.
    fn apply(self: &Rc<Self>, key: PageKey<R>, stack: Vec<R>, waits: bool) -> bool {
        let is_new = match waits {
            true => self.seen.borrow().waiting.is_none(),
            false => self.page_at(&key).is_none(),
        };
        let built = match waits {
            true => self.ensure_waiting(),
            false => self.ensure_built(&key),
        };
        let shown_in = match built {
            Ok(shown_in) => shown_in,
            Err(error) => {
                tracing::error!(route = ?key.route(), "the page could not be built, so the previous page stays: {error}");
                self.seen.borrow_mut().stack = stack;
                self.refresh_display();
                return false;
            }
        };
        let (forward, is_another, waited) = {
            let mut seen = self.seen.borrow_mut();
            let forward = stack.len() >= seen.stack.len();
            let is_another = !key.is_same(&seen.current_key);
            if is_another {
                let stays = seen
                    .shown_in
                    .iter()
                    .zip(&shown_in)
                    .take_while(|(a, b)| a == b);
                self.entered_at.set(stays.count());
            }
            seen.stack = stack;
            seen.shown_in = shown_in;
            seen.show(key);
            let waited = if waits { None } else { seen.waiting.take() };
            (forward, is_another, waited)
        };
        if is_another || is_new || waited.is_some() {
            if let Some(waited) = waited {
                self.place_built(&self.around.always()).ok();
                waited.release();
            }
            self.refresh_display();
            let shown_in = self.seen.borrow().shown_in.clone();
            if let Some(area) = self.area_of(&shown_in) {
                mark_dirty(area).ok();
            }
            self.moved();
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

    /// Releases every page the policy keeps no longer, of those popped past, replaced, or reset away, and every layer left around none.
    ///
    /// Mirrors `ReactiveList`'s unmount order: detach the survivors first so a disposed node is out of the tree before it is freed, then free it, then let the page drop. That last drop is the point of the whole policy — it releases the page's widgets, and with them their signals and effects.
    fn prune(&self) {
        let released = self.seen.borrow_mut().take_released(self.policy);
        for page in &released {
            self.place_built(&page.path).ok();
        }
        for page in released {
            page.built.release();
        }
        let stack: Vec<Path<S>> = {
            let stack = self.seen.borrow().stack.clone();
            stack
                .into_iter()
                .map(|route| self.around.of(route))
                .collect()
        };
        self.release_layers(|seen| seen.take_emptied(&stack));
    }

    /// Releases the layers `take` takes out, innermost first.
    fn release_layers(&self, take: impl FnOnce(&mut Seen<R, S>) -> Vec<BuiltLayer<S>>) {
        let released = take(&mut self.seen.borrow_mut());
        for layer in released {
            if let Some((_, outside)) = layer.path.split_last() {
                self.place_built(outside).ok();
            }
            layer.built.release();
        }
    }

    /// Reconciles the displayed page against the navigator's stack, building and animating in the new page when the top shows another one, and what stands in for it while the guard has not answered. A move inside the page on screen settles nothing on it.
    ///
    /// Both halves of [`Component`] call this — [`on_event`](Component::on_event) for a press dispatched through the tree, [`view`](Component::view) for every other way the navigator can move, an overlay's own handler among them (see `Seen`).
    ///
    /// Reports whether it actually navigated. Takes `&self` so a view can settle before it renders, this host's own and a [`TabHost`](crate::tabs::TabHost)'s around it.
    fn sync(self: &Rc<Self>) -> bool {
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
        self.nav.prefetch_opened(&stack);
        let key = PageKey::of_top(&stack, self.policy);
        self.apply(key, stack, waits)
    }

    /// What the area at `path` shows, handed back as its own handle: what the caller does with it is call into it, and a page's own handler may navigate, which comes straight back here.
    fn item_at(&self, path: &[Layer<S>]) -> Option<Rc<RefCell<Box<dyn LayoutItem>>>> {
        let seen = self.seen.borrow();
        seen.shown_at(path).map(|built| built.item.clone())
    }

    /// Hands `event` to what the area at `path` shows.
    pub(crate) fn offer(&self, path: &[Layer<S>], event: &Event) -> EventResult {
        self.item_at(path).map_or(EventResult::Ignored, |shown| {
            shown.borrow_mut().on_event(event)
        })
    }

    /// Has each [`Area`] render again: one that rendered as its layer was built, before the page inside it was, shows nothing yet.
    fn moved(&self) {
        self.moves.update(|moves| *moves += 1);
    }

    /// Subscribes the caller to every move the host settles.
    pub(crate) fn follow_moves(&self) {
        self.moves.get();
    }

    /// What the area at `path`, whose box is `node`, shows, as it enters where it is what the last move brought.
    pub(crate) fn view_in(&self, path: &[Layer<S>], node: NodeId) -> RenderNode {
        let Some(shown) = self.item_at(path) else {
            return RenderNode::Empty;
        };
        let view = shown.borrow().view();
        match self.entered_at.get() == path.len() {
            true => self.entrance.wrap(view, || {
                use_absolute_rect(node).map_or(0.0, |rect| rect.width)
            }),
            false => view,
        }
    }
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Component for NavHost<R, S> {
    fn view(&self) -> RenderNode {
        // Reconciled here as well as in `on_event`, and this is the half that catches everything else. Subscribing to the navigator makes this run again on every navigation, and settling first is what makes the page it renders the one the navigator names.
        self.sync();
        self.0.view_in(&[], self.0.content_area)
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.dispatch(event)
    }
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> LayoutItem for NavHost<R, S> {
    fn layout_node(&self) -> NodeId {
        self.0.content_area
    }
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Drop for Pages<R, S> {
    /// Releases the owner [`open`](Self::open) minted, and every page owner under it. A host built outside any scope is a root with no ancestor to be uprooted by, so nothing else would ever free it.
    fn drop(&mut self) {
        dispose_owner(self.owner);
    }
}

#[cfg(test)]
#[path = "host.test.rs"]
mod tests;

#[cfg(test)]
#[path = "host.pages.test.rs"]
mod pages_tests;

#[cfg(test)]
#[path = "host.sections.test.rs"]
mod sections_tests;
