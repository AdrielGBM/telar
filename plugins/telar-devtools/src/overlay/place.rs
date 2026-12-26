//! Where the stats stand: in the corner of the room they are shown in that the person chose, by dragging the badge or stepping it with Alt and an arrow, kept for the app across runs; stepped aside from whatever the app draws over that corner; and carried there over the theme's pace, at once under reduced motion.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use telar::motion::{Animated, Easing, plays_instantly, tween};
use telar::{
    AlignItems, Announcement, Chord, ChordModifiers, ConsumedKeys, GestureVelocity, Key, Memo,
    NamedKey, NodeId, Point, PreferenceStore, Rect, RwSignal, Size, chord_pressed, drag_start,
    effect, layout_signal, memo, pointer_position, signal, untrack, use_theme_tokens,
};

use super::Model;
use crate::strings::{
    self, CORNER_BOTTOM_LEFT, CORNER_BOTTOM_RIGHT, CORNER_TOP_LEFT, CORNER_TOP_RIGHT,
    MOVES_WITH_ALT,
};
use crate::workbench::WORKBENCH_GRID;

/// The key the corner the person chose is kept under, in the preference store of the process the overlay runs in.
fn corner_key() -> String {
    format!("{}.corner", crate::PREFERENCE_NAMESPACE)
}

/// A corner of the room the stats are shown in, which the overlay, always written left to right, names as it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

impl Corner {
    fn new(top: bool, left: bool) -> Self {
        match (top, left) {
            (true, true) => Self::TopLeft,
            (true, false) => Self::TopRight,
            (false, true) => Self::BottomLeft,
            (false, false) => Self::BottomRight,
        }
    }

    pub(crate) fn top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }

    pub(crate) fn left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    /// The other corner on the same top or bottom edge.
    fn beside(self) -> Self {
        Self::new(self.top(), !self.left())
    }

    /// How it is kept in the preference store.
    fn word(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        [
            Self::TopLeft,
            Self::TopRight,
            Self::BottomLeft,
            Self::BottomRight,
        ]
        .into_iter()
        .find(|corner| corner.word() == word)
    }

    /// The corner the person last chose for this app in `store`, or the bottom right where none was kept.
    pub(crate) fn kept_in(store: &dyn PreferenceStore) -> Self {
        store
            .get(&corner_key())
            .as_deref()
            .and_then(Self::from_word)
            .unwrap_or_default()
    }

    /// What a reader is told of it.
    pub(crate) fn name(self) -> String {
        strings::text(match self {
            Self::TopLeft => CORNER_TOP_LEFT,
            Self::TopRight => CORNER_TOP_RIGHT,
            Self::BottomLeft => CORNER_BOTTOM_LEFT,
            Self::BottomRight => CORNER_BOTTOM_RIGHT,
        })
    }
}

/// Keeps each corner `chosen` changes to in `store`, for the app's next run: under `cargo telar dev` the overlay outlives every reload, and the store outlives the session.
pub(crate) fn keep_corner(chosen: RwSignal<Corner>, store: Arc<dyn PreferenceStore>) {
    let kept = Cell::new(chosen.peek());
    effect(move || {
        let corner = chosen.get();
        if kept.replace(corner) != corner {
            store.set(&corner_key(), Some(corner.word()));
        }
    });
}

/// Where the overlay keeps the corner the person chose: the preference store the process installed, unless a test hands it one of its own.
#[derive(Clone, Copy)]
pub(crate) struct Keeping(fn() -> Arc<dyn PreferenceStore>);

impl Keeping {
    #[cfg(test)]
    pub(crate) fn in_store(store: fn() -> Arc<dyn PreferenceStore>) -> Self {
        Self(store)
    }

    pub(crate) fn store(self) -> Arc<dyn PreferenceStore> {
        (self.0)()
    }
}

impl Default for Keeping {
    fn default() -> Self {
        Self(telar::preference_store)
    }
}

/// Where the stats stand: in `corner`, lifted `lift` px off its top or bottom edge, past what covers it there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stand {
    pub corner: Corner,
    pub lift: f32,
}

