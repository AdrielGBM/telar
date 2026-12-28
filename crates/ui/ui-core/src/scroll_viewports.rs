//! Which scroll shows which content: the way from any node to the viewports it scrolls in, whatever order the tree was built in, the surface's primary scroll for whoever reads it from outside its content, and the layers fixed over it.
//!
//! A scroll area's content has no parent link to the area, so a climb up the layout tree from a node inside it ends at that content and never reaches the area. This records the missing link, per surface because node ids are minted per surface.

use std::rc::Rc;

use layout_core::NodeId;
use platform_core::{PrimaryScroll, PrimaryScrollClaim};
use reactive_core::{RwSignal, signal};
use rustc_hash::FxHashMap;

use crate::scroll_area::ScrollViewport;
use crate::surface_context::HomeSurface;

reactive_core::surface_local! {
    slot VIEWPORTS: Viewports = Viewports::default();
    access with_viewports, with_viewports_ref;
    context ViewportsContext;
}

struct Viewports {
    by_content: FxHashMap<NodeId, (ScrollViewport, u64)>,
    made: u64,
    /// The pages that claim the surface's primary scroll, oldest first, each with the stamp of its claim.
    primary: RwSignal<Vec<(u64, ScrollViewport)>>,
    /// The boxes of every layer fixed over the surface, with the stamp of the layer's registration.
    layers: RwSignal<Vec<(u64, Vec<NodeId>)>>,
}

impl Default for Viewports {
    fn default() -> Self {
        Self {
            by_content: FxHashMap::default(),
            made: 0,
            primary: signal(Vec::new()),
            layers: signal(Vec::new()),
        }
    }
}

/// Records that `viewport` shows the content rooted at `content`, until the owner registering it is disposed.
pub(crate) fn register(content: NodeId, viewport: ScrollViewport) {
    let generation = with_viewports(|v| {
        v.made += 1;
        v.by_content.insert(content, (viewport, v.made));
        v.made
    });
    reactive_core::on_cleanup(move || {
        with_viewports(|v| {
            if v.by_content
                .get(&content)
                .is_some_and(|(_, made)| *made == generation)
            {
                v.by_content.remove(&content);
            }
        });
    });
}

/// The scroll viewport `node` scrolls in, nearest first: `None` for a node that no scroll shows, such as one laid out straight against the surface.
pub fn enclosing_scroll_viewport(node: NodeId) -> Option<ScrollViewport> {
    let root = layout_reactive::ancestors(node).last()?;
    with_viewports_ref(|v| {
        v.by_content
            .get(&root)
            .map(|(viewport, _)| viewport.clone())
    })
}

/// Every scroll viewport `node` scrolls in, nearest first, out to the surface: a node in a scroll area that is itself inside a page is in both.
pub fn scroll_viewports_of(node: NodeId) -> Vec<ScrollViewport> {
    let mut chain: Vec<ScrollViewport> = Vec::new();
    let mut at = node;
    while let Some(viewport) = enclosing_scroll_viewport(at) {
        if chain.iter().any(|seen| seen.area() == viewport.area()) {
            break;
        }
        at = viewport.area();
        chain.push(viewport);
    }
    chain
}

/// Whether a stroke pressed at `at`, on the surface, and traveling along `travel` would move a scroll area inside `within` rather than what holds it: one drawn under the point whose content can still go the way the stroke carries it. Content moves with the hand, so a stroke down moves content that is scrolled down at all, and a stroke up content that has further to go.
///
/// What a box that is dragged along with what it holds asks once a stroke has shown its way, such as a panel swiped toward its edge, so it never takes a scroll from the content inside it: the stroke is the scroll's until the scroll has reached its end that way.
pub fn scroll_takes_stroke(within: NodeId, at: (f32, f32), travel: (f32, f32)) -> bool {
    let viewports: Vec<ScrollViewport> = with_viewports_ref(|v| {
        v.by_content
            .values()
            .map(|(viewport, _)| viewport.clone())
            .collect()
    });
    viewports.iter().any(|viewport| {
        let area = viewport.area();
        let under =
            crate::input_region::visible_rect(area).is_some_and(|rect| rect.contains(at.0, at.1));
        under && crate::input_region::is_inside(area, within) && can_move(viewport, travel)
    })
}

/// Whether `viewport`'s content has room to go along `travel` from where it is scrolled to.
fn can_move(viewport: &ScrollViewport, travel: (f32, f32)) -> bool {
    let Some((across, down)) = viewport.peek_travels() else {
        return false;
    };
    let (x, y) = viewport.peek_offset();
    across.has_room(x, travel.0) || down.has_room(y, travel.1)
}

