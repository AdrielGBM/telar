//! Following a [`Destination`]: on a surface whose links go [out](LinkFollowing::Out), a route is pushed onto the app's history, an anchor is added to the history and revealed where it is, and an external URI is handed to the system; on one that [catches](LinkFollowing::Caught) them, the link is handed to its catcher and only an anchor on that surface is revealed.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use layout_core::NodeId;
use platform_core::{
    ActivatedBy, Destination, FollowedBy, LinkOpening, ModifiersState, PointerButton, RouteAddress,
};
use reactive_core::{OwnerId, SurfaceHandle, current_surface, owner_in_force, owner_is_alive};
use rustc_hash::FxHashMap;

use crate::surface_context::HomeSurface;
use crate::surface_links::{FollowedLink, LinkFollowing, surface_links};
use crate::{LinkWatch, PressedBy};

type Reveal = Rc<dyn Fn() -> bool>;
type ReadDestination = Rc<dyn Fn() -> Option<Destination>>;
type Activate = Rc<dyn Fn(FollowedBy, ActivatedBy)>;
pub(crate) type ReadRun = Rc<dyn Fn(usize) -> Option<Destination>>;
/// Whether the page a link opens may be prepared before it is followed.
pub(crate) type Prefetches = Rc<dyn Fn() -> bool>;
pub(crate) type RunPrefetches = Rc<dyn Fn(usize) -> bool>;

struct RegisteredLink {
    token: u64,
    /// What it was built under, whose state `read` may hold.
    owner: Option<OwnerId>,
    read: ReadDestination,
    activate: Activate,
    prefetch: Option<Prefetches>,
}

/// The links on the spans of a paragraph, each asked for by its span's index.
struct RegisteredRuns {
    token: u64,
    owner: Option<OwnerId>,
    read: ReadRun,
    watch: Option<LinkWatch>,
    prefetch: Option<RunPrefetches>,
}

reactive_core::dropless_thread_local! {
    // With the surface each was registered on, so a surface that catches its links reveals only a place of its own.
    static ANCHORS: released FxHashMap<Arc<str>, (Option<SurfaceHandle>, Reveal)> = FxHashMap::default();
    // Keyed by surface too: every surface mints node ids from its own counter, so a node id alone names a different box in each.
    static LINKS: released FxHashMap<(Option<SurfaceHandle>, NodeId), RegisteredLink> = FxHashMap::default();
    static RUNS: released FxHashMap<(Option<SurfaceHandle>, NodeId), RegisteredRuns> = FxHashMap::default();
    static PENDING: released Option<Arrival> = const { None };
    static REVEALER_INSTALLED: Cell<bool> = const { Cell::new(false) };
    static NEXT_TOKEN: Cell<u64> = const { Cell::new(1) };
}

/// Goes where `destination` points, in place: pushes the route, reveals the anchor, switches the locale or opens the URI. `false` when nothing went anywhere — a route with no page, an anchor no box answers to, a locale the address does not carry, a URI whose scheme the active surface's [`UriSchemes`](platform_core::UriSchemes) refuse or nothing opened.
///
/// On a surface that [catches](LinkFollowing::Caught) its links, the link is handed to the catcher instead and nothing leaves the surface; see [`LinkFollowing`].
pub fn follow_link(destination: &Destination) -> bool {
    go(destination, LinkOpening::InPlace)
}

/// Goes where `destination` points in a view beside this one where the target has one — a new browser tab for a route — and in place where it does not.
///
/// On a surface that [catches](LinkFollowing::Caught) its links, the link is handed to the catcher as one asked to open [beside](LinkOpening::Beside) instead.
pub fn follow_link_beside(destination: &Destination) -> bool {
    go(destination, LinkOpening::Beside)
}

/// Goes where `destination` points as `opening` asks: [`follow_link`] or [`follow_link_beside`].
pub(crate) fn go(destination: &Destination, opening: LinkOpening) -> bool {
    match (surface_links(), opening) {
        (LinkFollowing::Out, LinkOpening::InPlace) => leave(destination),
        (LinkFollowing::Out, LinkOpening::Beside) => leave_beside(destination),
        (LinkFollowing::Caught(catcher), opening) => {
            if admitted(Some(destination.clone())).is_none() {
                return false;
            }
            catcher.catch(&FollowedLink {
                destination: destination.clone(),
                opening,
            });
            if let Destination::PageAnchor(name) = destination {
                arrive(name, Reach::Surface(current_surface()));
            }
            true
        }
    }
}

