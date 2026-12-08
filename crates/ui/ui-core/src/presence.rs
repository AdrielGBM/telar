//! Keeping a node mounted while it leaves. A box declares how it arrives and leaves with [`StyledContainer::presence`](crate::StyledContainer::presence); a host that builds and takes out what it holds as state changes — a view's `if`, `match` and `for` regions, each row of a [`ReactiveList`](crate::ReactiveList), a [`Presence`] — opens a [`Departure`] around each build, which every box built there declares its exit to, and takes the build out only once those exits have played. A mount lives in its box's owner, so it goes when the box is disposed; the host watches departures with [`watch_exits`] and disposes each build once its exits have settled, making the animation's own settling the timer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use geometry_core::{Rect, Transform};
use layout_core::{LayoutError, LayoutStyle, NodeId};
use motion_core::{Animated, Easing, Tween, plays_instantly, tween};
use platform_core::Event;
use reactive_core::{OwnerId, ReadSignal, RwSignal, current_owner, effect, on_cleanup, signal};
use ui_tree::{Component, EventResult, RenderNode};

use crate::context::{mark_dirty, new_container, set_children, set_display, track_layout};
use crate::input_region::InputHandle;
use crate::layout_item::{BuildPass, Child, LayoutItem, dispose_child};
use crate::pointer::dispatch_container_event;
use crate::serial::Serial;
use crate::surface::{ENTER_MS, Edge, slide_matrix};

reactive_core::surface_local! {
    /// Per surface, because what a host waits on before unmapping is its own window's exits.
    slot EXITS: RwSignal<usize> = signal(0);
    access with_exits, with_exits_ref;
    context ExitsContext;
}

/// How many nodes on the active surface are still playing their exit; a window may unmap once this reads 0.
pub fn exits_in_flight() -> ReadSignal<usize> {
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

/// How a box arrives and leaves: it fades, and optionally slides in from an edge, over one tween that the exit plays in reverse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transition {
    slide: Option<(Edge, f32)>,
    tween: Tween,
}

impl Transition {
    /// Fades in and out. A zero-length tween means no animation: the box appears and goes at once.
    pub fn fade(tween: Tween) -> Self {
        Self { slide: None, tween }
    }

    /// Fades while traveling `distance` px in from `edge`, and back out toward it.
    pub fn slide(edge: Edge, distance: f32, tween: Tween) -> Self {
        Self {
            slide: Some((edge, distance)),
            tween,
        }
    }

    /// How long either half takes.
    pub fn duration(&self) -> Duration {
        self.tween.duration
    }

    fn frame(&self, progress: f32) -> (Transform, f32) {
        let p = progress.clamp(0.0, 1.0);
        let matrix = self.slide.map_or(Transform::IDENTITY, |(edge, distance)| {
            slide_matrix(edge, distance * (1.0 - p))
        });
        (matrix, p)
    }
}

