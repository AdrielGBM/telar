//! Where a scroll's view stays while its content changes: at the end it follows, at the place the reader is reading, and where it was told to open.
//!
//! Worked out once each layout pass has published, from Telar's own layout, and asked of the scroll the way any other scroll is, so every target keeps the same place: a document is asked for the offset as it is for a dragged bar, and the browser's own anchoring is turned off for Telar's boxes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::NodeId;
use reactive_core::{RwSignal, signal};

use crate::context::layout_signal;
use crate::scroll_area::{ScrollViewport, Travel};

/// Where a scroll's view opens: once, the first time its content is laid out. A scroll reopened at a place [kept](crate::LayoutScrollArea::new_kept) across a rebuild opens where the reader left it instead.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OpenAt {
    /// Where the content starts: the top, and the side the text starts from.
    #[default]
    Start,
    /// At the end of the content down the view, where a log or a conversation has its latest line.
    End,
    /// With the place `page_anchor:` names at the top of the view, below the arrival margin, as a link to it leaves it: the last turn of a conversation. At the end when what runs from it to the end fits in the view, and at the start when no place in the scroll has that name.
    PageAnchor(Arc<str>),
}

impl From<&str> for OpenAt {
    fn from(name: &str) -> Self {
        Self::PageAnchor(name.into())
    }
}

impl From<String> for OpenAt {
    fn from(name: String) -> Self {
        Self::PageAnchor(name.into())
    }
}

impl From<Arc<str>> for OpenAt {
    fn from(name: Arc<str>) -> Self {
        Self::PageAnchor(name)
    }
}

/// How far short of the end a view still counts as at it: the pixel of slack the rest of the scroll ignores, which a document rounding its offset also leaves.
const AT_END_SLACK: f32 = 1.0;

/// Whether `y` is at the end of `down`, as far as following it goes.
pub(crate) fn at_end(down: Travel, y: f32) -> bool {
    down.along(y) >= down.length() - AT_END_SLACK
}

/// A box, and where its top edge stood in the content.
#[derive(Clone, Copy)]
struct Standing {
    node: NodeId,
    top: f32,
}

impl Standing {
    fn of(node: NodeId) -> Option<Self> {
        let rect = layout_signal(node)?.peek();
        Some(Self { node, top: rect.y })
    }
}

/// The box whose top edge the view keeps where it is, and those it is inside, innermost first: a list takes down a row that something above it pushed out of the view, before the view follows it, and the list is what tells how far.
#[derive(Clone)]
struct Anchor {
    boxes: Vec<Standing>,
    /// Whether a list chose it, for the row its reader is on: it stays while the view shows it, though another box comes to start in the view after it.
    by_list: bool,
}

/// The layout and the offset the anchor was chosen against: while both stand, nothing moved the content or the view since.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    generation: u64,
    passes: u64,
    offset_y: f32,
}

impl Seen {
    fn now(offset_y: f32) -> Self {
        Self {
            generation: layout_reactive::layout_generation(),
            passes: layout_reactive::layout_passes(),
            offset_y,
        }
    }
}

/// Where whoever is bringing something into a view put it, for as long as nobody else moves it.
#[derive(Clone)]
pub(crate) struct Heading(Rc<Cell<f32>>);

impl Heading {
    /// The view was put at `y` for what is being brought into it.
    pub(crate) fn reach(&self, y: f32) {
        self.0.set(y);
    }
}

/// What one scroll keeps about where its view stays.
pub(crate) struct ScrollPlace {
    content: Cell<Option<NodeId>>,
    /// Whether the scroll opens at all: not when its offset was kept from a tree built before.
    fresh: bool,
    opened: Cell<bool>,
    asked: RefCell<Option<OpenAt>>,
    follows: Cell<bool>,
    following: RwSignal<bool>,
    held: Cell<bool>,
    anchor: RefCell<Option<Anchor>>,
    seen: Cell<Option<Seen>>,
    /// Where a list put the view ahead of the layout its change of items brings, until that layout: whether it is at the end is not known before.
    ahead: Cell<Option<f32>>,
    /// Where the last to bring something into the view has it.
    heading: RefCell<Option<Heading>>,
}

impl ScrollPlace {
    pub(crate) fn new(fresh: bool) -> Self {
        Self {
            content: Cell::new(None),
            fresh,
            opened: Cell::new(false),
            asked: RefCell::new(None),
            follows: Cell::new(false),
            following: signal(false),
            held: Cell::new(false),
            anchor: RefCell::new(None),
            seen: Cell::new(None),
            ahead: Cell::new(None),
            heading: RefCell::new(None),
        }
    }

    /// Takes over from whoever was bringing something into the view, which is at `y`.
    pub(crate) fn head(&self, y: f32) -> Heading {
        let heading = Heading(Rc::new(Cell::new(y)));
        *self.heading.borrow_mut() = Some(heading.clone());
        heading
    }

    /// Whether the view, at `y`, is where `heading` has it: not once another took over or anything but the layout moved the view.
    pub(crate) fn is_heading(&self, heading: &Heading, y: f32) -> bool {
        let current = self.heading.borrow();
        let holds = |current: &Heading| Rc::ptr_eq(&current.0, &heading.0);
        current.as_ref().is_some_and(holds) && heading.0.get() == y
    }

