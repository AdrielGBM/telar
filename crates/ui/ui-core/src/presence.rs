//! Keeping a node mounted while it leaves. A box declares how it arrives and leaves with [`StyledContainer::presence`](crate::StyledContainer::presence); a host that builds and takes out what it holds as state changes — a view's `if`, `match` and `for` regions, each row of a [`ReactiveList`](crate::ReactiveList), a [`Presence`] — opens a [`Departure`] around each build, which every box built there declares its exit to, and takes the build out only once those exits have played. A mount lives in its box's owner, so it goes when the box is disposed; the host watches departures with [`watch_exits`] and disposes each build once its exits have settled, making the animation's own settling the timer.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use geometry_core::{Rect, Transform};
use layout_core::{LayoutError, LayoutStyle, NodeId, Occupancy};
use motion_core::{Animated, Easing, Tween, plays_instantly, tween};
use platform_core::Event;
use reactive_core::{
    OwnerId, ReadSignal, RwSignal, current_owner, effect, on_cleanup, signal, untrack,
};
use services_core::{AsService, Provided};
use theme_core::use_theme_tokens;
use ui_tree::{Component, EventResult, RenderNode};

use crate::KeptHandler;
use crate::context::{
    layout_signal, mark_dirty, new_container_holding, set_children, set_display, set_layout_style,
};
use crate::input_region::InputHandle;
use crate::layout_item::{BuildPass, Child, LayoutItem, dispose_child};
use crate::overlay::Side;
use crate::pointer::dispatch_container_event;
use crate::serial::Serial;
use crate::surface::{ScaffoldPlace, slide_matrix};

reactive_core::surface_local! {
    /// Per surface, because what a host waits on before unmapping is its own window's exits.
    slot EXITS: RwSignal<usize> = signal(0);
    access with_exits, with_exits_ref;
    context ExitsContext;
}

/// How many nodes on the active surface are still playing their exit; a window may unmap once this reads 0.
pub fn exits_in_flight_signal() -> ReadSignal<usize> {
    with_exits_ref(|exits| exits.read_only())
}

pub(crate) fn reset_exits() {
    let exits = with_exits_ref(|exits| *exits);
    if exits.is_alive() {
        exits.set(0);
    } else {
        with_exits(|exits| *exits = reactive_core::in_surface_world(|| signal(0)));
    }
}

/// How a box arrives and leaves, over one tween that the exit plays in reverse: it fades and travels, grows or opens in as it arrives, and goes back the way it came as it leaves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transition {
    travel: Travel,
    leaves_fading: bool,
    by_its_own_host: bool,
    tween: Tween,
}

/// What a box does as it comes and goes besides fading, or in place of it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Travel {
    Still,
    Slide(ScaffoldPlace, f32),
    Emerge(f32),
    Cross(Side),
    Zoom(f32),
    Collapse,
}

impl Transition {
    /// Fades in and out. A zero-length tween means no animation: the box appears and goes at once.
    pub fn fade(tween: Tween) -> Self {
        Self::playing(Travel::Still, tween)
    }

    /// Fades while traveling `distance` px in from `edge`, and back out toward it.
    pub fn slide(edge: ScaffoldPlace, distance: f32, tween: Tween) -> Self {
        Self::playing(Travel::Slide(edge, distance), tween)
    }

    /// Fades while traveling `distance` px out of the target an `anchored:` box is set beside, from whichever side of it the box was set on, and back into it as it leaves; a box set beside nothing only fades.
    pub fn emerge(distance: f32, tween: Tween) -> Self {
        Self::playing(Travel::Emerge(distance), tween)
    }

    /// Fades while traveling in across its own width or height from `side` of the window, its start and end read the way the box itself reads, and back out over it as it leaves: a panel pinned to that side.
    pub fn cross(side: Side, tween: Tween) -> Self {
        Self::playing(Travel::Cross(side), tween)
    }

    /// Fades while growing from `from` of its size about its middle, and shrinks back to it as it leaves.
    pub fn zoom(from: f32, tween: Tween) -> Self {
        Self::playing(Travel::Zoom(from), tween)
    }

