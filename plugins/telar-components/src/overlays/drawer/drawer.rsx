[logic]
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::overlays::dialog::dialog::InitialFocus;
use crate::overlays::dialog::dialog_card::{DialogCardProps, dialog_card};
use crate::overlays::drawer::drawer_handle::{DrawerHandleProps, HandleReach, drawer_handle};
use crate::shared;
use crate::shared::openings::Openings;
use crate::shared::scrim::{Clear, Room};
use crate::shared::trigger::TriggerContext;
use telar::motion::{Animated, plays_instantly};
use telar::{
    Axis, BorderRadius, CloseCause, CloseRequest, Color, ControlSize, GestureVelocity,
    JustifyContent, Key, Landing, Modality, NamedKey, NodeId, NumericValue, OverlayOpen, Point,
    PressAway, ScaffoldPlace, Side, Size, batch, drag_start, focus::Step, peek_direction,
    pointer_position, scroll_takes_stroke, snap_landing, untrack, use_direction_at,
    use_theme_tokens,
};

/// A drawer's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the panel paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct DrawerTokens {
    /// Radius of the two corners away from the edge the panel is pinned to. `None` is the theme's `radius_dialog`.
    #[token(or = shared::radius_dialog)]
    pub radius: Option<f32>,
    /// Space between the panel's edge and its content, at the regular size, scaled with the drawer's own. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub pad: Option<f32>,
    /// How far a panel at the start or the end reaches in from its edge when the drawer names no extent, at the regular size, scaled with the drawer's own: a panel above or below is as tall as what it holds instead. `None` is 20 ems of the document's text.
    pub extent: Option<f32>,
    /// How much of the page a drawer always leaves in view past its far edge, so the page still reads beside it and a press there reaches it, or closes a modal drawer, at the regular size, scaled with the drawer's own. `None` is 4 ems of the document's text.
    pub peek: Option<f32>,
    /// Space between the panel and the window's edges, past the bars and the notch the system keeps there, at the regular size, scaled with the drawer's own. `None` is none: the panel is flush with the edge it is pinned to, its background reaching under the bars on every edge of the window it touches while what it holds keeps clear of them, and rounded only on the corners facing the page; any space floats it there, clear of the bars, rounded on every corner.
    pub inset: Option<f32>,
    /// The bar a drawer's grab handle draws. `None` is the theme's muted ink.
    #[token(or = shared::muted)]
    pub handle: Option<Color>,
}

impl DrawerTokens {
    /// How far the panel reaches in from its edge in a drawer of `size` whose call names no extent.
    pub fn extent(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.extent, 20.0)
    }

    /// How much of the page a drawer of `size` leaves in view past its far edge.
    pub fn peek(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.peek, 4.0)
    }

    /// How far a drawer of `size` stands from the window's edges.
    pub fn inset(&self, size: ControlSize) -> f32 {
        self.inset.map_or(0.0, |inset| inset * size.scale())
    }
}

/// `radius` on the two corners away from `edge`, the one the panel is pinned to.
fn inner_corners(edge: ScaffoldPlace, radius: f32) -> BorderRadius {
    let corner = |touching: [ScaffoldPlace; 2]| match touching.contains(&edge) {
        true => 0.0,
        false => radius,
    };
    BorderRadius {
        top_left: corner([ScaffoldPlace::Top, ScaffoldPlace::Left]),
        top_right: corner([ScaffoldPlace::Top, ScaffoldPlace::Right]),
        bottom_right: corner([ScaffoldPlace::Bottom, ScaffoldPlace::Right]),
        bottom_left: corner([ScaffoldPlace::Bottom, ScaffoldPlace::Left]),
    }
}

/// The side across the panel from `side`, the one that faces the page.
fn facing(side: Side) -> Side {
    match side {
        Side::Start => Side::End,
        Side::End => Side::Start,
        Side::Above => Side::Below,
        Side::Below => Side::Above,
    }
}

/// A place a drawer's panel rests at, by how large it is laid out there: where it opens, where a swipe settles it, and what the arrows on its [`handle`](DrawerProps::handle) step between. Resting at one, all of the panel is in view, its footer and the end of its body within reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawerSnap {
    /// That share of the room the window leaves the panel past the system's bars, above 0 and at most 1: of its height for a drawer above or below, of its width at the start or the end. Never so much that less than [`DrawerTokens::peek`] of the page is left in view.
    Fraction(f32),
    /// As large as it is laid out without snap points: as tall as what it holds above or below, its extent at the start or the end, or the extent the drawer names.
    Content,
}

/// `snaps` as a drawer rests at them, the whole panel alone where they name none, or the error the drawer is built with where one would show none of the window or more than all of it.
fn checked(snaps: &[DrawerSnap]) -> Result<Vec<DrawerSnap>, LayoutError> {
    let nowhere = snaps.iter().find_map(|snap| match snap {
        DrawerSnap::Fraction(share) if !(*share > 0.0 && *share <= 1.0) => Some(*share),
        _ => None,
    });
    match (nowhere, snaps.is_empty()) {
        (Some(share), _) => Err(LayoutError::Engine(format!(
            "drawer: a snap point of {share} of the window is no place to rest"
        ))),
        (None, true) => Ok(vec![DrawerSnap::Content]),
        (None, false) => Ok(snaps.to_vec()),
    }
}