    /// Notes that the layout moved the view from `from` to `to`, which takes nothing brought into it anywhere else.
    pub(crate) fn laid_at(&self, from: f32, to: f32) {
        if let Some(heading) = &*self.heading.borrow()
            && heading.0.get() == from
        {
            heading.reach(to);
        }
    }

    pub(crate) fn hold_content(&self, content: NodeId) {
        self.content.set(Some(content));
    }

    /// Opens the view at `at`, unless it reopens at a kept place.
    pub(crate) fn open_at(&self, at: OpenAt) {
        if self.fresh && !self.opened.get() {
            *self.asked.borrow_mut() = Some(at);
        }
    }

    /// Whether the view has been laid out and opened, which is when an offset asked for can be reached.
    pub(crate) fn opened(&self) -> bool {
        self.opened.get()
    }

    /// The view is asked to go to the end before it is laid out: it opens there, kept place or not.
    pub(crate) fn open_at_end(&self) {
        *self.asked.borrow_mut() = Some(OpenAt::End);
        *self.heading.borrow_mut() = None;
    }

    /// Leaves the view where it is as it opens: something was brought into it before it was laid out.
    pub(crate) fn forget_opening(&self) {
        *self.asked.borrow_mut() = None;
    }

    /// Says whether the view follows its end at all, letting go of it where it no longer does.
    pub(crate) fn set_follows(&self, follows: bool) {
        self.follows.set(follows);
        if !follows {
            self.following.set_if_changed(false);
        }
    }

    pub(crate) fn follows(&self) -> bool {
        self.follows.get()
    }

    pub(crate) fn following(&self) -> RwSignal<bool> {
        self.following
    }

    /// Whether the view is at the end it follows, read without subscribing.
    pub(crate) fn is_following(&self) -> bool {
        self.follows.get() && self.following.peek()
    }

    /// Where a list put the view, from its change of items until the layout that brings: past the end of the content as it is still laid out, perhaps.
    pub(crate) fn ahead(&self) -> Option<f32> {
        self.ahead.get()
    }

    /// Follows the end again from where the view is now, or lets it go.
    pub(crate) fn settle_following(&self, down: Travel, y: f32) {
        if self.follows.get() && self.ahead.get() != Some(y) {
            self.following.set_if_changed(at_end(down, y));
        }
    }

    /// A hand is on the view, a finger, a pen, a button pressed in it or on its bar: content that arrives meanwhile does not move what the reader is holding, selecting or about to press.
    pub(crate) fn hold(&self, held: bool) {
        self.held.set(held);
    }

    /// Notes that `list` moved the view from `from` to `to` as its rows moved, which was no scroll of the reader's: an anchor inside it moved with them.
    pub(crate) fn carried(&self, list: NodeId, from: f32, to: f32) {
        self.laid_at(from, to);
        let Some(seen) = self.seen.get().filter(|seen| seen.offset_y == from) else {
            return;
        };
        self.seen.set(Some(Seen {
            offset_y: to,
            ..seen
        }));
        if let Some(anchor) = self.anchor.borrow_mut().as_mut()
            && let Some(rows) = anchor.boxes.iter().position(|at| at.node == list)
        {
            for inside in &mut anchor.boxes[..rows] {
                inside.top += to - from;
            }
        }
    }

    /// Takes for the anchor the row `list` keeps the view at `y` on, its box and where the layout to come starts it, or the list itself when that row is not built or the list leaves the view as it is.
    pub(crate) fn keep(&self, list: NodeId, row: Option<(NodeId, f32)>, y: f32) {
        let row = row.map(|(node, top)| Standing { node, top });
        *self.anchor.borrow_mut() = Some(Anchor {
            by_list: row.is_some(),
            boxes: row.into_iter().chain(self.boxes_from(list)).collect(),
        });
        self.seen.set(Some(Seen::now(y)));
        self.ahead.set(Some(y));
    }

    /// `node` and every box it is inside, innermost first out to the content, as they stand.
    fn boxes_from(&self, node: NodeId) -> impl Iterator<Item = Standing> {
        let content = self.content.get();
        std::iter::successors(Some(node), move |&at| match Some(at) == content {
            true => None,
            false => layout_reactive::parent(at),
        })
        .filter_map(Standing::of)
    }

    /// Keeps the row a list chose for the anchor, from where it stands now, while the view still shows it, or picks another box.
    fn stay_or_choose(&self, viewport: &ScrollViewport, view: Rect) {
        let chosen = self.anchor.borrow().as_ref().and_then(|anchor| {
            let row = anchor.boxes.first().filter(|_| anchor.by_list)?.node;
            let rect = layout_signal(row)?.peek();
            (!layout_reactive::peek_hidden(row) && shows(view, rect)).then_some(row)
        });
        let Some(row) = chosen else {
            return self.choose_anchor(viewport, view);
        };
        *self.anchor.borrow_mut() = Some(Anchor {
            boxes: self.boxes_from(row).collect(),
            by_list: true,
        });
        self.seen.set(Some(Seen::now(view.y)));
    }

