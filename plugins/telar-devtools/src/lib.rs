//! The dev overlay `cargo telar dev` draws over a running application: an FPS badge and panel, the renderer in use, the inspection panels, and the indicator and panel that say what a rebuild came to.
//!
//! The inspection panels are public: an [`Inspection`] reads an [`InspectSource`] — the whole window under the overlay, or a canvas a workshop shows — and [`inspector_panel`], [`accessibility_panel`], [`inspection_toggles`] and [`inspection_marks`] show it, in the overlay and in the workshop alike. So is [`state_panel`], which shows through [`Panels`] what a plugin or the application registers with `telar::panels`.
//!
//! The overlay is a widget tree built from `telar-components` in the workbench theme, on a window-sized [`SurfaceCanvas`](telar::SurfaceCanvas) of its own in the host's runtime. The host owns it, so it outlives every hot reload and every failed build, and it never reads the application's theme or direction: it reads the way the language its text is in does.
//!
//! Nothing here is privileged. It implements [`telar::backend::DevOverlay`], which is the whole of what the runner asks of an overlay, and an overlay of your own goes in through the same door — see `telar::run_app_with_devtools`.
//!
//! Its text is under the `telar_devtools` namespace, in Arabic, English and Spanish, in the language in force where the overlay runs; it is what an application translates or overrides from its own catalog with `telar_devtools.<key>`.
#![warn(rustdoc::broken_intra_doc_links)]
#![warn(missing_docs)]

telar::rsx_modules!();
telar::library_previews!();

mod inspect;
mod meter;
mod overlay;
mod panels;
mod state;
mod strings;
mod workbench;
pub use failure_panel::{FailurePanelProps, failure_panel};
pub use inspect::{InspectSource, InspectedNode, Inspection};
pub use panels::{
    AccessibilityPanelProps, InspectionMarksProps, InspectionTogglesProps, InspectorPanelProps,
    StatePanelProps, accessibility_panel, inspection_marks, inspection_toggles, inspector_panel,
    state_panel,
};
pub use state::{CanvasPanels, PanelSource, Panels};
pub use workbench::{
    WORKBENCH_GRID, WORKBENCH_RADIUS, WORKBENCH_SIDEBAR_WIDTH, WORKBENCH_TEXT_SIZE, WorkbenchTheme,
    WorkbenchTokens, use_workbench_tokens, workbench_card, workbench_fill, workbench_mono,
    workbench_muted, workbench_scope, workbench_theme,
};

use std::borrow::Cow;

use telar::backend::{
    BuildOutcome, DevAction, DevOverlay, GuestStop, OverlayResponse, PanelAnswer, PanelAsk,
    SegmentNodeInfo,
};
use telar::{
    AccessNode, AccessViolation, Chord, CommandSet, Commands, ConsumedKeys, DeclaredCommand,
    DrawCommand, Event, Insets, KeyPress, Rect, Size,
};

use inspect::WindowSource;
use meter::{Clock, FrameMeter};
use overlay::{Keeping, Overlay};
use strings::{SHOW_INSPECTOR, SHOW_PANEL, SWITCH_RENDERER};

/// What the overlay does on a chord, wherever focus is, and on a press of its row in the panel, listed there in this order. The chords take Ctrl rather than the primary modifier, so they never meet a Command shortcut of the application or the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Commands)]
#[commands(name = "devtools")]
pub(crate) enum DevCommand {
    #[command(label = strings::text(SWITCH_RENDERER), keys("Ctrl+Shift+B"))]
    SwitchRenderer,
    #[command(label = strings::text(SHOW_INSPECTOR), keys("Ctrl+Shift+I"))]
    ShowInspector,
    #[command(label = strings::text(SHOW_PANEL), keys("Ctrl+Shift+D"))]
    ShowPanel,
}

impl DevCommand {
    fn chords(self) -> impl Iterator<Item = Chord> {
        self.keys()
            .into_iter()
            .filter_map(|keys| keys.chord().cloned())
    }
}

/// The namespace of the preferences the overlay keeps, each under a `telar_devtools.<name>` key of the process's preference store: the corner the badge stands in. A host with a store of its own keeps it between runs.
pub const PREFERENCE_NAMESPACE: &str = "telar_devtools";

