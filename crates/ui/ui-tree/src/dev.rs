//! The seam an in-app devtools overlay plugs into.
//!
//! A runtime with no overlay compiled in runs `()` through the same trait, so the frame loop has one shape whether or not one is installed. It lives here, beside [`SegmentNodeInfo`], because the tree an inspector reads is what the seam is *about* — and because a crate implementing an overlay should not have to depend on the facade to do it.

use std::borrow::Cow;

use crate::{PanelAnswer, PanelAsk, SegmentNodeInfo};
use geometry_core::{Insets, Rect};
use platform_core::build_report::BuildReport;
use platform_core::guest::GuestStop;
use platform_core::{AccessNode, AccessViolation, ConsumedKeys, Event};
use renderer_core::DrawCommand;

/// What a dev overlay asks the runner to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevAction {
    /// Present a new frame.
    Redraw,
    /// Switch to the other renderer backend.
    ToggleBackend,
    /// Do what the control of this number does, of the panel last handed to [`on_panels`](DevOverlay::on_panels), and present a frame with the panels read again.
    RunPanelControl(u32),
}

/// An overlay's answer to one event: whether it kept the event from the tree, and what the runner should do about it.
///
/// Consuming does not redraw by itself; an overlay whose picture changed asks for [`DevAction::Redraw`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverlayResponse {
    /// Whether the event stops here instead of reaching the tree.
    pub consumed: bool,
    /// What the runner should do next, if anything.
    pub action: Option<DevAction>,
}

impl OverlayResponse {
    /// The event is not consumed and asks for nothing.
    pub const IGNORED: Self = Self {
        consumed: false,
        action: None,
    };
}

/// What became of the last build `cargo telar dev` made; each one replaces what the one before it came to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum BuildOutcome {
    /// The app runs it, or nothing was built since the app started.
    #[default]
    Loaded,
    /// What the compiler said, while the app keeps running the last build that compiled.
    Failed(BuildReport),
    /// Why the app would not load a build that compiled, while it keeps running the one before.
    Refused(String),
}