/// Two places that close together are one: the arrows never step to a place that moves nothing.
const SAME_PLACE: f32 = 0.5;

/// Which of `rests`, the distances toward its edge a panel rests at from the most shown, it lands on when let go `pull` px toward its edge at `speed` px a second that way, or `None` where it goes away over the edge: where [`snap_landing`] lands it, as a scroll at its snap points lands, unless it was thrown on past the last place, or let go slower past the last place by the theme's [`motion_swipe_share`](telar::ThemeTokens::motion_swipe_share) of what that place shows of its `extent`.
fn landing(rests: &[f32], pull: f32, speed: f32, extent: f32) -> Option<usize> {
    match snap_landing(rests, pull, speed)? {
        Landing::Thrown(Some(at)) => Some(at),
        Landing::Thrown(None) if speed > 0.0 => None,
        Landing::Thrown(None) => Some(0),
        Landing::Dropped(at) => {
            let last = *rests.last()?;
            let away = pull - last > use_theme_tokens().motion_swipe_share() * (extent - last);
            (!away).then_some(at)
        }
    }
}

/// What the stroke in progress is to the panel.
enum Grip {
    Idle,
    /// The stroke went across the panel's way or into a scroll that takes it.
    Passed,
    Held(Stroke),
}

struct Stroke {
    /// How far toward its edge the panel stood as the stroke took hold of it.
    from: f32,
    /// How far toward the edge the pointer had traveled from the press when the stroke took hold, which the panel does not jump by.
    origin: f32,
    last: f32,
    velocity: GestureVelocity,
}

/// How a drawer's panel moves toward the edge it is pinned to and back: where it rests, how far past that a swipe holds it, and where letting go settles it.
///
/// Distances toward the edge are measured from where the place showing the most shows all of it. At rest the panel is laid out at its place; while a stroke holds it or it settles, it is laid out at the place showing the most and drawn toward its edge, and the layout follows it to its place in the frame it gets there.
pub(crate) struct Swipe {
    side: Side,
    snaps: Vec<DrawerSnap>,
    /// Which of `snaps` the panel rests at.
    rest: RwSignal<usize>,
    /// Whether the caller holds where it rests, so it opens there rather than at the first.
    bound: Cell<bool>,
    on_snapped_change: RefCell<Option<Handler<fn(usize)>>>,
    laid_at: RwSignal<DrawerSnap>,
    /// How far past the place it rests the panel stands, toward its edge: what a swipe moves, and a settle brings back to nothing.
    off: Animated<f32>,
    panel: RwSignal<Option<NodeId>>,
    /// The room the window leaves the panel, `None` until it has been laid out.
    window: Rc<dyn Fn() -> Option<Size>>,
    /// How far the panel reaches on under the system's inset on its edge, past the room it has.
    under: Rc<dyn Fn() -> f32>,
    /// How large the panel is laid out at a place, along the way it moves, what it reaches under its edge's inset included: `None` until that is known.
    fit: Rc<dyn Fn(DrawerSnap) -> Option<f32>>,
    dismiss: Handler<fn(CloseRequest)>,
    grip: RefCell<Grip>,
}

impl Swipe {
    /// The edge of the window the panel is pinned to, its side read in the direction of the place the drawer is declared, which the panel inherits; read reactively.
    fn edge(&self) -> ScaffoldPlace {
        let direction = self
            .panel
            .get()
            .map_or_else(peek_direction, use_direction_at);
        self.side.edge(direction)
    }

    fn across(&self) -> bool {
        matches!(self.edge(), ScaffoldPlace::Left | ScaffoldPlace::Right)
    }

    /// The sign of a move toward the edge, on the surface's x or y.
    fn outward(&self) -> f32 {
        match self.edge() {
            ScaffoldPlace::Right | ScaffoldPlace::Bottom => 1.0,
            _ => -1.0,
        }
    }

    fn along(&self, x: f32, y: f32) -> f32 {
        match self.across() {
            true => x,
            false => y,
        }
    }

    /// How large the panel is at the place showing the most.
    fn extent(&self) -> f32 {
        self.snaps
            .iter()
            .filter_map(|&snap| (self.fit)(snap))
            .fold(0.0, f32::max)
    }

    /// The place the panel rests at, read reactively.
    fn resting(&self) -> DrawerSnap {
        self.snaps[self.rest.get()]
    }

    fn pull_at(&self, snap: DrawerSnap) -> f32 {
        (self.fit)(snap).map_or(0.0, |shown| self.extent() - shown)
    }

    /// The places the panel rests at, from the one showing the most, with how far toward its edge each stands.
    fn rests(&self) -> Vec<(usize, f32)> {
        let extent = self.extent();
        let mut rests: Vec<(usize, f32)> = self
            .snaps
            .iter()
            .enumerate()
            .filter_map(|(at, &snap)| Some((at, extent - (self.fit)(snap)?)))
            .collect();
        rests.sort_by(|a, b| a.1.total_cmp(&b.1));
        rests.dedup_by(|later, kept| later.1 - kept.1 < SAME_PLACE);
        rests
    }