    /// Opens from no height to the height it takes and shuts back to none, what it holds laid out whole and cut off past the share shown, so the boxes after it move along as it does; it does not fade. The page is laid out again on every frame it plays.
    pub fn collapse(tween: Tween) -> Self {
        Self::playing(Travel::Collapse, tween)
    }

    /// The same arrival, leaving by fading where it stands rather than going back the way it came.
    pub fn leaves_fading(self) -> Self {
        Self {
            leaves_fading: true,
            ..self
        }
    }

    /// The same transition, played only as the host nearest the box shows it or takes it out: a host further out that comes or goes takes the box along as it stands, and waits for nothing of it.
    pub fn by_its_own_host(self) -> Self {
        Self {
            by_its_own_host: true,
            ..self
        }
    }

    /// How long either half takes.
    pub fn duration(&self) -> Duration {
        self.tween.duration
    }

    fn playing(travel: Travel, tween: Tween) -> Self {
        Self {
            travel,
            leaves_fading: false,
            by_its_own_host: false,
            tween,
        }
    }

    fn frame(&self, progress: f32, leaving: bool, stance: Stance) -> (Transform, f32) {
        let p = progress.clamp(0.0, 1.0);
        let away = 1.0 - p;
        let travel = match leaving && self.leaves_fading {
            true => Travel::Still,
            false => self.travel,
        };
        let rect = stance.rect;
        let matrix = match travel {
            Travel::Still | Travel::Collapse => Transform::IDENTITY,
            Travel::Slide(edge, distance) => slide_matrix(edge, distance * away),
            Travel::Emerge(distance) => stance.facing.map_or(Transform::IDENTITY, |edge| {
                slide_matrix(edge, distance * away)
            }),
            Travel::Cross(side) => {
                let edge = side.edge(stance.direction);
                slide_matrix(edge, extent_toward(edge, rect) * away)
            }
            Travel::Zoom(from) => {
                let scale = from + (1.0 - from) * p;
                Transform::scale_around(
                    scale,
                    scale,
                    rect.x + rect.width / 2.0,
                    rect.y + rect.height / 2.0,
                )
            }
        };
        let opacity = match self.travel {
            Travel::Collapse => 1.0,
            _ => p,
        };
        (matrix, opacity)
    }
}

/// How far a box crosses to stand wholly past `edge` of where it rests.
fn extent_toward(edge: ScaffoldPlace, rect: Rect) -> f32 {
    match edge {
        ScaffoldPlace::Top | ScaffoldPlace::Bottom => rect.height,
        ScaffoldPlace::Left | ScaffoldPlace::Right => rect.width,
        ScaffoldPlace::Center => 0.0,
    }
}

impl Default for Transition {
    /// A fade over the theme's medium pace as it is when the box is built: what `presence:fade` declares.
    fn default() -> Self {
        let pace = reactive_core::untrack(|| use_theme_tokens().motion_medium());
        Self::fade(tween(pace, Easing::EaseOut))
    }
}

/// Where a box is drawn, which how it comes and goes is worked out from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stance {
    /// Its laid-out rect, where its own transform moves it.
    pub(crate) rect: Rect,
    /// The side of it that faces the target it is set beside, when it is set beside one.
    pub(crate) facing: Option<ScaffoldPlace>,
    /// The way the box reads, which the start and the end of a side it crosses from are read in.
    pub(crate) direction: i18n_core::Direction,
}

/// One box's arrival and departure. Created under the box's owner, so its state and the exit it counts are released with the box however it goes.
#[derive(Clone, Copy)]
pub(crate) struct Mount {
    transition: Transition,
    progress: Animated<f32>,
    leaving: RwSignal<bool>,
    /// The counter this mount's exit was added to, taken when the exit is taken back. Kept rather than looked up again, because the box may be disposed while another surface is active.
    counted: RwSignal<Option<RwSignal<usize>>>,
}

