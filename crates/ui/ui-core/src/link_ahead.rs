//! Having the page a link opens prepared while a person is about to follow it: the pointer rests on it, the keyboard is on it, or a finger presses it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use layout_core::NodeId;
use platform_core::{Destination, Location};
use reactive_core::{ReadSignal, RwSignal, delayed, effect, in_surface_world, signal, untrack};

use crate::focus;
use crate::surface_links::{LinkFollowing, surface_links};

/// How long the pointer rests on a link before its page is prepared, so that crossing a row of them prepares none.
const REST: Duration = Duration::from_millis(50);

/// A link: the box it is, or the one that starts at a span of the paragraph in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinkId {
    node: NodeId,
    run: Option<usize>,
}

impl LinkId {
    pub(crate) fn of_box(node: NodeId) -> Self {
        Self { node, run: None }
    }

    pub(crate) fn among_words(node: NodeId, run: usize) -> Self {
        Self {
            node,
            run: Some(run),
        }
    }
}

/// The links of a surface a person may be about to follow.
#[derive(Clone)]
struct Attended {
    pointed: RwSignal<Option<LinkId>>,
    /// The pages prepared for the links the pointer or the keyboard is on, so the page of one that is on both is prepared once.
    prepared: Rc<RefCell<Vec<(LinkId, Location)>>>,
}

reactive_core::surface_local! {
    /// What the links of the active surface are watched by, from its first link on.
    slot ATTENDED: Option<Attended> = None;
    access with_attended, with_attended_ref;
    context AttendedLinksContext;
}

/// Prepares the pages of this surface's links from now on, as a person comes to one.
pub(crate) fn watch() {
    if with_attended_ref(Option::is_some) {
        return;
    }
    let attended = in_surface_world(|| Attended {
        pointed: signal(None),
        prepared: Rc::default(),
    });
    with_attended(|held| *held = Some(attended.clone()));
    let Attended { pointed, prepared } = attended;
    in_surface_world(|| {
        let rested = delayed(
            None,
            |link: &Option<LinkId>| link.map_or(Duration::ZERO, |_| REST),
            move || pointed.get(),
        );
        effect(move || follow(rested, &prepared));
    });
}

/// Prepares the page of each link the pointer rests on or the keyboard is on, as either changes and as the link comes to lead elsewhere.
fn follow(rested: ReadSignal<Option<LinkId>>, prepared: &RefCell<Vec<(LinkId, Location)>>) {
    let links = [rested.get(), focused()].into_iter().flatten();
    let pages: Vec<_> = links
        .filter_map(|link| Some((link, page_of(link)?)))
        .collect();
    let before = prepared.replace(pages.clone());
    for page in pages {
        if !before.contains(&page) {
            prepare(&page.1);
        }
    }
}

fn focused() -> Option<LinkId> {
    let id = focus::current()?;
    Some(LinkId {
        node: focus::use_node_of(id)?,
        run: focus::run_of(id),
    })
}

/// The page `link` opens, subscribing the caller to what says so: `None` for one that leads to no page of the application, says it is not to be prepared, or is on a surface that keeps its links.
fn page_of(link: LinkId) -> Option<Location> {
    if !matches!(surface_links(), LinkFollowing::Out) {
        return None;
    }
    match crate::link::prefetched(link.node, link.run)? {
        Destination::Route(location) => Some(location),
        _ => None,
    }
}

fn prepare(location: &Location) {
    untrack(|| platform_core::prepare_location(location));
}

/// Notes that the pointer came to `link`, or left it.
pub(crate) fn pointed(link: LinkId, is_on: bool) {
    let Some(pointed) = with_attended_ref(|held| held.as_ref().map(|held| held.pointed)) else {
        return;
    };
    if is_on {
        pointed.set_if_changed(Some(link));
    } else if pointed.peek() == Some(link) {
        pointed.set(None);
    }
}

/// Prepares the page of `link` at once, which a finger pressed: it rests on nothing before it presses.
pub(crate) fn touched(link: LinkId) {
    let Some(prepared) = with_attended_ref(|held| held.as_ref().map(|held| held.prepared.clone()))
    else {
        return;
    };
    if let Some(location) = untrack(|| page_of(link)) {
        // The press hands the link the keyboard as well, which would prepare it again.
        let page = (link, location.clone());
        let mut prepared = prepared.borrow_mut();
        if !prepared.contains(&page) {
            prepared.push(page);
        }
        drop(prepared);
        prepare(&location);
    }
}

/// Forgets what the pointer was on, as the links of the surface are.
pub(crate) fn reset() {
    if let Some(pointed) = with_attended_ref(|held| held.as_ref().map(|held| held.pointed)) {
        pointed.set_if_changed(None);
    }
}

#[cfg(test)]
#[path = "link_ahead.test.rs"]
mod tests;