    /// How far toward its edge the panel stands now, read reactively.
    fn pull(&self) -> f32 {
        self.pull_at(self.resting()) + self.off.get()
    }

    fn pull_now(&self) -> f32 {
        untrack(|| self.pull())
    }

    /// The place the panel is laid out at, read reactively.
    pub(crate) fn laid_at(&self) -> DrawerSnap {
        self.laid_at.get()
    }

    /// How far the panel is drawn from where it is laid out, across and down the surface, read reactively.
    pub(crate) fn shift(&self) -> Point {
        let by = (self.pull() - self.pull_at(self.laid_at.get())) * self.outward();
        match self.across() {
            true => Point::new(by, 0.0),
            false => Point::new(0.0, by),
        }
    }

    /// Lays the panel out at the place showing the most, where it can be moved to any other without uncovering what is past its edge.
    fn spread(&self) {
        if let Some(&(most, _)) = untrack(|| self.rests()).first() {
            self.laid_at.set(self.snaps[most]);
        }
    }

    /// Lays the panel out at the place it rests once it has got there and nothing holds it, so its footer and the end of its body are within reach.
    fn arrived(&self) {
        if matches!(*self.grip.borrow(), Grip::Held(_)) {
            return;
        }
        let rest = self.snaps[self.rest.peek()];
        if self.laid_at.peek() != rest {
            self.laid_at.set(rest);
        }
    }

    /// [`arrived`](Self::arrived) each time the panel stops moving, read reactively: the layout takes over from the shift in the frame the settle ends.
    pub(crate) fn follow(&self) {
        self.off.get();
        untrack(|| {
            if self.off.is_settled() {
                self.arrived();
            }
        });
    }

    /// Puts the panel at the place it opens at, as it opens: the one the caller holds, or else the first of its places.
    pub(crate) fn reset(&self) {
        self.grip.replace(Grip::Idle);
        batch(|| {
            if !self.bound.get() {
                self.rest.set(0);
            }
            self.laid_at.set(self.snaps[self.rest.peek()]);
            self.off.jump(0.0);
        });
    }

    /// Whether a stroke pressed at `at` on the surface, `along` px down the panel's way and `across` px across it so far, is the panel's to move: not one going more across than along, nor one a scroll inside the panel takes.
    fn takes(&self, at: (f32, f32), along: f32, across: f32) -> bool {
        if across.abs() > along.abs() {
            return false;
        }
        let travel = match self.across() {
            true => (along, 0.0),
            false => (0.0, along),
        };
        !self
            .panel
            .peek()
            .is_some_and(|panel| scroll_takes_stroke(panel, at, travel))
    }

    /// Follows the pointer of the drag in progress across the surface, from where the stroke took hold of the panel, never further from the edge than the place showing the most nor past the edge. Read on the surface rather than in the panel's coordinates, which move as the panel is laid out anew under the stroke.
    pub(crate) fn drag(&self) {
        let (Some(start), Some(now)) = (drag_start(), pointer_position()) else {
            return;
        };
        let (dx, dy) = (now.0 - start.at_surface.0, now.1 - start.at_surface.1);
        let (along, across) = (self.along(dx, dy), self.along(dy, dx));
        let toward = along * self.outward();
        let (pull, took_hold) = {
            let mut grip = self.grip.borrow_mut();
            let took_hold = matches!(*grip, Grip::Idle);
            if took_hold {
                *grip = match self.takes(start.at_surface, along, across) {
                    true => Grip::Held(Stroke {
                        from: self.pull_now(),
                        origin: toward,
                        last: toward,
                        velocity: GestureVelocity::default(),
                    }),
                    false => Grip::Passed,
                };
            }
            let Grip::Held(stroke) = &mut *grip else {
                return;
            };
            stroke.velocity.record(toward - stroke.last);
            stroke.last = toward;
            (stroke.from + toward - stroke.origin, took_hold)
        };
        untrack(|| {
            batch(|| {
                if took_hold {
                    self.spread();
                }
                let pull = pull.clamp(0.0, self.extent());
                self.off
                    .jump(pull - self.pull_at(self.snaps[self.rest.peek()]));
            });
        });
    }

    /// Settles the panel where letting go of the stroke that held it lands it, or puts the drawer away, back where it rested when it is held open.
    pub(crate) fn let_go(&self) {
        let Grip::Held(mut stroke) = self.grip.replace(Grip::Idle) else {
            return;
        };
        let speed = stroke.velocity.take();
        untrack(|| {
            let pull = self.pull_now();
            let rests = self.rests();
            let pulls: Vec<f32> = rests.iter().map(|rest| rest.1).collect();
            match landing(&pulls, pull, speed, self.extent()) {
                Some(at) => self.settle(rests[at].0, pull, true),
                None => {
                    let request = CloseRequest::new(CloseCause::Swipe);
                    self.dismiss.run(request.clone());
                    if request.is_held() {
                        self.settle(self.rest.peek(), pull, false);
                    }
                }
            }
        });
    }

