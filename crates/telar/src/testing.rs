//! What a test needs to use an interface and to say what it shows, once instead of once per repository.
//!
//! An application is tested with a [`Visitor`], which starts it as a window would, finds a control by its role and its name, and does what a person does with it.
//!
//! Under it are the parts a component's own test is written with, where the exact event or the middle of an animation is what matters: mount a tree at a size, find the text in it, and decide whether something actually drew. The last one is the one that goes wrong quietly — an icon-only widget draws a `Path` and no box, so a "did this render?" check that counts boxes reports it blank on a machine where it renders perfectly.
//!
//! The events such a test drives a tree with live here too — a press, a release, a key — with [`route`], which hands one to the tree the way the runner does, and [`advance_time`], which lets a timer's wait pass.
//!
//! A wasm test that renders into a real document, to read it back the way a browser's own tooling would, draws through `DomRenderer` measuring with `CanvasTextMetrics`.

#[cfg(feature = "headless")]
mod application_run;
#[cfg(feature = "headless")]
mod picture;
mod query;
mod stage;
mod target;
mod visitor;

use std::ops::{Deref, DerefMut};
use std::time::Duration;

use geometry_core::Rect;
use renderer_core::DrawCommand;
use renderer_core::culling::{FontMetrics, command_visual_rect};
use renderer_core::dirty::FrameDiff;
use ui_core::{ComponentList, LayoutItem, OwnedBuild, WindowRoot};

use crate::{
    Delivery, Event, Key, LayoutStyle, ModifiersState, NamedKey, NodeId, PointerButton,
    PointerSource, PressCount,
};

pub use platform_headless::{
    FingerStep, HeadlessPlatform, HeadlessSeat, KeyStep, PointerStep, SeatStep,
};
pub use reactive_core::{
    advance_clock, live_cell_count, live_owner_count, live_signal_count, reset_runtime,
    reset_timers,
};
#[cfg(all(feature = "web-dom", target_arch = "wasm32"))]
pub use renderer_dom::{CanvasTextMetrics, DomRenderer};
#[cfg(feature = "hardware")]
pub use renderer_hardware::testing::skip_without_gpu;
pub use services_core::Scope;
pub use ui_core::{live_node_count, reset_keyboard};
pub use ui_tree::set_element_capture;

pub use crate::inspect::{Frame, FrameAccess};
#[cfg(feature = "headless")]
pub use picture::Picture;
pub use query::{Query, by_role, by_text};
pub use visitor::{
    CaughtFailures, DRAG_SPEED, ExpectedValue, FLING_SPEED, POINT_SPEED, PlayError, PlayResult,
    PlayStep, TASK_ROUNDS, Visitor,
};

/// Where a surface is repainted going from the frame `old` to the frame `new`, in window space: the regions the renderers' shared diff damages, a scroll's whole clip where the change inside it only scrolled, and nothing where nothing visible changed.
///
/// The same diff the software presenter reports to the compositor, before it is rounded out to whole pixels, so a test can say "this change repaints only that box" of a tree it built without a window.
pub fn damage(new: &[DrawCommand], old: &[DrawCommand]) -> Vec<Rect> {
    let metrics = FontMetrics::default();
    let change = FrameDiff::default().compare(new, old, None, |command, matrix| {
        command_visual_rect(command, matrix, &metrics)
    });
    match change.scroll {
        Some(scroll) => std::iter::once(scroll.scroll_clip)
            .chain(scroll.extra_dirty)
            .collect(),
        None => change.damage.into_vec(),
    }
}