fn leave(destination: &Destination) -> bool {
    match destination {
        Destination::Route(location) => platform_core::push_location(location.clone()),
        Destination::PageAnchor(name) => {
            if !has_page_anchor(name) {
                return false;
            }
            platform_core::push_page_anchor(name);
            true
        }
        Destination::Locale(locale) => {
            if !platform_core::location_locales().contains(locale) {
                return false;
            }
            let shown = platform_core::location_history().pop().unwrap_or_default();
            platform_core::push_location(shown.with_locale(locale.clone()))
        }
        Destination::External(uri) => services_core::open_uri(uri, &crate::surface_uri_schemes()),
    }
}

/// `destination` as a link on the active surface goes: nowhere when it is an external URI whose scheme the surface's [`UriSchemes`](platform_core::UriSchemes) refuse, which it says, since a link that goes nowhere tells its caller nothing.
pub(crate) fn admitted(destination: Option<Destination>) -> Option<Destination> {
    let Some(Destination::External(uri)) = &destination else {
        return destination;
    };
    match crate::surface_uri_schemes().check(uri) {
        Ok(()) => destination,
        Err(error) => {
            tracing::warn!("a link to {uri} goes nowhere: {error}");
            None
        }
    }
}

fn leave_beside(destination: &Destination) -> bool {
    if matches!(destination, Destination::Route(_)) {
        match RouteAddress::parse(&platform_core::address_of(destination)) {
            Ok(address) => {
                if services_core::open_beside(&address) {
                    return true;
                }
            }
            Err(error) => tracing::warn!("a route's address is not opened beside: {error}"),
        }
    }
    leave(destination)
}

/// Follows `destination` the way a press by `button` with `modifiers` held asks to ([`LinkOpening::pressed`]): Ctrl, Cmd or Shift, or the middle button, ask for a view beside this one, as they do on a web page.
pub fn follow_pressed(
    destination: &Destination,
    modifiers: ModifiersState,
    button: PointerButton,
) -> bool {
    go(destination, LinkOpening::pressed(modifiers, button))
}

/// Follows a link built under `watch` as `followed_by` says, telling the watch before it opens: nowhere when the surface already went there. `false` when nothing went anywhere.
pub(crate) fn follow_watched(
    watch: Option<LinkWatch>,
    destination: &Destination,
    followed_by: FollowedBy,
) -> bool {
    if let Some(watch) = watch {
        watch.followed(followed_by.opening());
    }
    match followed_by {
        FollowedBy::App(opening) => go(destination, opening),
        FollowedBy::Surface => true,
    }
}

/// Makes `name` an anchor a link can reveal, until the returned registration drops. A later registration of the same name replaces an earlier one, and says so: two places answering to one name is a mistake a link cannot show.
///
/// `reveal` scrolls the place into view and reports whether it could, which it cannot before the place is laid out. An address that named the anchor before it was registered is arrived at once the registration settles, and again on every [`PageAnchorRegistration::moved`], until the reader moves the page: what `page_anchor:` registers for its box, and what a list that builds only the rows on screen registers for each row it names ([`VirtualRows::page_anchors`](crate::VirtualRows::page_anchors)).
#[must_use = "the anchor is withdrawn when the registration drops"]
pub fn register_page_anchor(
    name: &str,
    reveal: impl Fn() -> bool + 'static,
) -> PageAnchorRegistration {
    install_revealer();
    let name: Arc<str> = name.into();
    let reveal: Reveal = Rc::new(reveal);
    let replaced = ANCHORS.with(|anchors| {
        anchors
            .borrow_mut()
            .insert(name.clone(), (current_surface(), reveal.clone()))
    });
    if replaced.is_some() {
        tracing::warn!("two boxes are anchors named \"{name}\"; a link to it reaches the last one");
    }
    let arrived = name.clone();
    reactive_core::after_settle(move || reveal_if_arriving(&arrived));
    PageAnchorRegistration { name, reveal }
}

/// Reveals the anchor named `name`, reporting whether one was registered under it.
pub fn reveal_page_anchor(name: &str) -> bool {
    reveal_within(name, Reach::AnySurface)
}

fn reveal_within(name: &str, reach: Reach) -> bool {
    let reveal = ANCHORS.with(|anchors| {
        anchors
            .borrow()
            .get(name)
            .filter(|(owner, _)| reach.includes(*owner))
            .map(|(_, reveal)| reveal.clone())
    });
    reveal.is_some_and(|reveal| reveal())
}

/// Which surface's anchors an arrival reveals: any, for one the app's address started, or only the surface a link was followed on when that surface catches its links.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    AnySurface,
    Surface(Option<SurfaceHandle>),
}

impl Reach {
    fn includes(self, owner: Option<SurfaceHandle>) -> bool {
        match self {
            Self::AnySurface => true,
            Self::Surface(surface) => surface == owner,
        }
    }
}

struct Arrival {
    name: Arc<str>,
    reach: Reach,
}