impl Mount {
    /// A mount that plays its entrance when `entering`, and starts settled otherwise or while animations play instantly.
    pub(crate) fn new(transition: Transition, entering: bool) -> Self {
        let animates = entering && !plays_nothing(&transition);
        // Built away from its goal and retargeted, because an `Animated` born settled never registers with the ticker and nothing would schedule the frames that carry it in.
        let progress = Animated::new(if animates { 0.0 } else { 1.0 }, transition.tween);
        progress.retarget(1.0);
        Self::following(transition, progress)
    }

    /// A mount playing `progress`, which the mounts of other boxes may play too: the rows of one run of a list, which open and shut as one. It lives in the owner it is created under, so a run made under an owner of its own takes its mounts with it once it has played.
    pub(crate) fn following(transition: Transition, progress: Animated<f32>) -> Self {
        let mount = Self {
            transition,
            progress,
            leaving: signal(false),
            counted: signal(None),
        };
        on_cleanup(move || mount.uncount());
        mount
    }

    /// Starts the exit, answering whether there is one to wait for. `false` means there is nothing to play, or animations play instantly, and the caller removes the box now.
    pub(crate) fn leave(&self) -> bool {
        if plays_nothing(&self.transition) || self.progress.read().peek() <= 0.0 {
            return false;
        }
        if !self.leaving.peek() {
            self.leaving.set(true);
            let exits = with_exits_ref(|exits| *exits);
            exits.update(|n| *n += 1);
            self.counted.set(Some(exits));
        }
        self.progress.retarget(0.0);
        true
    }

    /// Takes the exit back from wherever it had got to.
    pub(crate) fn come_back(&self) {
        if !self.leaving.peek() {
            return;
        }
        self.leaving.set(false);
        self.uncount();
        self.arrive();
    }

    /// Puts the box where it stands before it arrives, at once: a box built hidden, which plays its entrance the first time it is shown.
    pub(crate) fn rest_away(&self) {
        self.progress.jump(0.0);
    }

    /// Plays the entrance from wherever the box stands, or puts it in place at once where nothing is played. A box on its way out is left to [`come_back`](Self::come_back).
    pub(crate) fn arrive(&self) {
        if self.leaving.peek() {
            return;
        }
        match plays_nothing(&self.transition) {
            true => self.progress.jump(1.0),
            false => self.progress.retarget(1.0),
        }
    }

    /// Runs `arrived` each time the entrance has played to its end, or at once where the box starts in place: never while the box is on its way out.
    pub(crate) fn tell_arrival(&self, arrived: KeptHandler) {
        let (progress, leaving) = (self.progress, self.leaving);
        let told = Cell::new(false);
        effect(move || {
            let there =
                progress.get() >= 1.0 && !leaving.get() && untrack(|| progress.is_settled());
            if there && !told.replace(true) {
                untrack(|| arrived.run());
            }
            if !there {
                told.set(false);
            }
        });
    }

    /// The exit has played and the box is kept: it stops holding the surface's exits up.
    pub(crate) fn rest(&self) {
        self.uncount();
    }

    fn uncount(&self) {
        if !self.counted.is_alive() {
            return;
        }
        let Some(exits) = self.counted.peek() else {
            return;
        };
        self.counted.set(None);
        if exits.is_alive() {
            exits.update(|n| *n = n.saturating_sub(1));
        }
    }

    fn is_alive(&self) -> bool {
        self.leaving.is_alive()
    }

    /// Reactive, and `false` once the mount has been freed.
    pub(crate) fn is_leaving(&self) -> bool {
        self.leaving.try_get().unwrap_or(false)
    }

    /// Whether the box ever moves as it comes and goes, so its pointer has to follow where it is drawn.
    pub(crate) fn moves(&self) -> bool {
        !matches!(self.transition.travel, Travel::Still | Travel::Collapse)
    }

    /// Whether the box travels out of the target it is set beside, so where it is drawn has to know which side of it that is.
    pub(crate) fn emerges(&self) -> bool {
        matches!(self.transition.travel, Travel::Emerge(_))
    }