impl Stand {
    fn at(corner: Corner) -> Self {
        Self { corner, lift: 0.0 }
    }

    /// How far the stats stand from the top of the room they are shown in: lifted off it in a corner at the top, and not held to it in one at the bottom.
    pub(crate) fn inset_top(self) -> Option<f32> {
        self.corner.top().then_some(WORKBENCH_GRID + self.lift)
    }

    /// How far they stand from the bottom.
    pub(crate) fn inset_bottom(self) -> Option<f32> {
        (!self.corner.top()).then_some(WORKBENCH_GRID + self.lift)
    }

    /// How far they stand from the start, the left of the overlay's left-to-right writing.
    pub(crate) fn inset_start(self) -> Option<f32> {
        self.corner.left().then_some(WORKBENCH_GRID)
    }

    /// How far they stand from the end.
    pub(crate) fn inset_end(self) -> Option<f32> {
        (!self.corner.left()).then_some(WORKBENCH_GRID)
    }

    /// Where the stats line up across the room: along the side of the corner they stand in.
    pub(crate) fn align(self) -> AlignItems {
        match self.corner.left() {
            true => AlignItems::FLEX_START,
            false => AlignItems::FLEX_END,
        }
    }

    /// Where a badge `badge` large stands in `room` at this stand.
    fn badge_in(self, room: Rect, badge: Size) -> Rect {
        let x = match self.corner.left() {
            true => room.x + WORKBENCH_GRID,
            false => room.x + room.width - WORKBENCH_GRID - badge.width,
        };
        let y = match self.corner.top() {
            true => room.y + WORKBENCH_GRID + self.lift,
            false => room.y + room.height - WORKBENCH_GRID - self.lift - badge.height,
        };
        Rect::new(x, y, badge.width, badge.height)
    }
}

/// Where a badge `badge` large stands in `room` when the person chose `chosen`, kept clear of the boxes the app draws over its page, `covered`: in that corner where nothing covers it, else in the other corner on the same edge, else lifted off the edge past what covers it, and in the chosen corner all the same where none of those is clear.
fn stand(chosen: Corner, covered: &[Rect], room: Rect, badge: Size) -> Stand {
    let clear = |stand: Stand| {
        let at = stand.badge_in(room, badge);
        !covered.iter().any(|drawn| at.overlaps(*drawn))
    };
    [Stand::at(chosen), Stand::at(chosen.beside())]
        .into_iter()
        .find(|stand| clear(*stand))
        .or_else(|| lifted(chosen, covered, room, badge))
        .unwrap_or(Stand::at(chosen))
}

/// `corner` lifted off its edge until nothing of `covered` covers the badge, or `None` where it would leave `room` first.
fn lifted(corner: Corner, covered: &[Rect], room: Rect, badge: Size) -> Option<Stand> {
    let mut stand = Stand::at(corner);
    // Each lift clears at least the box it was taken from, so this many always settle it.
    for _ in 0..=covered.len() {
        let at = stand.badge_in(room, badge);
        if at.y < room.y || at.y + at.height > room.y + room.height {
            return None;
        }
        let reach = covered
            .iter()
            .filter(|drawn| at.overlaps(**drawn))
            .map(|drawn| match corner.top() {
                true => drawn.y + drawn.height - room.y,
                false => room.y + room.height - drawn.y,
            })
            .reduce(f32::max);
        match reach {
            Some(reach) => stand.lift = reach,
            None => return Some(stand),
        }
    }
    None
}

/// A drag of the badge in progress.
struct Grip {
    /// Where the stats were drawn from their place as the stroke took hold of them.
    from: Point,
    /// How far the pointer had traveled from the press when the stroke took hold, which the stats do not jump by.
    origin: Point,
    last: Point,
    across: GestureVelocity,
    down: GestureVelocity,
}