/// Whether a box answers to the anchor `name` right now.
pub fn has_page_anchor(name: &str) -> bool {
    ANCHORS.with(|anchors| anchors.borrow().contains_key(name))
}

/// Every anchor a box answers to right now, in alphabetical order.
pub fn page_anchors() -> Vec<Arc<str>> {
    let mut names: Vec<Arc<str>> =
        ANCHORS.with(|anchors| anchors.borrow().keys().cloned().collect());
    names.sort_unstable();
    names
}

fn install_revealer() {
    if REVEALER_INSTALLED.replace(true) {
        return;
    }
    platform_core::set_page_anchor_revealer(reveal_when_ready);
}

/// Reveals `name` now, and again whenever its box moves, until the reader moves the page themselves.
///
/// An address that names an anchor arrives before the page is laid out, and the place it names moves while the page finishes: a face arriving remeasures the text above it, an image takes its size. Revealing once would leave the reader wherever the anchor was at that moment.
fn reveal_when_ready(name: &str) {
    arrive(name, Reach::AnySurface);
}

fn arrive(name: &str, reach: Reach) {
    PENDING.with(|pending| {
        *pending.borrow_mut() = Some(Arrival {
            name: name.into(),
            reach,
        })
    });
    reveal_within(name, reach);
}

/// Reveals the anchor `name` if it is the one an address or a followed link is still arriving at.
fn reveal_if_arriving(name: &str) {
    let reach = PENDING.with(|pending| {
        pending
            .borrow()
            .as_ref()
            .filter(|arrival| &*arrival.name == name)
            .map(|arrival| arrival.reach)
    });
    if let Some(reach) = reach {
        reveal_within(name, reach);
    }
}

/// The anchor `from` took the name `to`: an arrival still pulling the page toward it keeps doing so, and the history names it by its new name.
pub(crate) fn page_anchor_renamed(from: &str, to: &str) {
    PENDING.with(|pending| {
        if let Some(arrival) = pending
            .borrow_mut()
            .as_mut()
            .filter(|arrival| &*arrival.name == from)
        {
            arrival.name = to.into();
        }
    });
    platform_core::rename_page_anchor(from, to);
}

/// The reader pressed, scrolled or typed: wherever the page is now is theirs, and an anchor still being arrived at stops pulling it back.
pub fn reader_moved() {
    PENDING.with(|pending| pending.borrow_mut().take());
}

/// Keeps an anchor registered; see [`register_page_anchor`].
pub struct PageAnchorRegistration {
    name: Arc<str>,
    reveal: Reveal,
}

impl PageAnchorRegistration {
    /// The place this anchor names moved, or can be revealed now where it could not before: revealed again while it is the one being arrived at, so an arrival keeps up with a page that is still being laid out.
    pub fn moved(&self) {
        reveal_if_arriving(&self.name);
    }
}

impl Drop for PageAnchorRegistration {
    fn drop(&mut self) {
        ANCHORS.with(|anchors| {
            let mut anchors = anchors.borrow_mut();
            if anchors
                .get(&self.name)
                .is_some_and(|(_, current)| Rc::ptr_eq(current, &self.reveal))
            {
                anchors.remove(&self.name);
            }
        });
    }
}

/// Activates the box `box_id` names, for a surface that activated it by itself (see [`Event::BoxActivated`](platform_core::Event::BoxActivated)), as any other activation `by` the same does: its `on_press`, then, for a link, its destination, followed as `followed_by` says. A control that is no link takes focus first, as one tapped does. `false` when the box is gone, is out of reach, does nothing when pressed, or is a link with nowhere to go right now.
pub fn activate_box(
    box_id: renderer_core::ElementId,
    followed_by: FollowedBy,
    by: ActivatedBy,
) -> bool {
    let key = (current_surface(), NodeId::from(box_id.0));
    let link = LINKS.with(|links| {
        links
            .borrow()
            .get(&key)
            .map(|link| (link.read.clone(), link.activate.clone()))
    });
    match link {
        Some((read, activate)) => {
            let leads_somewhere = read().is_some();
            if leads_somewhere {
                activate(followed_by, by);
            }
            leads_somewhere
        }
        None => crate::focus::control_on(key.1)
            .is_some_and(|control| crate::focus::press_by(control, PressedBy::told(by))),
    }
}

/// Follows the link on span `run` of the text whose box is `box_id` as `followed_by` says, for a surface that activated it by itself (see [`Event::RunActivated`](platform_core::Event::RunActivated)): nowhere when the surface already went there. `false` when the text is gone or that span links nowhere.
pub fn activate_run(box_id: renderer_core::ElementId, run: u32, followed_by: FollowedBy) -> bool {
    let key = (current_surface(), NodeId::from(box_id.0));
    let text = RUNS.with(|runs| {
        let runs = runs.borrow();
        runs.get(&key).map(|runs| (runs.read.clone(), runs.watch))
    });
    text.and_then(|(read, watch)| Some((read(run as usize)?, watch)))
        .is_some_and(|(destination, watch)| follow_watched(watch, &destination, followed_by))
}