    /// Gives up the stroke that held the panel, which settles back where it rested.
    pub(crate) fn give_up(&self) {
        if let Grip::Held(_) = self.grip.replace(Grip::Idle) {
            untrack(|| self.settle(self.rest.peek(), self.pull_now(), false));
        }
    }

    /// Rests the panel at the place `at` of its snaps, moving it there from `from` px toward its edge over the theme's pace, or at once where motion plays instantly; `on_snapped_change` hears it where the `person` moved it to another place.
    fn settle(&self, at: usize, from: f32, person: bool) {
        let snap = self.snaps[at];
        let moved = self.rest.peek() != at;
        batch(|| {
            self.rest.set(at);
            self.off.jump(from - self.pull_at(snap));
            match plays_instantly() {
                true => {
                    self.off.jump(0.0);
                    self.laid_at.set(snap);
                }
                false => {
                    self.spread();
                    self.off.retarget(0.0);
                }
            }
        });
        if self.off.is_settled() {
            self.arrived();
        }
        let on_snapped_change = self.on_snapped_change.borrow().clone();
        if let (true, true, Some(on_snapped_change)) = (person, moved, on_snapped_change) {
            on_snapped_change.run(at);
        }
    }

    /// Keeps the place the panel rests at in `at`, which it opens at and moves to as it is written, and tells `on_snapped_change` each time the person moves it to another.
    pub(crate) fn bind(
        self: &Rc<Self>,
        at: Option<Binding<usize>>,
        on_snapped_change: Option<Handler<fn(usize)>>,
    ) {
        *self.on_snapped_change.borrow_mut() = on_snapped_change;
        let Some(at) = at else {
            return;
        };
        self.bound.set(true);
        let last = self.snaps.len() - 1;
        self.rest.set(at.peek().min(last));
        let swipe = Rc::clone(self);
        let asked = at.clone();
        effect(move || {
            let to = asked.get().min(last);
            untrack(|| {
                if to != swipe.rest.peek() {
                    swipe.settle(to, swipe.pull_now(), false);
                }
            });
        });
        let rest = self.rest;
        effect(move || {
            let now = rest.get();
            untrack(|| at.set_if_changed(now));
        });
    }

    /// How far the panel is open, from 0 with all of it past its edge to 1 at the place showing the most, read reactively.
    pub(crate) fn openness(&self) -> f32 {
        let extent = self.extent();
        if extent <= 0.0 {
            return 1.0;
        }
        (1.0 - self.pull() / extent).clamp(0.0, 1.0)
    }

    /// Rests the panel at the place beside the one it rests at, showing more of it or less, answering whether there was one.
    fn step(&self, more: bool) -> bool {
        untrack(|| {
            let rests = self.rests();
            let now = self.pull_at(self.snaps[self.rest.peek()]);
            let Some(at) = rests
                .iter()
                .position(|rest| (rest.1 - now).abs() < SAME_PLACE)
            else {
                return false;
            };
            let next = match more {
                true => at.checked_sub(1),
                false => Some(at + 1).filter(|next| *next < rests.len()),
            };
            next.map(|next| self.settle(rests[next].0, self.pull_now(), true))
                .is_some()
        })
    }

    /// What a reader's increment and decrement ask the handle for: more of the panel shown, or less.
    pub(crate) fn stepped(&self, direction: Step) -> bool {
        self.step(direction == Step::Increment)
    }

    /// The arrows on the handle: the one pointing away from the edge shows more of the panel and the one pointing at it less, Home rests it at the place showing the least and End at the one showing the most.
    pub(crate) fn key(&self, key: &Key) -> bool {
        let Key::Named(named) = key else {
            return false;
        };
        let (more, less) = match self.edge() {
            ScaffoldPlace::Bottom => (NamedKey::ArrowUp, NamedKey::ArrowDown),
            ScaffoldPlace::Top => (NamedKey::ArrowDown, NamedKey::ArrowUp),
            ScaffoldPlace::Left => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
            _ => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        };
        match named {
            named if *named == more => {
                self.step(true);
            }
            named if *named == less => {
                self.step(false);
            }
            NamedKey::Home | NamedKey::End => {
                let rests = untrack(|| self.rests());
                let at = match named {
                    NamedKey::End => rests.first(),
                    _ => rests.last(),
                };
                if let Some(&(at, _)) = at {
                    self.settle(at, self.pull_now(), true);
                }
            }
            _ => return false,
        }
        true
    }

    /// How much of the room the window leaves it the panel covers at the place it rests, out of 100, as a reader hears the handle: `None` before it is laid out.
    pub(crate) fn reading(&self) -> Option<NumericValue> {
        let window = (self.window)()?;
        let window = self.along(window.width, window.height);
        if window <= 0.0 {
            return None;
        }
        let shown = (self.fit)(self.resting())? - (self.under)();
        let share = (shown / window * 100.0).round();
        NumericValue::new(0.0..=100.0, f64::from(share.clamp(0.0, 100.0))).ok()
    }