    /// Whether the box opens and shuts its height as it comes and goes.
    pub(crate) fn collapses(&self) -> bool {
        matches!(self.transition.travel, Travel::Collapse)
    }

    /// The share of its height a box that [`collapses`](Self::collapses) is laid out at now, `None` once it is open; subscribes the caller to the progress.
    pub(crate) fn height_share(&self) -> Option<f32> {
        if !self.collapses() || !self.progress.is_alive() {
            return None;
        }
        let at = self.progress.get();
        (at < 1.0).then_some(at.max(0.0))
    }

    /// The transform and opacity to draw the box with where it stands as `stance` says, subscribing the caller to the progress.
    pub(crate) fn frame(&self, stance: Stance) -> (Transform, f32) {
        if !self.progress.is_alive() {
            return (Transform::IDENTITY, 1.0);
        }
        self.transition
            .frame(self.progress.get(), self.is_leaving(), stance)
    }

    pub(crate) fn frame_now(&self, stance: Stance) -> (Transform, f32) {
        if !self.progress.is_alive() {
            return (Transform::IDENTITY, 1.0);
        }
        let leaving = self.leaving.is_alive() && self.leaving.peek();
        self.transition
            .frame(self.progress.read().peek(), leaving, stance)
    }
}

/// Whether `transition` plays at all now: not when it takes no time, nor while animations play instantly.
fn plays_nothing(transition: &Transition) -> bool {
    transition.tween.duration.is_zero() || plays_instantly()
}

/// What a host waits on before it takes out something it holds, read by [`watch_exits`].
pub(crate) trait Exit {
    /// Whether the exit has played to its end. Reactive over the progress, so a watcher re-runs on every frame of the exit.
    fn has_left(&self) -> bool;
}

impl Exit for Mount {
    fn has_left(&self) -> bool {
        let at = self.progress.get();
        self.leaving.get() && at <= 0.0 && self.progress.is_settled()
    }
}

/// The exits one build of a host waits on before the host takes out what that build made: the [`Mount`] of every box built in it that declares how it leaves, those inside the regions nested in it included. Provided to the build, where such a box finds it; a host nested in the build opens a departure of its own around what it builds, which hands what is declared there on to this one as well, so the whole build plays out as it goes. A layer drawn apart from the flow, as an overlay is, hands what it declares to the host that shows and hides it and no further (see [`on_own_layer`]).
#[derive(Clone)]
pub(crate) struct Departure(Rc<DepartureState>);

impl Provided for Departure {
    type Kind = AsService;
}

struct DepartureState {
    entering: bool,
    /// Whether the host nearest what is declared here is showing it after it was shown itself, whatever the hosts around that one do.
    host_enters: bool,
    parent: Option<Departure>,
    /// Whether what is declared here is waited on by the parent alone, not handed further out.
    stops_at_parent: bool,
    mounts: RefCell<Vec<Declared>>,
    leaving: RwSignal<bool>,
    owner: Option<OwnerId>,
    /// What the build handed its host, shut to input and to readers once it first leaves.
    handed: RefCell<Vec<NodeId>>,
    hold: RefCell<Option<InputHandle>>,
}

/// A mount a departure waits on, and the departure of the build that declared it, the innermost one around its box.
struct Declared {
    mount: Mount,
    by: Weak<DepartureState>,
}

impl Declared {
    /// Whether a build that waits on the mount is on its way out.
    fn is_leaving(&self) -> bool {
        self.by
            .upgrade()
            .is_some_and(|by| Departure(by).waiting().any(Departure::is_leaving_now))
    }
}