/// The dev overlay: an FPS badge and panel, the inspection panels, and the indicator and panel that say what a rebuild came to.
///
/// It takes the pointer only over its own panels and the keyboard only while one of them holds focus; everything else reaches the application. Ctrl+Shift+B switches the renderer, Ctrl+Shift+D opens the panel and Ctrl+Shift+I the inspector, and the application hears those chords too.
///
/// The badge stands in the corner of the window the person chose, by dragging it or with Alt and an arrow while it has focus, kept in the process's preference store; it steps aside from what the application pins over that corner, as [`on_overlaid_boxes`](DevOverlay::on_overlaid_boxes) tells it.
#[derive(Default)]
pub struct DevTools {
    meter: FrameMeter,
    clock: Clock,
    keeping: Keeping,
    overlay: Built,
    window: WindowSource,
    can_switch_renderer: bool,
    /// Kept rather than handed on, since the platform may report it before the overlay is built.
    safe_area: Insets,
}

/// The widget tree is built on first use rather than in `Default`, which the runner may call on another thread than the one that drives it.
#[derive(Default)]
enum Built {
    #[default]
    Pending,
    Ready(Box<Overlay>),
    Failed,
}

impl Built {
    fn ready(&mut self, keeping: Keeping) -> Option<&mut Overlay> {
        if matches!(self, Built::Pending) {
            *self = match Overlay::new(keeping.store()) {
                Ok(overlay) => Built::Ready(Box::new(overlay)),
                Err(error) => {
                    tracing::error!("the devtools overlay could not be built: {error}");
                    Built::Failed
                }
            };
        }
        match self {
            Built::Ready(overlay) => Some(overlay),
            _ => None,
        }
    }
}

impl DevTools {
    fn overlay(&mut self) -> Option<&mut Overlay> {
        self.overlay.ready(self.keeping)
    }

    fn show_window(&mut self) {
        if let Some(overlay) = self.overlay.ready(self.keeping) {
            overlay.refresh(&self.window);
        }
    }

    /// The commands that do something here: those of the panels while there are any, and the switch where there is another renderer to switch to.
    fn offered(&self) -> impl Iterator<Item = DevCommand> {
        let has_panels = !matches!(self.overlay, Built::Failed);
        let can_switch = self.can_switch_renderer;
        DevCommand::all()
            .into_iter()
            .filter(move |command| match command {
                DevCommand::SwitchRenderer => can_switch,
                DevCommand::ShowInspector | DevCommand::ShowPanel => has_panels,
            })
    }

    fn shortcut(&mut self, press: &KeyPress) -> Option<DevAction> {
        let bindings = self
            .offered()
            .flat_map(|command| command.chords().map(move |chord| (chord, command)));
        let command = press.first_match(bindings, telar::keyboard_convention())?;
        if press.is_repeat && !command.repeats() {
            return None;
        }
        self.run(command)
    }

    /// Does what `command` names, answering what it leaves to the runner; `None` for one that needs an overlay there is none of.
    fn run(&mut self, command: DevCommand) -> Option<DevAction> {
        match command {
            DevCommand::SwitchRenderer => Some(DevAction::ToggleBackend),
            DevCommand::ShowInspector => {
                self.overlay()?.toggle_inspector();
                Some(DevAction::Redraw)
            }
            DevCommand::ShowPanel => {
                self.overlay()?.toggle_panel();
                Some(DevAction::Redraw)
            }
        }
    }
}