    /// Picks the box whose top the view keeps where it is: the first one, in the order the content holds them, whose top edge is in the view, looking inside a box that runs across the top edge before going on past it; failing that, the outermost box across the top edge. Hidden, sticky and empty boxes are passed over. Against the offset as it is now, and the layout as it was last published.
    fn choose_anchor(&self, viewport: &ScrollViewport, view: Rect) {
        let Some(content) = self.content.get() else {
            return;
        };
        let mut across = None;
        let found = first_starting_in(content, view, &mut across).or(across);
        *self.anchor.borrow_mut() = found.map(|node| Anchor {
            boxes: self.boxes_from(node).collect(),
            by_list: false,
        });
        self.seen.set(Some(Seen::now(viewport.peek_offset().1)));
    }

    /// Where the view goes to keep its anchor where it was, once the content moved under it and nothing moved the view: an anchor taken down is followed by the innermost box around it still there. `None` while it stands still or is hidden, or the view is at the start, where a page is read from the top whatever arrives above, unless it is read from the end it follows.
    fn kept_offset(&self, down: Travel, y: f32) -> Option<f32> {
        let anchor = self.anchor.borrow();
        let (was, now) =
            (anchor.as_ref()?.boxes.iter()).find_map(|was| Some((was, Standing::of(was.node)?)))?;
        let at_start = down.along(y) <= 0.0 && !self.follows.get();
        if layout_reactive::peek_hidden(now.node) || at_start {
            return None;
        }
        let moved = now.top - was.top;
        (moved.abs() > f32::EPSILON).then(|| down.clamp(y + moved))
    }
}

fn shows(view: Rect, rect: Rect) -> bool {
    rect.width > 0.0
        && rect.height > 0.0
        && rect.x < view.x + view.width
        && rect.x + rect.width > view.x
        && rect.y < view.y + view.height
        && rect.y + rect.height > view.y
}

/// The first box under `node` whose top edge `view` shows, in the order the content holds them, looking inside each one that runs across the view's top edge; the outermost of those is left in `across`.
fn first_starting_in(node: NodeId, view: Rect, across: &mut Option<NodeId>) -> Option<NodeId> {
    for child in layout_reactive::children(node) {
        if layout_reactive::peek_display_none(child) || layout_reactive::is_sticky(child) {
            continue;
        }
        let Some(rect) = layout_signal(child).map(|rect| rect.peek()) else {
            continue;
        };
        if !shows(view, rect) {
            continue;
        }
        if rect.y >= view.y {
            return Some(child);
        }
        across.get_or_insert(child);
        if let Some(found) = first_starting_in(child, view, &mut None) {
            return Some(found);
        }
    }
    None
}

/// What a scroll does once a layout pass has published: opens where it was told, the first time; follows the end while it is at it; and otherwise keeps the box at the top of the view where it was when content above it grew, shrank, arrived or left, as long as nothing moved the view meanwhile, since a scroll the reader or the app made is where the view was meant to go.
pub(crate) fn after_layout(viewport: &ScrollViewport) {
    let place = viewport.place();
    let Some((_, down)) = viewport.placed_travels() else {
        return;
    };
    let rect = viewport.rect().peek();
    if !place.opened.replace(true) {
        let asked = place.asked.borrow_mut().take();
        if let Some(asked) = asked {
            open(viewport, asked);
        }
        let (x, y) = viewport.peek_offset();
        place.settle_following(down, y);
        place.choose_anchor(viewport, Rect::new(x, y, rect.width, rect.height));
        return;
    }
    let asked = place.asked.borrow_mut().take();
    if let Some(asked) = asked {
        open(viewport, asked);
    }
    let (x, y) = viewport.peek_offset();
    if place.ahead.take().is_some() {
        place.settle_following(down, y);
    }
    if place.is_following() {
        if !place.held.get() && !at_end(down, y) {
            viewport.command(x, down.end());
            place.laid_at(y, down.end());
        }
        *place.anchor.borrow_mut() = None;
        place.seen.set(None);
        return;
    }
    let now = Seen::now(y);
    match place.seen.get() {
        Some(seen) if seen == now => return,
        Some(seen)
            if Seen {
                passes: now.passes,
                ..seen
            } == now
                && !viewport.snaps() =>
        {
            if let Some(to) = place.kept_offset(down, y) {
                viewport.command(x, to);
                place.laid_at(y, to);
            }
            let y = viewport.peek_offset().1;
            place.stay_or_choose(viewport, Rect::new(x, y, rect.width, rect.height));
            return;
        }
        _ => {}
    }
    let (x, y) = viewport.peek_offset();
    place.choose_anchor(viewport, Rect::new(x, y, rect.width, rect.height));
}

fn open(viewport: &ScrollViewport, at: OpenAt) {
    match at {
        OpenAt::Start => {}
        OpenAt::End => viewport.scroll_to_end(),
        OpenAt::PageAnchor(name) => {
            if let Some(item) = crate::anchor_line::place_in(viewport, &name) {
                viewport.reveal_at_start(item);
            }
        }
    }
}