/// The surface's primary scroll, read reactively from anywhere: the viewport of the page on screen that holds it, or `None` while no page does.
///
/// Where [`use_scroll_viewport`](crate::use_scroll_viewport) answers only inside a scroll area's builder, this answers outside the page's content too — a bar fixed over the page, an app shell, an effect at the root — and follows the page across a rebuild: whoever reads it is run again when a page takes the primary scroll, lets it go, or is hidden or shown, as a page gone back to is. The viewport's own offset, rect and [`progress`](ScrollViewport::progress) are signals of their own, so reading them here follows the scroll as well.
pub fn use_primary_scroll() -> Option<ScrollViewport> {
    let claims = with_viewports_ref(|v| v.primary).get();
    claims
        .into_iter()
        .rev()
        .map(|(_, viewport)| viewport)
        .find(|viewport| !crate::use_hidden(viewport.area()))
}

/// A page's scroll as a platform sees it: what a location adapter reads and moves when it keeps a scroll position per history entry.
struct PageScroll {
    viewport: ScrollViewport,
    home: HomeSurface,
}

impl PrimaryScroll for PageScroll {
    fn offset(&self) -> (f32, f32) {
        self.viewport.peek_offset()
    }

    // Asked from outside any dispatch (a history traversal, a restored entry), so no event is on its way to draw the frame that carries it.
    fn scroll_to(&self, x: f32, y: f32) {
        self.viewport.scroll_to(x, y);
        if let Some(wake) = platform_core::loop_waker() {
            wake();
        }
    }

    fn is_shown(&self) -> bool {
        let area = self.viewport.area();
        self.home
            .with_entered(|| !crate::peek_hidden(area))
            .unwrap_or(false)
    }
}

/// Makes `viewport` the surface's primary scroll, for the tree and for the platform alike, while its box is shown and no newer page's is, until the returned claim drops.
///
/// The newest shown wins: a page rebuilt on the same surface is built before the old one is dropped, and a page gone back to is older than the one hidden over it.
pub(crate) fn claim_primary(viewport: ScrollViewport) -> PrimaryClaim {
    let (primary, stamp) = with_viewports(|v| {
        v.made += 1;
        (v.primary, v.made)
    });
    let platform = platform_core::claim_primary_scroll(Rc::new(PageScroll {
        viewport: viewport.clone(),
        home: HomeSurface::here(),
    }));
    primary.update(|claims| claims.push((stamp, viewport)));
    PrimaryClaim {
        primary,
        stamp,
        _platform: platform,
    }
}

/// Holds a page's claim to the primary scroll; dropping it withdraws that page and leaves every other.
pub(crate) struct PrimaryClaim {
    primary: RwSignal<Vec<(u64, ScrollViewport)>>,
    stamp: u64,
    _platform: PrimaryScrollClaim,
}

impl Drop for PrimaryClaim {
    fn drop(&mut self) {
        if self.primary.is_alive() {
            let stamp = self.stamp;
            self.primary
                .update(|claims| claims.retain(|(made, _)| *made != stamp));
        }
    }
}

/// Records the boxes of a layer fixed over the surface until the returned registration drops, for [`fixed_layer_boxes`] to answer.
pub(crate) fn register_layer(boxes: Vec<NodeId>) -> LayerRegistration {
    let (layers, stamp) = with_viewports(|v| {
        v.made += 1;
        (v.layers, v.made)
    });
    layers.update(|layers| layers.push((stamp, boxes)));
    LayerRegistration { layers, stamp }
}

/// The boxes of every layer fixed over the surface right now, read reactively: whoever reads it runs again when a layer comes or goes.
pub(crate) fn fixed_layer_boxes() -> Vec<NodeId> {
    let layers = with_viewports_ref(|v| v.layers);
    layers.with(|layers| {
        layers
            .iter()
            .flat_map(|(_, boxes)| boxes.iter().copied())
            .collect()
    })
}

/// Keeps a layer recorded; see [`register_layer`].
pub(crate) struct LayerRegistration {
    layers: RwSignal<Vec<(u64, Vec<NodeId>)>>,
    stamp: u64,
}

impl Drop for LayerRegistration {
    fn drop(&mut self) {
        if self.layers.is_alive() {
            let stamp = self.stamp;
            self.layers
                .update(|layers| layers.retain(|(made, _)| *made != stamp));
        }
    }
}

#[cfg(test)]
#[path = "scroll_viewports.test.rs"]
mod tests;