/// Builds content with `build` and mounts it as the runner mounts what [`App::root`](crate::App::root) returns, laid out against a `width`×`height` window on a surface that size. The tree is [`scoped`] as the runner's is: dropping it stops everything its build started and frees its layout nodes, so a test drops one tree before it resets the layout runtime for the next.
pub fn mount<L: LayoutItem + 'static>(
    build: impl FnOnce() -> L,
    width: u32,
    height: u32,
) -> Scoped<ComponentList> {
    ui_core::set_surface_size(geometry_core::Size::new(width as f32, height as f32));
    let mut tree =
        scoped(|| crate::batch(|| ComponentList::new(WindowRoot::new(Box::new(build())))));
    crate::batch(|| tree.on_event(&platform_core::Event::WindowResized { width, height }));
    tree
}

/// What [`scoped`] built, holding everything that build made: dropping it drops the value, then stops every effect the build started and frees the layout nodes it created, as the runner frees a tree it replaces.
#[must_use = "dropping it frees what the build made"]
pub struct Scoped<T> {
    value: T,
    _build: OwnedBuild,
}

/// Runs `build` under an owner of its own, recording the layout nodes it creates, for what a test builds without mounting it as a tree: a widget it lays out by hand, a preview's root. The layout runtime's ids restart at a reset, so an effect of a build left running past one writes into whatever the next build made on those ids: a list hanging nodes that no longer exist under a box that does. A debug build's [`reset_layout_runtime`](crate::reset_layout_runtime) panics while a node on the runtime it resets was built by something still running: a `Scoped` not yet dropped, or a tree built under no owner of its own, which nothing can stop.
pub fn scoped<T>(build: impl FnOnce() -> T) -> Scoped<T> {
    let (value, build) = OwnedBuild::run(build);
    Scoped {
        value,
        _build: build,
    }
}

impl<T> Deref for Scoped<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Scoped<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

/// Sets every text this process measures in Telar Test alone, the face the catalogue's snapshots use, so a label wraps the same on every machine, and opens the glyph measurer on the active surface when it has none, as a runner drawing glyphs would; every test in the binary that lays out text calls it first, and it panics if one measured text before it, since the platform's fonts that loaded cannot be unloaded.
#[cfg(feature = "shaper")]
pub fn install_test_face() {
    if let Err(error) = renderer_text::fonts::install_test_face() {
        panic!(
            "the test face cannot be the only one: {error}. Every test in this binary that measures text has to call `install_test_face` before it does"
        );
    }
    crate::backend::init_default_text_metrics();
}

/// Every string the tree draws, in draw order.
pub fn texts(tree: &ComponentList) -> Vec<String> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

/// Whether the tree draws `needle` anywhere, as a substring of one drawn string.
pub fn find_text(tree: &ComponentList, needle: &str) -> bool {
    texts(tree).iter().any(|text| text.contains(needle))
}

/// The rect of the first command drawing `needle`.
pub fn rect_of(tree: &ComponentList, needle: &str) -> Option<Rect> {
    tree.commands().iter().find_map(|command| match command {
        DrawCommand::Text { rect, text, .. } if text.contains(needle) => Some(*rect),
        _ => None,
    })
}

/// Where a text is drawn and how opaque, as [`drawn_text`] finds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawn {
    /// Its rect, moved, grown or shrunk by every transform drawn around it.
    pub rect: Rect,
    /// The product of the opacities of the layers drawn around it.
    pub opacity: f32,
}

/// Where the first text drawing `needle` is drawn and how opaque, through every transform and layer around it: what someone looking sees of a surface partway through its entrance or its exit.
pub fn drawn_text(tree: &ComponentList, needle: &str) -> Option<Drawn> {
    drawn_where(tree, |command| match command {
        DrawCommand::Text { rect, text, .. } if text.contains(needle) => Some(*rect),
        _ => None,
    })
}