    /// The way the handle is dragged: across the window for a drawer above or below.
    pub(crate) fn runs(&self) -> Axis {
        match self.across() {
            true => Axis::Vertical,
            false => Axis::Horizontal,
        }
    }
}

/// What a panel pinned to an edge of the window is laid out, rounded and moved by: a drawer's, and the sheet a panel opened from a control stands on while the surface is narrow.
///
/// It stands in the part of the window the system leaves to the app. Flush with its edge, its background reaches on under the system's bars and notch on every edge of the window it touches while what it holds keeps clear of them; floated off the edges by its tokens, it stands clear of them altogether.
pub(crate) struct Pinned {
    side: Side,
    size: ControlSize,
    extent: Option<f32>,
    tokens: Memo<DrawerTokens>,
    room: Room,
    whole: RwSignal<f32>,
    swipe: Rc<Swipe>,
}

impl Pinned {
    /// A panel of `size` pinned to the edge on `side`, reaching `extent` in where it names one, resting at `snaps`, already [`checked`], which a swipe that throws it away puts away with `dismiss`.
    pub(crate) fn new(
        side: Side,
        size: ControlSize,
        extent: Option<f32>,
        snaps: Vec<DrawerSnap>,
        dismiss: Handler<fn(CloseRequest)>,
    ) -> Rc<Self> {
        let tokens = memo(DrawerTokens::current);
        let room = Room::new();
        let whole = signal(0.0_f32);
        let panel: RwSignal<Option<NodeId>> = signal(None);
        let across = matches!(side, Side::Start | Side::End);
        let measured = move || room.measured(tokens.get().inset(size));
        let under = move || match tokens.get().inset(size) > 0.0 {
            true => 0.0,
            false => Clear::kept(panel.get()).on(side),
        };
        let fit = move |snap: DrawerSnap| -> Option<f32> {
            let room = measured().map(|room| match across {
                true => room.width,
                false => room.height,
            });
            let reach = match (snap, extent, across) {
                (DrawerSnap::Fraction(share), _, _) => share * room?,
                (DrawerSnap::Content, Some(extent), _) => extent,
                (DrawerSnap::Content, None, true) => tokens.get().extent(size),
                (DrawerSnap::Content, None, false) => {
                    Some(whole.get()).filter(|whole| *whole > 0.0)? - under()
                }
            };
            let peek = tokens.get().peek(size);
            Some(reach.min(room.map_or(f32::MAX, |room| (room - peek).max(0.0))) + under())
        };
        let swipe = Rc::new(Swipe {
            side,
            rest: signal(0),
            bound: Cell::new(false),
            on_snapped_change: RefCell::new(None),
            laid_at: signal(snaps[0]),
            snaps,
            off: Animated::new(0.0_f32, shared::motion::settling()),
            panel,
            window: Rc::new(measured),
            under: Rc::new(under),
            fit: Rc::new(fit),
            dismiss,
            grip: RefCell::new(Grip::Idle),
        });
        Rc::new(Self {
            side,
            size,
            extent,
            tokens,
            room,
            whole,
            swipe,
        })
    }

    fn across(&self) -> bool {
        matches!(self.side, Side::Start | Side::End)
    }

    /// How the panel moves and rests.
    pub(crate) fn swipe(&self) -> Rc<Swipe> {
        Rc::clone(&self.swipe)
    }

    /// The box covering the window behind the panel, whose node the room the panel has is read from.
    pub(crate) fn backdrop(&self) -> RwSignal<Option<NodeId>> {
        self.room.backdrop()
    }

    /// The panel's own box, whose node a stroke is asked about before the panel takes it.
    pub(crate) fn panel(&self) -> RwSignal<Option<NodeId>> {
        self.swipe.panel
    }

    /// Kept at how tall the panel is laid out to hold all it holds: what a panel above or below that names no extent rests at.
    pub(crate) fn whole(&self) -> RwSignal<f32> {
        self.whole
    }

    /// The side of the window it is pinned to.
    pub(crate) fn side(&self) -> Side {
        self.side
    }

    /// The space between the panel and the window's edges its tokens ask for, read reactively.
    fn inset(&self) -> f32 {
        self.tokens.get().inset(self.size)
    }

    /// How far in from each edge of the window the system keeps it, as the panel reads its start and end, read reactively.
    fn kept(&self) -> Clear {
        Clear::kept(self.swipe.panel.get())
    }

    /// The space between the panel and the window's edges, read reactively: none for a panel flush with its edge, and for one its tokens float off the edges, that much past the system's insets.
    pub(crate) fn margins(&self) -> Clear {
        match self.inset() > 0.0 {
            true => self.kept().plus(self.inset()),
            false => Clear::default(),
        }
    }

    /// The space the panel keeps between its edges and what it holds on top of its padding, read reactively: the system's inset on each edge of the window a panel flush with its edge reaches under, and none for one floated clear of them.
    pub(crate) fn clear(&self) -> Clear {
        match self.inset() > 0.0 {
            true => Clear::default(),
            false => self.kept().without(facing(self.side)),
        }
    }

    /// The space between the panel's edge and what it holds, the handle's lane included, read reactively.
    pub(crate) fn pad(&self) -> f32 {
        self.tokens.get().pad(self.size)
    }