/// The stats of one room: where they stand, how far from it they are drawn while a drag holds them or they settle, and what a reader was last told of a step.
pub(crate) struct Place {
    model: Model,
    room: RwSignal<Option<NodeId>>,
    badge: RwSignal<Option<NodeId>>,
    stand: Memo<Stand>,
    offset: Animated<Point>,
    grip: RefCell<Option<Grip>>,
    said: RwSignal<Announcement>,
    /// How fast a let-go badge has to be going to carry on to the corner it is thrown toward, read from the theme as the stats are built.
    fling: f32,
}

impl Place {
    /// The place of stats shown in the box `room` names once it is built, whose badge is the box `badge` names.
    pub(crate) fn new(
        model: Model,
        room: RwSignal<Option<NodeId>>,
        badge: RwSignal<Option<NodeId>>,
    ) -> Rc<Self> {
        let tokens = untrack(use_theme_tokens);
        let laid = move |node: RwSignal<Option<NodeId>>| {
            node.get().and_then(layout_signal).map(|rect| rect.get())
        };
        let badge_size = memo(move || laid(badge).map(|rect| Size::new(rect.width, rect.height)));
        let stand = memo(move || standing(model, model.corner.get(), laid(room), badge_size.get()));
        let offset = Animated::new(
            Point::new(0.0, 0.0),
            tween(tokens.motion_long(), Easing::EaseOut),
        );
        follow_layout(badge, stand, offset);
        Rc::new(Self {
            model,
            room,
            badge,
            stand,
            offset,
            grip: RefCell::new(None),
            said: signal(Announcement::default()),
            fling: tokens.motion_swipe_speed(),
        })
    }

    /// Where the stats stand, read reactively.
    pub(crate) fn stand(&self) -> Stand {
        self.stand.get()
    }

    /// How far from their place the stats are drawn, read reactively.
    pub(crate) fn offset(&self) -> Point {
        self.offset.get()
    }

    /// What the badge says after its name: the corner it stands in, and how to move it.
    pub(crate) fn description(&self) -> String {
        strings::text_with(MOVES_WITH_ALT, &self.stand().corner.name())
    }

    /// What a reader was last told of a step, read reactively.
    pub(crate) fn said(&self) -> Announcement {
        self.said.get()
    }

    /// The chords the badge keeps while it has focus: those that press it, and Alt with an arrow, which steps it.
    pub(crate) fn kept_keys() -> ConsumedKeys {
        ConsumedKeys::ACTIVATION.with(ConsumedKeys::ARROWS.chord(ChordModifiers::ALT))
    }

    /// Where the stats stand when the person has chosen `chosen`, against the room and the badge as they are laid out now.
    fn stand_for(&self, chosen: Corner) -> Stand {
        let badge = self
            .laid(self.badge)
            .map(|rect| Size::new(rect.width, rect.height));
        standing(self.model, chosen, self.laid(self.room), badge)
    }

    fn laid(&self, node: RwSignal<Option<NodeId>>) -> Option<Rect> {
        node.peek().and_then(layout_signal).map(|rect| rect.peek())
    }

    /// Follows the pointer of the drag in progress across the surface, from where the stroke took hold of the badge.
    pub(crate) fn drag(&self) {
        let (Some(start), Some(now)) = (drag_start(), pointer_position()) else {
            return;
        };
        let moved = Point::new(now.0 - start.at_surface.0, now.1 - start.at_surface.1);
        let at = {
            let mut grip = self.grip.borrow_mut();
            let grip = grip.get_or_insert_with(|| Grip {
                from: untrack(|| self.offset.get()),
                origin: moved,
                last: moved,
                across: GestureVelocity::default(),
                down: GestureVelocity::default(),
            });
            grip.across.record(moved.x - grip.last.x);
            grip.down.record(moved.y - grip.last.y);
            grip.last = moved;
            Point::new(
                grip.from.x + moved.x - grip.origin.x,
                grip.from.y + moved.y - grip.origin.y,
            )
        };
        untrack(|| self.offset.jump(at));
    }