impl Departure {
    /// Opens a departure around the build running under the current owner. `entering` says whether that build is shown after its host was, so the boxes it declares play their entrance, as they do in a build nested in one that enters.
    pub(crate) fn open(entering: bool) -> Self {
        let parent = Self::current();
        let departure = Self(Rc::new(DepartureState {
            entering: entering || parent.as_ref().is_some_and(|parent| parent.0.entering),
            host_enters: entering,
            parent,
            stops_at_parent: false,
            mounts: RefCell::default(),
            leaving: signal(false),
            owner: current_owner(),
            handed: RefCell::default(),
            hold: RefCell::default(),
        }));
        // The build's owner is fresh, so it has provided nothing yet.
        let _ = services_core::provide(departure.clone());
        departure
    }

    /// A departure of one box that is shown and hidden in place rather than built and taken out: its own `mount`, and `node` as what it shuts to input and to readers while it leaves. Provided to nothing, so what is built under the box declares its exits to whatever host holds the box.
    pub(crate) fn of_box(node: NodeId, mount: Mount) -> Self {
        let departure = Self(Rc::new(DepartureState {
            entering: false,
            host_enters: false,
            parent: None,
            stops_at_parent: false,
            mounts: RefCell::default(),
            leaving: signal(false),
            owner: current_owner(),
            handed: RefCell::new(vec![node]),
            hold: RefCell::default(),
        }));
        departure.declare(mount);
        departure
    }

    /// The departure around the build running now, if a host opened one.
    pub(crate) fn current() -> Option<Self> {
        services_core::use_service::<Self>()
    }

    /// Whether a box built here that declares `transition` plays its entrance.
    pub(crate) fn enters(&self, transition: &Transition) -> bool {
        match transition.by_its_own_host {
            true => self.0.host_enters,
            false => self.0.entering,
        }
    }

    /// Whether `other` is this same departure.
    pub(crate) fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn declare(&self, mount: Mount) {
        let hosts = match mount.transition.by_its_own_host {
            true => 1 + usize::from(self.0.stops_at_parent),
            false => usize::MAX,
        };
        for departure in self.waiting().take(hosts) {
            let mut mounts = departure.0.mounts.borrow_mut();
            mounts.retain(|declared| declared.mount.is_alive());
            mounts.push(Declared {
                mount,
                by: Rc::downgrade(&self.0),
            });
        }
    }

    /// The departures that wait on what is declared to this one, inside out: itself and those around it, up to the holder of a layer drawn apart from the flow.
    fn waiting(&self) -> impl Iterator<Item = &Self> {
        let mut next = Some(self);
        let mut at_holder = false;
        std::iter::from_fn(move || {
            let departure = next?;
            next = departure.0.parent.as_ref().filter(|_| !at_holder);
            at_holder = departure.0.stops_at_parent;
            Some(departure)
        })
    }

    /// Names `nodes` as what the build handed its host, which a pointer, Tab and a reader pass over from the moment the build starts leaving.
    pub(crate) fn hands(&self, nodes: impl IntoIterator<Item = NodeId>) {
        self.0.handed.borrow_mut().extend(nodes);
    }

    /// Shuts what the build handed its host to input and to readers for as long as it, or a build around it, is on its way out.
    pub(crate) fn withdraw(&self) {
        if self.0.hold.borrow().is_some() {
            return;
        }
        let leaving: Rc<[RwSignal<bool>]> = self.outward().map(|around| around.0.leaving).collect();
        let gone = move || {
            leaving
                .iter()
                .any(|leaving| leaving.try_get().unwrap_or(false))
        };
        let nodes = self.0.handed.borrow().clone();
        let input = reactive_core::with_owner(self.0.owner, || {
            let mut input = InputHandle::new();
            for &node in &nodes {
                input.gate(node, Some(Rc::new(gone.clone())), None);
                crate::annotation::withdrawn_while(node, gone.clone());
            }
            input
        });
        *self.0.hold.borrow_mut() = Some(input);
    }

    /// Starts every exit declared in the build, answering whether there is one to wait for. `false` means there is nothing to play, or animations play instantly, and the host takes the build out now.
    pub(crate) fn leave(&self) -> bool {
        let mut plays = false;
        for mount in self.live_mounts() {
            plays |= mount.leave();
        }
        if plays && !self.0.leaving.peek() {
            self.withdraw();
            self.0.leaving.set(true);
        }
        plays
    }