    /// How wide the panel is laid out at the place it is laid out at, read reactively: `None` above or below, where it spans the edge.
    pub(crate) fn width(&self) -> Option<f32> {
        self.across()
            .then(|| (self.swipe.fit)(self.swipe.laid_at()))
            .flatten()
    }

    /// How tall the panel is laid out at the place it is laid out at, read reactively: `None` at the start or the end, where it spans the edge, and where it is as tall as what it holds.
    pub(crate) fn height(&self) -> Option<f32> {
        if self.across() {
            return None;
        }
        match (self.swipe.laid_at(), self.extent) {
            (DrawerSnap::Content, None) => None,
            (snap, _) => (self.swipe.fit)(snap),
        }
    }

    /// The tallest a panel above or below is laid out, leaving the peek of the page in view, read reactively.
    pub(crate) fn max_height(&self) -> Option<f32> {
        (!self.across()).then(|| {
            let room = self.room.inside(self.inset());
            (room.height - self.tokens.get().peek(self.size)).max(0.0) + (self.swipe.under)()
        })
    }

    /// The panel's corners, read reactively: the theme's dialog radius on those facing the page, or on every corner where its tokens inset it off the edges.
    pub(crate) fn corners(&self) -> BorderRadius {
        let radius = self.tokens.get().radius();
        match self.inset() > 0.0 {
            true => BorderRadius::all(radius),
            false => inner_corners(self.swipe.edge(), radius),
        }
    }

    /// The grab handle on the panel's open edge, `reach` saying what it is to the keyboard and a reader, named by `label` where it is heard.
    pub(crate) fn handle(
        self: &Rc<Self>,
        reach: HandleReach,
        label: Option<Reactive<String>>,
    ) -> Children {
        let pinned = Rc::clone(self);
        Children::one(move || {
            let clear = {
                let pinned = Rc::clone(&pinned);
                Reactive::of(move || pinned.clear())
            };
            drawer_handle(
                DrawerHandleProps::props()
                    .swipe(pinned.swipe())
                    .side(pinned.side)
                    .size(pinned.size)
                    .clear(clear)
                    .reach(reach)
                    .maybe_label(label.clone())
                    .build(),
            )
        })
    }
}