/// The dev overlay seam: `()` in a release build, the inspector and FPS counter in a dev one.
pub trait DevOverlay: Default + 'static {
    /// Returns the commands to present for this frame: `base` as is, or `base` with the overlay's own commands added on top. `window_w` and `window_h` are the window size and `tree_dirty` says whether the tree's commands changed since the last frame.
    fn on_frame<'a>(
        &mut self,
        base: &'a [DrawCommand],
        window_w: f32,
        window_h: f32,
        tree_dirty: bool,
    ) -> Cow<'a, [DrawCommand]>;

    /// Sees every event bound for the tree before the tree does; a consumed one never reaches it.
    fn on_event(&mut self, event: &Event) -> OverlayResponse {
        let _ = event;
        OverlayResponse::IGNORED
    }

    /// The keys and chords the overlay answers in [`on_event`](Self::on_event) wherever focus is, and those a control of its own keeps while it holds the keyboard, which the runner reports with the app's own so a platform keeps them from its host.
    fn command_keys(&self) -> ConsumedKeys {
        ConsumedKeys::EMPTY
    }

    /// Whether the overlay wants frames while the app is idle, which the runner then presents at its keepalive cadence.
    fn needs_frame(&self) -> bool {
        false
    }

    /// Whether the overlay's own picture changed since its last [`on_frame`](Self::on_frame), asked before the runner decides whether a frame is due.
    ///
    /// A changed overlay makes that frame one with new content even when the tree beneath it is unchanged: without it a still app re-presents the frame the renderer retained, and the overlay's change waits for the app's next one.
    fn is_dirty(&self) -> bool {
        false
    }

    /// Whether the runner should build an accessibility snapshot after this frame and hand it to [`on_access`](Self::on_access).
    fn wants_access(&self) -> bool {
        false
    }

    /// The window's accessibility nodes as a screen reader would be told them, after a frame for which [`wants_access`](Self::wants_access) said yes.
    fn on_access(&mut self, nodes: &[AccessNode]) {
        let _ = nodes;
    }

    /// What the accessibility checks found in the same frame as the last [`on_access`](Self::on_access), in window coordinates.
    fn on_violations(&mut self, violations: &[AccessViolation]) {
        let _ = violations;
    }

    /// Records what the last build came to, replacing the previous outcome.
    fn set_build_outcome(&mut self, outcome: BuildOutcome) {
        let _ = outcome;
    }

    /// A rebuild started; the next [`set_build_outcome`](Self::set_build_outcome) says what it came to.
    fn set_building(&mut self) {}

    /// Sets (or clears with `None`) why the app stopped, which then runs nothing: a panic, until a rebuild loads, or an answer the host cannot read, until the session restarts. An overlay with no way of its own to say so shows it as it shows a failed build.
    fn set_app_stop(&mut self, stop: Option<GuestStop>) {
        self.set_build_outcome(stop.map_or(BuildOutcome::Loaded, |stop| {
            BuildOutcome::Failed(BuildReport::from_text(stop.to_string()))
        }));
    }

    /// How far in from each edge the system keeps the window for itself, each time the platform reports a change, as the application hears it: what the overlay's own controls keep clear of.
    fn set_safe_area(&mut self, insets: Insets) {
        let _ = insets;
    }

    /// Names the renderer that is now drawing, and says whether [`DevAction::ToggleBackend`] has another to switch to, which only a window drawn by either of the built-in ones has.
    fn set_renderer_info(&mut self, info: &str, can_switch: bool) {
        let _ = (info, can_switch);
    }

    /// Whether the runner should walk the mounted component tree after each frame and hand it to [`on_tree`](Self::on_tree). The walk visits every component, so an overlay with no inspector says no and a frame costs what changed in it.
    fn wants_tree(&self) -> bool {
        false
    }

    /// The mounted component tree as the inspector sees it, once per frame for which [`wants_tree`](Self::wants_tree) said yes. Takes the walked slice rather than a trait that walks on demand: the two questions the trait offered were asked one after the other, and each walked the whole tree.
    fn on_tree(&mut self, _nodes: &[SegmentNodeInfo]) {}

    /// What the overlay wants to know of the panels a plugin or the app registered, before each frame, for [`on_panels`](Self::on_panels) to be handed; `None` while it shows none or needs none read again yet, which reads nothing. Asked again after each answer, which is how one that names the panel to show is followed by that panel in the same frame.
    fn panel_ask(&self) -> Option<PanelAsk> {
        None
    }

    /// The panels as they stand in this frame, before the overlay draws it, when [`panel_ask`](Self::panel_ask) asked for them and the app's runtime can be read.
    fn on_panels(&mut self, answer: PanelAnswer) {
        let _ = answer;
    }

    /// Whether the runner should read what the app draws over its own page after each frame and hand it to [`on_overlaid_boxes`](Self::on_overlaid_boxes).
    fn wants_overlaid_boxes(&self) -> bool {
        false
    }

    /// The boxes the app's open overlays and fixed layers, and those of every surface its frame shows, draw over its page, in window coordinates, once per frame for which [`wants_overlaid_boxes`](Self::wants_overlaid_boxes) said yes: a sheet pinned to an edge, a drawer, a stack of toasts. What a control of the overlay's own keeps clear of, so it never covers them.
    fn on_overlaid_boxes(&mut self, boxes: &[Rect]) {
        let _ = boxes;
    }

    /// Drops whatever the overlay kept of the frames and trees it was handed, before the runner unloads the hot-reloaded library that built them: a node's `name`, like a command's empty `Arc`, can point into that library's image. A panel it was handed goes too, as the numbers of its controls name nothing in the next library; which panel and row it asks for may stay.
    fn forget_frames(&mut self) {}
}

impl DevOverlay for () {
    fn on_frame<'a>(
        &mut self,
        base: &'a [DrawCommand],
        _window_w: f32,
        _window_h: f32,
        _tree_dirty: bool,
    ) -> Cow<'a, [DrawCommand]> {
        Cow::Borrowed(base)
    }
}