    /// The exits have played and the host keeps what was built: they stop holding the surface up, and turn back from where they stand once it is shown again.
    pub(crate) fn rest(&self) {
        for mount in self.live_mounts() {
            mount.rest();
        }
    }

    /// Takes every exit back from wherever it had got to, but for those of what is on its way out for a reason of its own: a build inside this one that left before it, or this one inside another still leaving.
    pub(crate) fn come_back(&self) {
        if !self.is_leaving_now() {
            return;
        }
        self.0.leaving.set(false);
        let back: Vec<Mount> = self
            .0
            .mounts
            .borrow()
            .iter()
            .filter(|declared| declared.mount.is_alive() && !declared.is_leaving())
            .map(|declared| declared.mount)
            .collect();
        for mount in back {
            mount.come_back();
        }
    }

    fn live_mounts(&self) -> Vec<Mount> {
        self.0
            .mounts
            .borrow()
            .iter()
            .map(|declared| declared.mount)
            .filter(Mount::is_alive)
            .collect()
    }

    /// This departure and each one around it, inside out.
    fn outward(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |departure| departure.0.parent.as_ref())
    }

    /// Whether this build, or one around it, is on its way out.
    pub(crate) fn is_withdrawn_now(&self) -> bool {
        self.outward().any(Self::is_leaving_now)
    }

    /// Reactive, and `false` once the build has been freed.
    pub(crate) fn is_leaving(&self) -> bool {
        self.0.leaving.try_get().unwrap_or(false)
    }

    pub(crate) fn is_leaving_now(&self) -> bool {
        self.0.leaving.is_alive() && self.0.leaving.peek()
    }
}

impl Exit for Departure {
    /// A box that had nothing left to play when the build started leaving, or that was freed since, holds nothing up.
    fn has_left(&self) -> bool {
        self.is_leaving()
            && self
                .live_mounts()
                .iter()
                .filter(|mount| mount.is_leaving())
                .all(Exit::has_left)
    }
}

/// Watches what a host holds on its way out and hands back, by the id the host gave it, each one whose exit has finished. `leaving` must read whatever the host bumps when it starts a new exit, so the watcher subscribes to that exit's progress.
pub(crate) fn watch_exits<E: Exit>(
    leaving: impl Fn() -> Vec<(u64, E)> + 'static,
    finished: impl Fn(Vec<u64>) + 'static,
) {
    effect(move || {
        let done: Vec<u64> = leaving()
            .into_iter()
            .filter(|(_, exit)| exit.has_left())
            .map(|(id, _)| id)
            .collect();
        if !done.is_empty() {
            finished(done);
        }
    });
}

/// Keeps a box at the style its `shown:` declares, as [`style_follows`](crate::style_follows) does, and plays the box's presence as that style shows and hides it once [`play`](Self::play) is given one, whichever the box declared first.
pub(crate) struct ShownFollower(Rc<Following>);

struct Following {
    node: NodeId,
    declared: RefCell<Option<LayoutStyle>>,
    played: RefCell<Option<Played>>,
}

#[derive(Clone)]
struct Played {
    mount: Mount,
    departure: Departure,
    held: RwSignal<bool>,
}

impl ShownFollower {
    /// Restyles `node` with `style` now, and again whenever a signal it read changes.
    pub(crate) fn new(node: NodeId, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        let following = Rc::new(Following {
            node,
            declared: RefCell::default(),
            played: RefCell::default(),
        });
        {
            let following = Rc::clone(&following);
            effect(move || following.declare(style()));
        }
        Self(following)
    }