/// [`drawn_text`] for the first command `found` answers a rect for: a box found by its paint, say.
pub fn drawn_where(
    tree: &ComponentList,
    found: impl Fn(&DrawCommand) -> Option<Rect>,
) -> Option<Drawn> {
    let mut matrices = vec![geometry_core::Transform::IDENTITY];
    let mut opacities = vec![1.0_f32];
    for command in tree.commands().iter() {
        let (matrix, opacity) = (*matrices.last()?, *opacities.last()?);
        match command {
            DrawCommand::PushMatrix { transform } => matrices.push(transform.then(matrix)),
            DrawCommand::PopMatrix => {
                matrices.pop();
            }
            DrawCommand::PushLayer { opacity: layer, .. } => opacities.push(opacity * layer),
            DrawCommand::PopLayer => {
                opacities.pop();
            }
            command => {
                let Some(rect) = found(command) else {
                    continue;
                };
                let from = matrix.apply(geometry_core::Point::new(rect.x, rect.y));
                let to = matrix.apply(geometry_core::Point::new(
                    rect.x + rect.width,
                    rect.y + rect.height,
                ));
                return Some(Drawn {
                    rect: Rect::new(from.x, from.y, to.x - from.x, to.y - from.y),
                    opacity,
                });
            }
        }
    }
    None
}