/// A panel pinned to an edge of the window over a scrim that dims the page, for what is worked on beside the page rather than answered before going on: a set of filters, the layers of a document, settings. It holds its `title` beside a Close, a `description` under them when it has one, its `header` when it has one, then its `children`, which scroll when the panel is too short for them, and last its `footer`; the header and the footer stay in view while the body scrolls. The panel spans the edge it is pinned to and is rounded only on the corners that face the page, or floats there rounded on every corner where its tokens inset it. One at the start or the end reaches its extent in; one above or below is as tall as what it holds. Either leaves some of the page in view. A modeless one (`modality`) draws no scrim and leaves the page usable beside it.
///
/// It is built each time it opens and taken out as it closes, so what it holds starts over on every open; what has to last from one opening to the next is held by the caller. It crosses in from its edge as it opens and back out over it as it closes, while its scrim fades in as far as the panel is open, at each of its snaps and as it is dragged. Close, Escape, Back or a press on the scrim closes it and runs `on_close`, while a press on the panel stays there, and once it has finished opening it runs `on_opened`; `close` can leave the Close out and `press_away` keep a press on the scrim from closing it; a modeless one has no scrim, a press on the page beside it goes to the page, and Escape and Back close it only while the keyboard is inside it or on the control that opened it. It takes the keyboard as it opens where its `initial_focus` says: onto the first control of its header, else of its body, else of its footer, else onto the panel itself, which shows no ring and which Tab leaves for the first control inside it, or onto the panel at once; a control inside marked `autofocus` takes it over either. A modal one keeps Tab inside it, while Tab walks out of a modeless one into the page and back; as it closes either gives the keyboard back to where it was, unless the keyboard went elsewhere meanwhile.
///
/// A drag or a swipe toward its edge, with a finger or the mouse, moves the panel with the pointer, and letting go puts the drawer away, running `on_close`, once the panel was pulled far enough or thrown fast enough, as the theme's `motion_swipe_share` and `motion_swipe_speed` say, and settles it back otherwise; the exit plays on from where the pointer left the panel. A stroke on a scroll inside the panel scrolls it instead, until the scroll has reached its end the way the stroke goes; a stroke more across the panel's way than along it leaves the panel where it is, and a control that takes a drag of its own, a slider or a field, keeps it. Its `snaps` are the places the panel rests at, which of them it rests at is bound through `snapped`, and its `handle` is a grip on its open edge.
///
/// It opens from the control in its `trigger` slot, when it has one, any control that joins it ([`TriggerMember`](crate::TriggerMember)), which it makes the control that opens it and gives the keyboard back to as it closes, or from its `open` alone.
///
/// A reader hears it as a dialog named by its `title` and described by its `description`, a modal one or one that leaves the page to be heard as its `modality` says, the Close as a button named by `close_label`, the handle as a splitter named by `handle_label` holding how much of the window the panel covers, and the control in its trigger as one that opens a dialog, expanded while it is open.
#[props(former(control = open, label = title, color = "amend its paint with `style:`"))]
pub struct Props {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the drawer itself change.
    #[props(some, into, default)]
    pub open: Option<OverlayOpen>,
    /// The drawer's heading, shown beside its Close, and its name to a reader.
    #[props(into)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline, [`HeadingLevel::One`] the page's own title.
    pub heading_level: HeadingLevel = HeadingLevel::Two,
    /// What the drawer is for, in a sentence: drawn quiet under its title, and what a reader hears the drawer described by. `None` (the default) draws and says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Which edge the panel is pinned to, [`Side::Start`] by default: the start and the end of a line follow the way the place the drawer is declared in reads, so a drawer at the end opens on the right of a left-to-right page and on the left of a right-to-left one or of a `dir:rtl` region.
    #[props(default = Side::Start)]
    pub side: Side,
    /// What the drawer does to the page while it is open. [`Modality::Modal`], the default, dims the page behind a scrim, takes every press on it, a press on the scrim closing the drawer unless its `press_away` holds, holds Tab inside the drawer and leaves a reader nothing else to hear. [`Modality::Modeless`] draws no scrim and leaves the page usable beside it: a press on the page reaches the page and leaves the drawer open, Tab walks out of the drawer into the page and back, the drawer's controls coming after the page's, and a reader still hears the page and hears the drawer as a dialog that is not modal. Either way it takes the keyboard as it opens, and Escape or Back closes it and gives the keyboard back; a modeless one hears them only while the keyboard is inside it or on the control that opened it, and leaves them to the page while the keyboard is anywhere else on it.
    #[props(default = Modality::Modal)]
    pub modality: Modality,
    /// How far the panel reaches in from its edge, in logical px: its width at the start or the end, its height above or below. Never so far that less than [`DrawerTokens::peek`] of the page is left in view. `None` (the default) is [`DrawerTokens::extent`] at the start or the end, and as tall as what it holds above or below. Either way it is the size of the [`DrawerSnap::Content`] place among its `snaps`.
    #[props(some, default)]
    pub extent: Option<f32>,
    /// The places the panel rests at, by how large it is laid out at each, in any order: it opens at the first, or at the one `snapped` holds, a swipe settles it at the nearest or, thrown, at the next one the way it went, one pulled past the place showing the least puts the drawer away, and the arrows on its `handle` step between them, each settle moving over the theme's pace, at once under reduced motion. Resting at one, the panel is laid out that large, its footer and the end of its body within reach; while a stroke holds it or it settles, it is drawn toward its edge from the largest, and laid out anew in the frame it arrives. A fraction that is not above 0 and at most 1 is an error when the drawer is built. Empty (the default) rests it whole, as [`DrawerSnap::Content`] alone does.
    #[props(default)]
    pub snaps: Vec<DrawerSnap>,
    /// Which of its `snaps` the panel rests at, counted in the order they are listed: written as the person settles it at another and as it comes to rest where a swipe or the handle takes it, and the panel moved to the one written there over the theme's pace, which is where it opens too. One past the last is the last. `None` (the default) holds its own, which opens at the first.
    #[props(some, into, default)]
    pub snapped: Option<Binding<usize>>,
    /// Run with the place among its `snaps` the person moved the panel to, by a swipe or its handle, as it comes to rest at another; a place written through `snapped` does not run it.
    #[props(some, default)]
    pub on_snapped_change: Option<Handler<fn(usize)>>,
    /// Draw a grab handle on the panel's open edge, the one facing the page: a bar dragged as the panel is, and a stop of its own for the keyboard, whose arrows step between the `snaps`, Home and End going to the places showing the least and the most. Off by default.
    #[props(default)]
    pub handle: bool,
    /// The handle's name to a reader. `None` (the default) uses the localized `telar_components.resize` message.
    #[props(some, into, default)]
    pub handle_label: Option<Reactive<String>>,
    /// How large the panel is drawn: its padding, gaps, Close, handle and, unless it names one, its extent, as [`ControlSize`] works them out. Its title is a heading, whose size is the text's, and its body is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Run as the drawer opens, however it was opened, before what it holds is built.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// Run as a person asks it to close, before it does, with what they did ([`CloseCause`](telar::CloseCause)): it closes once this returns unless this [holds](telar::CloseRequest::hold) it, for what closing would throw away. Held, it stays as it was, the keyboard inside it and a panel a swipe had moved back where it rested, and whoever holds its `open` closes it by writing it false, which is not asked about.
    #[props(some, default)]
    pub on_closing: Option<Handler<fn(CloseRequest)>>,
    /// Run when the drawer closes, however it closes: its Close, Escape, Back, a press on the scrim, a swipe that puts it away, or its `open` set false.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// Run each time the drawer has finished opening: once the panel has crossed in and rests where it opens, or as it is built where motion plays instantly. A drawer closed before it got there has not opened.
    #[props(some, default)]
    pub on_opened: Option<Handler>,
    /// Draw a Close beside the title. On by default; turned off, Escape, Back, a press on the scrim and a swipe still close it, for a drawer closed from its own `footer`, a "Done" there.
    pub close_button: bool = true,
    /// What a press on the scrim of a modal drawer does: [`PressAway::DismissesOnRelease`], the default, closes it and runs `on_close` once a press begun and let go on it is over; [`PressAway::Holds`] leaves it open, for what a stray press must not throw away, closed from its `footer`, its Close, a swipe, Escape or Back. A modeless drawer draws no scrim, and a press beside it reaches the page and leaves it open.
    pub press_away: PressAway = PressAway::DismissesOnRelease,
    /// Where the keyboard lands as the drawer opens: its first control, the default, or the panel itself. A control inside marked `autofocus` takes it over either.
    #[props(default)]
    pub initial_focus: InitialFocus,
    /// The name of the Close, drawn as a mark and named by these words to a reader and in its tooltip. `None` (the default) uses the localized `telar_components.close` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub close_label: Option<Reactive<String>>,
    /// Amends the paint of the panel — its **principal surface**. See [`telar::amend_surface`] for when a theme token or [`DrawerTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What opens the drawer: a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the drawer makes the control that opens it. Nothing by default, for a drawer its `open` opens.
    #[props(default)]
    pub trigger: Children,
    /// What stays put under the title while the body scrolls: a field that narrows the body, a switch between what it shows. Nothing by default.
    #[props(default)]
    pub header: Children,
    /// The drawer's body, under its title and its `header`.
    #[props(default)]
    pub children: Children,
    /// The actions that settle what the drawer holds, a row of [`button`](crate::button)s set at its end, under the body and out of its scroll. Nothing by default.
    #[props(default)]
    pub footer: Children,
}