    /// Plays `mount` as the style shows and hides the box from now on: declared hidden, the box stays in flow, drawn and inert, until `mount` has played its exit; declared shown again, it plays its entrance, or turns back from wherever its exit had got to. A box hidden as `mount` is given plays its entrance the first time it is shown.
    pub(crate) fn play(&self, mount: Mount) {
        let following = &self.0;
        if following
            .declared
            .borrow()
            .as_ref()
            .is_some_and(|style| !style.is_shown())
        {
            mount.rest_away();
        }
        let played = Played {
            mount,
            departure: Departure::of_box(following.node, mount),
            held: signal(false),
        };
        *following.played.borrow_mut() = Some(played.clone());
        let following = Rc::clone(following);
        effect(move || {
            if played.held.get() && played.departure.has_left() {
                played.departure.rest();
                played.held.set(false);
                following.restyle(false);
            }
        });
    }
}

impl Following {
    fn declare(&self, style: LayoutStyle) {
        let played = self.played.borrow().clone();
        let holds = played
            .as_ref()
            .is_some_and(|played| match style.is_shown() {
                true => {
                    played.departure.come_back();
                    played.mount.arrive();
                    false
                }
                false => played.departure.leave(),
            });
        *self.declared.borrow_mut() = Some(style);
        if let Some(played) = played {
            played.held.set(holds);
        }
        self.restyle(holds);
    }

    fn restyle(&self, holds: bool) {
        let Some(style) = self.declared.borrow().clone() else {
            return;
        };
        set_layout_style(self.node, if holds { style.shown(true) } else { style });
    }
}

type Build = Rc<dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>>;

struct PresenceState {
    node: NodeId,
    child: Option<(Child, Departure)>,
}

/// A child mounted while `visible` holds and, where the boxes it is built of declare an exit with [`StyledContainer::presence`](crate::StyledContainer::presence), for as long as those exits take after, then removed — `SurfaceTransition`'s enter and leave, for a node inside a tree rather than a whole surface. From the moment it starts leaving the child takes no input and is told to no reader, so what is under it answers at once; shown again mid-exit it turns back from where it had got to, as the same node with the same state.
pub struct Presence {
    node: NodeId,
    rect: ReadSignal<Rect>,
    state: Rc<RefCell<PresenceState>>,
    version: RwSignal<u64>,
}