/// A primary mouse button going down at `(x, y)`.
pub fn press(x: impl Into<f64>, y: impl Into<f64>) -> Event {
    Event::PointerPressed {
        x: x.into(),
        y: y.into(),
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

/// A primary mouse button going down at `(x, y)` that the platform counted as press `count` of a run, as a scripted drive reports it: the runner keeps a count it is told, so the press is that many in a row however long ago the last one was.
pub fn counted_press(x: impl Into<f64>, y: impl Into<f64>, count: PressCount) -> Event {
    Event::PointerPressed {
        x: x.into(),
        y: y.into(),
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: Some(count),
    }
}

/// A primary mouse button coming up at `(x, y)`, delivered to the tree alone ([`Delivery::Direct`]), so the tree completes the tap itself on every target, a link's included.
pub fn release(x: impl Into<f64>, y: impl Into<f64>) -> Event {
    Event::PointerReleased {
        x: x.into(),
        y: y.into(),
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

/// The secondary mouse button going down and coming up at `(x, y)`: what asks for a context menu.
pub fn secondary_click(x: impl Into<f64>, y: impl Into<f64>) -> [Event; 2] {
    let (x, y) = (x.into(), y.into());
    [
        Event::PointerPressed {
            x,
            y,
            button: PointerButton::Secondary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x,
            y,
            button: PointerButton::Secondary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    ]
}

/// A finger pressing and lifting at `(x, y)`, as a touch screen reports a tap.
pub fn finger_tap(x: impl Into<f64>, y: impl Into<f64>) -> [Event; 2] {
    let (x, y) = (x.into(), y.into());
    [finger_press(x, y), finger_release(x, y)]
}

/// A finger landing at `(x, y)`: held there while the clock runs ([`advance_time`]), a long press.
pub fn finger_press(x: impl Into<f64>, y: impl Into<f64>) -> Event {
    Event::PointerPressed {
        x: x.into(),
        y: y.into(),
        button: PointerButton::Primary,
        source: FINGER,
        count: None,
    }
}

/// The finger that pressed moving to `(x, y)`.
pub fn finger_moved(x: impl Into<f64>, y: impl Into<f64>) -> Event {
    Event::PointerMoved {
        x: x.into(),
        y: y.into(),
        source: FINGER,
    }
}

/// The finger that pressed lifting at `(x, y)`, delivered to the tree alone ([`Delivery::Direct`]).
pub fn finger_release(x: impl Into<f64>, y: impl Into<f64>) -> Event {
    Event::PointerReleased {
        x: x.into(),
        y: y.into(),
        button: PointerButton::Primary,
        source: FINGER,
        delivery: Delivery::Direct,
    }
}

const FINGER: PointerSource = PointerSource::Touch { id: 0 };

/// The mouse moving to `(x, y)`.
pub fn moved(x: impl Into<f64>, y: impl Into<f64>) -> Event {
    Event::PointerMoved {
        x: x.into(),
        y: y.into(),
        source: PointerSource::Mouse,
    }
}

/// `key` going down with `modifiers` held, delivered to the tree alone ([`Delivery::Direct`]), so the tree acts on it itself on every target.
pub fn key_with(key: Key, modifiers: ModifiersState) -> Event {
    Event::KeyPressed {
        key,
        modifiers,
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

/// `key` going down with no modifier held.
pub fn named(key: NamedKey) -> Event {
    key_with(Key::Named(key), ModifiersState::default())
}

/// Holds exactly the modifiers named, the way the runner feeds the keyboard registry before a dispatch, and answers them for the key events that follow.
pub fn hold(is_shift: bool, is_alt: bool) -> ModifiersState {
    let modifiers = ModifiersState {
        is_shift,
        is_alt,
        ..Default::default()
    };
    crate::backend::observe_keyboard(&Event::ModifiersChanged { modifiers });
    modifiers
}

/// Dispatches like the runner does: a press is counted ([`count_press`](ui_core::count_press)), the keyboard and pointer registries hear the event first, then the overlays, and only what they ignore reaches the tree — but for a hover, the pointer's or a drag's, which reaches it [`covered`](ui_core::covered) so a box hovered under an overlay hears it go. A widget with an open panel is not reachable any other way — the panel is in the overlay layer, not under the root.
///
/// A box event a window reports and a reader's action on a control ([`Event::AccessAction`]) are followed as the runner follows them.
///
/// The whole dispatch runs inside one batch, as the runner's does, so what the handlers write flushes once they have all let go of their widgets. Without it a list rebuilt from a handler re-renders while its widget is still borrowed, misses that render and loses its subscriptions with it.
pub fn route(tree: &mut ComponentList, event: &Event) {
    let mut event = event.clone();
    ui_core::count_press(&mut event);
    let event = &event;
    crate::backend::observe_keyboard(event);
    crate::backend::observe_pointer(event);
    let mut deliver = |event: &Event| {
        if !crate::backend::dispatch_overlays(event) {
            tree.on_event(event);
        } else if event.leaving().is_some() {
            ui_core::covered(|| tree.on_event(event));
        }
    };
    crate::batch(|| {
        if ui_core::follow_box_event(event, &mut deliver).is_none() {
            deliver(event);
        }
    });
}

/// Lets `by` pass on the clock ([`clock_now`](crate::clock_now)) and runs every [`run_after`](crate::run_after) that came due, as the runner's next frame would, without the test waiting it out.
pub fn advance_time(by: Duration) {
    advance_clock(by);
    crate::backend::fire_timers();
}

/// Lets `by` pass on the clock and plays every animation in flight across it, as the runner's frames would, without the test waiting it out: what a test reads partway through an entrance or an exit. A timer that came due meanwhile runs at the next [`advance_time`].
pub fn play_motion(by: Duration) {
    motion_core::tick();
    advance_clock(by);
    motion_core::tick();
}

/// Plays every animation in flight to its end a frame at a time, as the runner's frames would, letting exactly as much pass on the clock as they take, without the test waiting them out. Something that never settles, such as a spinner, plays for [`SETTLE_LIMIT`].
pub fn settle_motion() {
    motion_core::tick();
    let mut played = Duration::ZERO;
    while motion_core::has_active() && played < SETTLE_LIMIT {
        advance_clock(crate::runner::FRAME_BUDGET);
        motion_core::tick();
        played += crate::runner::FRAME_BUDGET;
    }
}

/// The longest [`settle_motion`] plays before it stops waiting for an animation to come to rest.
pub const SETTLE_LIMIT: Duration = Duration::from_secs(5);

/// Lays `node` out as the only child of a `width`×`height` column, on a surface that size as the runner lays a window out, and answers its absolute rect. The column is freed when the build that made `node` is, so laying a scoped tree out again leaves nothing behind it.
pub fn lay_out(node: NodeId, width: f32, height: f32) -> Rect {
    lay_out_in(
        LayoutStyle::new().flex_column().width(width).height(height),
        node,
        width,
        height,
    )
}

/// [`lay_out`] in a row, for a widget whose rect depends on being laid out along the main axis: which axis the root runs along moves the rect a test asserts on.
pub fn lay_out_row(node: NodeId, width: f32, height: f32) -> Rect {
    lay_out_in(
        LayoutStyle::new().flex_row().width(width).height(height),
        node,
        width,
        height,
    )
}

fn lay_out_in(root_style: LayoutStyle, node: NodeId, width: f32, height: f32) -> Rect {
    ui_core::set_surface_size(geometry_core::Size::new(width, height));
    let rect = crate::layout_signal(node).expect("the node is in the layout tree");
    let root = reactive_core::with_owner(ui_core::node_builder(node), || {
        let (root, build) = OwnedBuild::run(|| {
            crate::new_container(root_style, &[node]).expect("the root container is created")
        });
        reactive_core::on_cleanup(move || drop(build));
        root
    });
    crate::compute_layout(
        root,
        crate::AvailableSpace::Definite(width),
        crate::AvailableSpace::Definite(height),
    )
    .expect("the node lays out");
    rect.get()
}

/// The center of `rect`, as the coordinates a pointer event takes.
pub fn center(rect: Rect) -> (f64, f64) {
    (
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    )
}

/// The **layout box** a command is answerable for, and whether it has any content to put there — an empty `Text` shapes to nothing and is the one zero-area draw that is not a fault.
///
/// Deliberately narrower than [`paints`]: only a box the layout produced can be said to have collapsed. An icon's own geometry is the artwork's business — a signal-strength glyph draws its bars as filled slivers a third of a pixel wide, and there is nothing wrong with that.
pub fn painted_rect(command: &DrawCommand) -> Option<Rect> {
    match command {
        DrawCommand::Rect { rect, .. } | DrawCommand::Image { rect, .. } => Some(*rect),
        DrawCommand::Text { rect, text, .. } => (!text.is_empty()).then_some(*rect),
        // A viewport clipped to nothing is the canonical shape of the bug this distinction exists for: the content inside keeps its own honest rects and is cut away wholesale, so only the clip shows the fault.
        DrawCommand::PushClip { rect, .. } => Some(*rect),
        _ => None,
    }
}

/// Whether this command puts ink on the screen at all.
///
/// Wider than [`painted_rect`] by exactly the two commands that carry artwork: an icon-only widget draws a path and nothing else. Counting only boxes makes those widgets invisible to a test rather than measured by it, which is why "did this draw anything" reports them blank on a machine where they render perfectly.
pub fn paints(command: &DrawCommand) -> bool {
    match command {
        DrawCommand::Path { data, .. } => data.bounds().is_some(),
        DrawCommand::Line { .. } => true,
        other => painted_rect(other).is_some(),
    }
}

/// How opaque the first ink the box `node` puts on the screen is drawn in `commands`, every layer it is drawn in multiplied through, its own included: `0.0` for a box faded out, and `None` where the frame draws nothing of it.
pub fn drawn_opacity(commands: &[DrawCommand], node: NodeId) -> Option<f32> {
    let mut layers = vec![1.0f32];
    let mut depth = None::<usize>;
    for command in commands {
        match command {
            DrawCommand::PushLayer { opacity, .. } => {
                let around = layers.last().copied().unwrap_or(1.0);
                layers.push(around * opacity);
            }
            DrawCommand::PopLayer => {
                layers.pop();
            }
            DrawCommand::PushElement { element } => match &mut depth {
                Some(depth) => *depth += 1,
                None if NodeId::from(element.id.0) == node => depth = Some(0),
                None => {}
            },
            DrawCommand::PopElement => match &mut depth {
                Some(0) => return None,
                Some(depth) => *depth -= 1,
                None => {}
            },
            command if depth.is_some() && paints(command) => return layers.last().copied(),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
#[path = "testing.test.rs"]
mod tests;