impl Default for Transition {
    /// The surface transition's timing, faded.
    fn default() -> Self {
        Self::fade(tween(Duration::from_millis(ENTER_MS), Easing::EaseOut))
    }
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
        let animates = entering && !transition.tween.duration.is_zero() && !plays_instantly();
        // Built away from its goal and retargeted, because an `Animated` born settled never registers with the ticker and nothing would schedule the frames that carry it in.
        let progress = Animated::new(if animates { 0.0 } else { 1.0 }, transition.tween);
        progress.retarget(1.0);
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
        if self.transition.tween.duration.is_zero()
            || plays_instantly()
            || self.progress.read().peek() <= 0.0
        {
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
        self.progress.retarget(1.0);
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
    pub(crate) fn slides(&self) -> bool {
        self.transition.slide.is_some()
    }

    /// The transform and opacity to draw the box with, subscribing the caller to the progress.
    pub(crate) fn frame(&self) -> (Transform, f32) {
        if !self.progress.is_alive() {
            return (Transform::IDENTITY, 1.0);
        }
        self.transition.frame(self.progress.get())
    }

    pub(crate) fn frame_now(&self) -> (Transform, f32) {
        if !self.progress.is_alive() {
            return (Transform::IDENTITY, 1.0);
        }
        self.transition.frame(self.progress.read().peek())
    }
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

/// The exits one build of a host waits on before the host takes out what that build made: the [`Mount`] of every box built in it that declares how it leaves, those inside the regions nested in it included. Provided to the build, where such a box finds it; a host nested in the build opens a departure of its own around what it builds, which hands what is declared there on to this one as well, so the whole build plays out as it goes.
#[derive(Clone)]
pub(crate) struct Departure(Rc<DepartureState>);

struct DepartureState {
    entering: bool,
    parent: Option<Departure>,
    mounts: RefCell<Vec<Mount>>,
    leaving: RwSignal<bool>,
    owner: Option<OwnerId>,
    /// What the build handed its host, shut to input and to readers once it first leaves.
    handed: RefCell<Vec<NodeId>>,
    hold: RefCell<Option<InputHandle>>,
}

impl Departure {
    /// Opens a departure around the build running under the current owner. `entering` says whether that build is shown after its host was, so the boxes it declares play their entrance, as they do in a build nested in one that enters.
    pub(crate) fn open(entering: bool) -> Self {
        let parent = Self::current();
        let departure = Self(Rc::new(DepartureState {
            entering: entering || parent.as_ref().is_some_and(Self::entering),
            parent,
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

    /// The departure around the build running now, if a host opened one.
    pub(crate) fn current() -> Option<Self> {
        services_core::try_inject::<Self>()
    }

    pub(crate) fn entering(&self) -> bool {
        self.0.entering
    }

    pub(crate) fn declare(&self, mount: Mount) {
        let mut mounts = self.0.mounts.borrow_mut();
        mounts.retain(Mount::is_alive);
        mounts.push(mount);
        drop(mounts);
        if let Some(parent) = &self.0.parent {
            parent.declare(mount);
        }
    }

    /// Names `nodes` as what the build handed its host, which a pointer, Tab and a reader pass over from the moment the build starts leaving.
    pub(crate) fn hands(&self, nodes: impl IntoIterator<Item = NodeId>) {
        self.0.handed.borrow_mut().extend(nodes);
    }

    fn withdraw(&self) {
        if self.0.hold.borrow().is_some() {
            return;
        }
        let leaving = self.0.leaving;
        let gone = move || leaving.try_get().unwrap_or(false);
        let nodes = self.0.handed.borrow().clone();
        let input = reactive_core::with_owner(self.0.owner, || {
            let mut input = InputHandle::new();
            for &node in &nodes {
                input.gate(node, Some(Rc::new(gone)), None);
                crate::annotation::withdrawn_while(node, gone);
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

    /// Takes every exit back from wherever it had got to.
    pub(crate) fn come_back(&self) {
        if !self.is_leaving_now() {
            return;
        }
        self.0.leaving.set(false);
        for mount in self.live_mounts() {
            mount.come_back();
        }
    }

    fn live_mounts(&self) -> Vec<Mount> {
        self.0
            .mounts
            .borrow()
            .iter()
            .copied()
            .filter(Mount::is_alive)
            .collect()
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

type Build = Rc<dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>>;

struct PresenceState {
    node: NodeId,
    child: Option<(Child, Departure)>,
}

/// A child mounted while `visible` holds and, where the boxes it is built of declare an exit with [`StyledContainer::presence`](crate::StyledContainer::presence), for as long as those exits take after, then removed — `SurfaceTransition`'s enter and leave, for a node inside a tree rather than a whole surface. From the moment it starts leaving the child takes no input and is told to no reader, so what is under it answers at once; shown again mid-exit it turns back from where it had got to, as the same node with the same state.
pub struct Presence {
    node: NodeId,
    rect: RwSignal<Rect>,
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
        let node = new_container(style, &[])?;
        let rect = track_layout(node).expect("presence container is registered");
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