impl Presence {
    /// A presence laid out as a column around its child.
    pub fn new(
        visible: impl Fn() -> bool + 'static,
        child: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<Self, LayoutError> {
        Self::with_style(LayoutStyle::new().flex_column(), visible, child)
    }

    /// [`new`](Self::new) with the presence's own node laid out by `style`. The node takes no space while nothing is mounted.
    pub fn with_style(
        style: LayoutStyle,
        visible: impl Fn() -> bool + 'static,
        child: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<Self, LayoutError> {
        let node = new_container_holding(Occupancy::One, style, &[])?;
        let rect = layout_signal(node).expect("presence container is registered");
        let state = Rc::new(RefCell::new(PresenceState { node, child: None }));
        let version = signal(0u64);
        let mounted = signal(0u64);
        let build: Build = Rc::new(child);

        let shown = Rc::clone(&state);
        let initial = Cell::new(true);
        let serial = Serial::new();
        effect(move || {
            let show = visible();
            let entering = !initial.replace(false);
            serial.run((show, entering), |(show, entering)| {
                let changed = if show {
                    appear(&shown, &build, entering, mounted)
                } else {
                    disappear(&shown)
                };
                if changed {
                    version.update(|v| *v = v.wrapping_add(1));
                }
            });
        });

        let watched = Rc::clone(&state);
        let removed = Rc::clone(&state);
        watch_exits(
            move || {
                mounted.get();
                watched
                    .borrow()
                    .child
                    .as_ref()
                    .map(|(_, departure)| vec![(0, departure.clone())])
                    .unwrap_or_default()
            },
            move |_| {
                if unmount(&removed) {
                    version.update(|v| *v = v.wrapping_add(1));
                }
            },
        );

        Ok(Self {
            node,
            rect,
            state,
            version,
        })
    }

    /// Whether a child is mounted, including one on its way out.
    pub fn is_mounted(&self) -> bool {
        self.state.borrow().child.is_some()
    }
}

fn appear(
    state: &Rc<RefCell<PresenceState>>,
    build: &Build,
    entering: bool,
    mounted: RwSignal<u64>,
) -> bool {
    let held = state
        .borrow()
        .child
        .as_ref()
        .map(|(_, departure)| departure.clone());
    if let Some(departure) = held {
        departure.come_back();
        return false;
    }
    // A build that fails frees what it created, nodes and owner both, as it unwinds.
    let mut pass = BuildPass::start();
    let opened = RefCell::new(None);
    let child = pass
        .build_child(|| {
            let departure = Departure::open(entering);
            let built = build()?;
            departure.hands([built.layout_node()]);
            *opened.borrow_mut() = Some(departure);
            Ok(built)
        })
        .expect("presence child build");
    pass.keep();
    let departure = opened.into_inner().expect("the build opened its departure");
    let node = {
        let mut st = state.borrow_mut();
        let node = st.node;
        let _ = set_children(node, &[child.node()]);
        st.child = Some((child, departure));
        node
    };
    set_display(node, true);
    mark_dirty(node).ok();
    mounted.update(|m| *m = m.wrapping_add(1));
    true
}

fn disappear(state: &Rc<RefCell<PresenceState>>) -> bool {
    let departure = state
        .borrow()
        .child
        .as_ref()
        .map(|(_, departure)| departure.clone());
    match departure {
        Some(departure) if departure.leave() => false,
        Some(_) => unmount(state),
        None => {
            let node = state.borrow().node;
            set_display(node, false);
            false
        }
    }
}

fn unmount(state: &Rc<RefCell<PresenceState>>) -> bool {
    let (node, child) = {
        let mut st = state.borrow_mut();
        (st.node, st.child.take())
    };
    let Some((child, _)) = child else {
        return false;
    };
    let _ = set_children(node, &[]);
    set_display(node, false);
    mark_dirty(node).ok();
    dispose_child(&child);
    true
}

impl LayoutItem for Presence {
    fn layout_node(&self) -> NodeId {
        self.node
    }

    fn occludes(&self) -> bool {
        let st = self.state.borrow();
        st.child.as_ref().is_some_and(|(child, departure)| {
            !departure.is_leaving_now() && child.item.try_borrow().is_ok_and(|item| item.occludes())
        })
    }
}

impl Component for Presence {
    fn view(&self) -> RenderNode {
        self.version.get();
        let _ = self.rect.get();
        let st = self.state.borrow();
        let Some((child, _)) = st.child.as_ref() else {
            return RenderNode::Empty;
        };
        crate::element::wrap(self.node, RenderNode::group([child.boundary()]))
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        // A snapshot, because the child's own handler may hide it, and the exit writes this state while the dispatch is under way.
        let mut children: Vec<Child> = self
            .state
            .borrow()
            .child
            .iter()
            .map(|(child, _)| child.clone())
            .collect();
        dispatch_container_event(&mut children, event)
    }

    fn debug_name(&self) -> &'static str {
        "Presence"
    }
}

#[cfg(test)]
#[path = "presence.test.rs"]
mod tests;

#[cfg(test)]
#[path = "presence.shown.test.rs"]
mod shown;

#[cfg(test)]
#[path = "presence.transition.test.rs"]
mod transition;

/// Builds `build`, the content of a layer drawn apart from the flow, as an overlay's is, so that what it declares is waited on only by the host that shows and hides the layer: a host further out takes out what it holds without leaving it standing while the layer fades, as a row taken out of a list does not wait on the hint over one of its buttons.
pub(crate) fn on_own_layer<T>(build: impl FnOnce() -> T) -> T {
    if let Some(holder) = Departure::current() {
        let layer = Departure(Rc::new(DepartureState {
            entering: holder.0.entering,
            host_enters: holder.0.host_enters,
            parent: Some(holder.clone()),
            stops_at_parent: true,
            mounts: RefCell::default(),
            leaving: holder.0.leaving,
            owner: current_owner(),
            handed: RefCell::default(),
            hold: RefCell::default(),
        }));
        let _ = services_core::provide(layer);
    }
    build()
}