    /// Settles the stats in the corner letting go of the badge lands them in: the one they are thrown toward along each way they are going as fast as the theme's swipe, and the nearest along any other.
    pub(crate) fn let_go(&self) {
        let Some(mut grip) = self.grip.take() else {
            return;
        };
        let speed = Point::new(grip.across.take(), grip.down.take());
        untrack(|| {
            let (Some(room), Some(badge)) = (self.laid(self.room), self.laid(self.badge)) else {
                return;
            };
            let off = self.offset.get();
            let center = Point::new(
                badge.x + badge.width / 2.0 + off.x,
                badge.y + badge.height / 2.0 + off.y,
            );
            let toward_start = |speed: f32, at: f32, middle: f32| match speed {
                speed if speed >= self.fling => false,
                speed if speed <= -self.fling => true,
                _ => at < middle,
            };
            let corner = Corner::new(
                toward_start(speed.y, center.y, room.y + room.height / 2.0),
                toward_start(speed.x, center.x, room.x + room.width / 2.0),
            );
            self.settle();
            self.model.corner.set_if_changed(corner);
        });
    }

    /// Gives up the drag in progress, the stats going back to where they stand.
    pub(crate) fn give_up(&self) {
        if self.grip.take().is_some() {
            untrack(|| self.settle());
        }
    }

    fn settle(&self) {
        match plays_instantly() {
            true => self.offset.jump(Point::new(0.0, 0.0)),
            false => self.offset.retarget(Point::new(0.0, 0.0)),
        }
    }

    /// Alt with an arrow steps the stats to the corner that way, and tells a reader the corner they stand in after it, or still stand in where the step had nowhere to go.
    pub(crate) fn key(&self, key: &Key) -> bool {
        let alt = |named| chord_pressed(&Chord::new(Key::Named(named)).with_alt(), key);
        let shown = untrack(|| self.stand()).corner;
        let to = if alt(NamedKey::ArrowLeft) {
            Corner::new(shown.top(), true)
        } else if alt(NamedKey::ArrowRight) {
            Corner::new(shown.top(), false)
        } else if alt(NamedKey::ArrowUp) {
            Corner::new(true, shown.left())
        } else if alt(NamedKey::ArrowDown) {
            Corner::new(false, shown.left())
        } else {
            return false;
        };
        if to != shown {
            self.model.corner.set_if_changed(to);
        }
        // Read from the choice itself: the stand follows it only once the dispatch's batch lets go.
        let now = untrack(|| self.stand_for(to)).corner;
        self.said.update(|said| said.say(now.name()));
        true
    }
}

/// [`stand`] in `room` for a badge `badge` large, and in the chosen corner itself until both are laid out.
fn standing(model: Model, chosen: Corner, room: Option<Rect>, badge: Option<Size>) -> Stand {
    match (room, badge) {
        (Some(room), Some(badge)) => model
            .overlaid
            .with(|covered| stand(chosen, covered, room, badge)),
        _ => Stand::at(chosen),
    }
}

/// Draws the stats from where they were to their new stand each time the stand changes, by the distance layout moved the badge, at once where motion plays instantly. A move of the badge the stand did not make, a resized window or a wider reading, is not played.
fn follow_layout(badge: RwSignal<Option<NodeId>>, stand: Memo<Stand>, offset: Animated<Point>) {
    let last: Cell<Option<(Stand, Point)>> = Cell::new(None);
    effect(move || {
        let Some(rect) = badge.get().and_then(layout_signal).map(|rect| rect.get()) else {
            return;
        };
        let stand = stand.get();
        let at = Point::new(rect.x, rect.y);
        let Some((was, was_at)) = last.get() else {
            last.set(Some((stand, at)));
            return;
        };
        // The stand changes before layout moves the badge: it is the move that is played, against the stand it was laid out for.
        if was_at == at {
            return;
        }
        last.set(Some((stand, at)));
        if was != stand && !plays_instantly() {
            untrack(|| offset.displace(Point::new(was_at.x - at.x, was_at.y - at.y)));
        }
    });
}

#[cfg(test)]
#[path = "place.test.rs"]
mod tests;