impl DevOverlay for DevTools {
    fn on_frame<'a>(
        &mut self,
        base: &'a [DrawCommand],
        window_w: f32,
        window_h: f32,
        tree_dirty: bool,
    ) -> Cow<'a, [DrawCommand]> {
        let reading = self.meter.sample(self.clock.now(), tree_dirty);
        let Some(overlay) = self.overlay.ready(self.keeping) else {
            return Cow::Borrowed(base);
        };
        overlay.show_reading(reading);
        overlay.end_panels_reading();
        overlay.fit(Size::new(window_w, window_h), self.safe_area);
        let drawn = overlay.frame();
        let mut commands = Vec::with_capacity(base.len() + drawn.len() + 2);
        commands.extend_from_slice(base);
        commands.push(overlay.marker());
        commands.extend_from_slice(&drawn);
        commands.push(DrawCommand::PopSurface);
        Cow::Owned(commands)
    }

    // The FPS badge falls to zero only if frames keep coming while the app is idle.
    fn needs_frame(&self) -> bool {
        true
    }

    fn is_dirty(&self) -> bool {
        match &self.overlay {
            Built::Ready(overlay) => {
                overlay.is_dirty()
                    || overlay.panels_due().is_some()
                    || self.meter.is_stale(self.clock.now())
            }
            _ => false,
        }
    }

    fn command_keys(&self) -> ConsumedKeys {
        let chords = self
            .offered()
            .flat_map(DevCommand::chords)
            .fold(ConsumedKeys::EMPTY, |keys, chord| {
                keys | chord.consumed_keys(telar::keyboard_convention())
            });
        match &self.overlay {
            Built::Ready(overlay) => chords | overlay.held_keys(),
            _ => chords,
        }
    }

    fn on_event(&mut self, event: &Event) -> OverlayResponse {
        if let Event::KeyPressed(press) = event
            && let Some(action) = self.shortcut(press)
        {
            return OverlayResponse {
                consumed: false,
                action: Some(action),
            };
        }
        let Some(overlay) = self.overlay() else {
            return OverlayResponse::IGNORED;
        };
        let response = overlay.route(event);
        let pressed = overlay.take_panel_control();
        let action = match overlay.take_asked() {
            Some(command) => self.run(command),
            None => pressed.map(DevAction::RunPanelControl),
        };
        OverlayResponse {
            action: action.or(response.action),
            ..response
        }
    }

    fn set_build_outcome(&mut self, outcome: BuildOutcome) {
        if let Some(overlay) = self.overlay() {
            overlay.set_build_outcome(outcome);
        }
    }

    fn set_building(&mut self) {
        if let Some(overlay) = self.overlay() {
            overlay.set_building();
        }
    }

    fn set_app_stop(&mut self, stop: Option<GuestStop>) {
        if let Some(overlay) = self.overlay() {
            overlay.set_app_stop(stop);
        }
    }

    fn set_safe_area(&mut self, insets: Insets) {
        self.safe_area = insets;
    }

    fn set_renderer_info(&mut self, info: &str, can_switch: bool) {
        self.can_switch_renderer = can_switch;
        if let Some(overlay) = self.overlay() {
            overlay.set_renderer(info, can_switch);
        }
    }

    fn wants_tree(&self) -> bool {
        true
    }

    fn on_tree(&mut self, nodes: &[SegmentNodeInfo]) {
        self.window.set_nodes(nodes);
        self.show_window();
    }

    fn forget_frames(&mut self) {
        self.window.set_nodes(&[]);
        if let Built::Ready(overlay) = &self.overlay {
            overlay.forget_panels();
        }
    }

    fn panel_ask(&self) -> Option<PanelAsk> {
        match &self.overlay {
            Built::Ready(overlay) => overlay.panel_ask(),
            _ => None,
        }
    }

    fn on_panels(&mut self, answer: PanelAnswer) {
        if let Some(overlay) = self.overlay() {
            overlay.show_panels(answer);
        }
    }

    fn wants_overlaid_boxes(&self) -> bool {
        true
    }

    fn on_overlaid_boxes(&mut self, boxes: &[Rect]) {
        if let Some(overlay) = self.overlay() {
            overlay.set_overlaid(boxes);
        }
    }

    fn wants_access(&self) -> bool {
        match &self.overlay {
            Built::Ready(overlay) => overlay.wants_audit(),
            _ => false,
        }
    }

    fn on_access(&mut self, nodes: &[AccessNode]) {
        self.window.set_access(nodes);
        self.show_window();
    }

    fn on_violations(&mut self, violations: &[AccessViolation]) {
        self.window.set_violations(violations);
        self.show_window();
    }
}

#[cfg(test)]
#[path = "failure_panel.test.rs"]
mod failure_panel_tests;
#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