fn next_token() -> u64 {
    NEXT_TOKEN.with(|next| next.replace(next.get() + 1))
}

/// Forgets every link and run of the active surface: its node ids restart with the layout runtime, so what is left under them would answer for the next tree's boxes.
pub(crate) fn reset() {
    let surface = current_surface();
    LINKS.with(|links| links.borrow_mut().retain(|(owner, _), _| *owner != surface));
    RUNS.with(|runs| runs.borrow_mut().retain(|(owner, _), _| *owner != surface));
    crate::link_ahead::reset();
}

/// Registers the links on the spans of `node`, which `read` gives by their index, heard by `watch` as each is followed and prepared ahead where `prefetch` says so. Registrations carry a token, so a widget outliving a reset cannot withdraw what a newer widget registered under a recycled node id.
pub(crate) fn register_runs(
    node: NodeId,
    read: ReadRun,
    watch: Option<LinkWatch>,
    prefetch: Option<RunPrefetches>,
) -> u64 {
    crate::link_ahead::watch();
    let token = next_token();
    let registered = RegisteredRuns {
        token,
        owner: owner_in_force(),
        read,
        watch,
        prefetch,
    };
    RUNS.with(|runs| {
        runs.borrow_mut()
            .insert((current_surface(), node), registered)
    });
    token
}

pub(crate) fn unregister_runs(home: HomeSurface, node: NodeId, token: u64) {
    RUNS.with(|runs| {
        let mut runs = runs.borrow_mut();
        let key = (home.handle(), node);
        if runs.get(&key).is_some_and(|held| held.token == token) {
            runs.remove(&key);
        }
    });
}

/// Registers the link on `node`: where it goes, how a surface that activated it by itself runs its activation, and whether its page is prepared ahead.
pub(crate) fn register_link(
    node: NodeId,
    read: ReadDestination,
    activate: Activate,
    prefetch: Option<Prefetches>,
) -> u64 {
    crate::link_ahead::watch();
    let token = next_token();
    let registered = RegisteredLink {
        token,
        owner: owner_in_force(),
        read,
        activate,
        prefetch,
    };
    LINKS.with(|links| {
        links
            .borrow_mut()
            .insert((current_surface(), node), registered)
    });
    token
}

/// Has the link on `node` ask `prefetch` whether its page is prepared ahead.
pub(crate) fn set_prefetch(node: NodeId, prefetch: Prefetches) {
    LINKS.with(|links| {
        if let Some(link) = links.borrow_mut().get_mut(&(current_surface(), node)) {
            link.prefetch = Some(prefetch);
        }
    });
}

/// Where the link on `node`, or the one at its span `run`, goes, for one whose page may be prepared: nowhere for one whose owner is gone, which is about to go as well.
pub(crate) fn prefetched(node: NodeId, run: Option<usize>) -> Option<Destination> {
    let key = (current_surface(), node);
    match run {
        None => {
            let (read, prefetch) = LINKS.with(|links| {
                let links = links.borrow();
                let link = links.get(&key).filter(|link| stands(link.owner))?;
                Some((link.read.clone(), link.prefetch.clone()))
            })?;
            prefetch.is_none_or(|prefetch| prefetch()).then(&*read)?
        }
        Some(run) => {
            let (read, prefetch) = RUNS.with(|runs| {
                let runs = runs.borrow();
                let runs = runs.get(&key).filter(|runs| stands(runs.owner))?;
                Some((runs.read.clone(), runs.prefetch.clone()))
            })?;
            let is_prefetched = prefetch.is_none_or(|prefetch| prefetch(run));
            is_prefetched.then(|| read(run))?
        }
    }
}

fn stands(owner: Option<OwnerId>) -> bool {
    owner.is_none_or(owner_is_alive)
}

/// Where the box `node` goes now, for one that is a link.
pub(crate) fn destination_of(node: NodeId) -> Option<Destination> {
    let read = LINKS.with(|links| {
        let links = links.borrow();
        links
            .get(&(current_surface(), node))
            .map(|link| Rc::clone(&link.read))
    })?;
    read()
}

pub(crate) fn unregister_link(home: HomeSurface, node: NodeId, token: u64) {
    LINKS.with(|links| {
        let mut links = links.borrow_mut();
        let key = (home.handle(), node);
        if links.get(&key).is_some_and(|held| held.token == token) {
            links.remove(&key);
        }
    });
}

#[cfg(test)]
#[path = "link.test.rs"]
mod tests;