let open = props.open.map_or_else(|| signal(false), OverlayOpen::state);
let anchor: RwSignal<Option<NodeId>> = signal(None);
let size = props.size;
let heading_level = props.heading_level;
let side = props.side;
let snaps = checked(&props.snaps)?;
let tokens = memo(DrawerTokens::current);
let openings = Openings::new(
    move || open.get(),
    props.on_open.clone(),
    props.on_close.clone(),
);
let dismiss = openings.closer(open, props.on_closing.clone());
let opener = TriggerContext::dialog(open, dismiss.clone());
let close = {
    let dismiss = dismiss.clone();
    Handler::from(move || dismiss.run(CloseRequest::new(CloseCause::CloseButton)))
};
let modality = props.modality;
let press_away = match modality {
    Modality::Modal => props.press_away,
    Modality::Modeless => modality.press_away(),
};
let scrim = move || match modality {
    Modality::Modal => shared::overlay(),
    Modality::Modeless => Color::TRANSPARENT,
};
let flow = match side {
    Side::Start | Side::End => Axis::Horizontal,
    Side::Above | Side::Below => Axis::Vertical,
};
let pinned = match side {
    Side::Start | Side::Above => JustifyContent::START,
    Side::End | Side::Below => JustifyContent::END,
};
let held = Pinned::new(side, size, props.extent, snaps, dismiss.clone());
let swipe = held.swipe();
swipe.bind(props.snapped.clone(), props.on_snapped_change.clone());
let backdrop = held.backdrop();
let panel = held.panel();
let whole = held.whole();
effect({
    let swipe = Rc::clone(&swipe);
    move || {
        if open.get() {
            untrack(|| swipe.reset());
        }
    }
});
effect({
    let swipe = Rc::clone(&swipe);
    move || swipe.follow()
});
let handle = match props.handle {
    true => held.handle(HandleReach::Splitter, props.handle_label.clone()),
    false => Children::default(),
};

[view]
col
    if props.trigger.is_handed()
        col track_node_id:anchor
            children props.trigger member_of:opener
    if openings.opened()
        overlay on_dismiss:(dismiss.clone()) modality:(modality) press_away:(press_away) owned_by:anchor
                axis:(flow) align:stretch justify:(pinned)
            col absolute:fill fill:(scrim()) opacity:(swipe.openness()) input_transparent track_node_id:backdrop presence:fade
            col track_node_id:panel input_opaque
                    min_width:0 min_height:0 margin_top:(held.margins().top) margin_bottom:(held.margins().bottom)
                    margin_start:(held.margins().start) margin_end:(held.margins().end)
                    width:(held.width()) height:(held.height()) max_height:(held.max_height())
                dialog_card title:props.title heading_level:heading_level description:props.description size:size
                        close_button:props.close_button initial_focus:props.initial_focus on_arrived:props.on_opened
                        pad:($tokens.pad(size)) clear:(held.clear()) corners:(held.corners())
                        on_close:close close_label:props.close_label style:props.style
                        header:props.header children:props.children footer:props.footer
                        handle:handle handle_last:(side == Side::Above) shift:(swipe.shift()) whole:whole
                        on_drag:(move |_x, _y| swipe.drag()) on_drag_end:(move |_x, _y| swipe.let_go())
                        on_drag_cancel:(move || swipe.give_up())
                        grow:1 shrink:1 min_width:0 min_height:0
                        presence:(shared::motion::crossing(side))
