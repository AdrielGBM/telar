//! The overlay's widget tree: a window-sized [`SurfaceCanvas`] in the host's runtime, drawn over the app in the workbench theme.
//!
//! The canvas is a surface of its own, so its focus, overlays and direction never mix with the app's, whether the app shares this runtime or lives in a hot-reloaded dylib with one of its own. Whoever holds the [`Overlay`] decides which events reach it: a pointer only over a panel, the keyboard only while a press on a panel left it focused there.

telar::rsx_modules!();

mod build;
mod place;

use std::cell::{Cell, Ref};
use std::sync::Arc;
use std::time::Duration;

use telar::backend::{
    BuildOutcome, DevAction, GuestStop, OverlayResponse, PanelAnswer, PanelAsk, interactive_rects,
};
use telar::{
    AtDisposal, ConsumedKeys, Direction, DrawCommand, Event, EventResult, Insets, LayoutError,
    Pace, Paced, PreferenceStore, Rect, RwSignal, Size, SurfaceCanvas, SurfaceEnv, box_item, focus,
    signal, untrack,
};

use crate::DevCommand;
use crate::inspect::{InspectSource, Inspection};
use crate::meter::Reading;
use crate::state::Panels;
use crate::strings::{self, FPS};
use crate::workbench::workbench_scope;
use layers::{LayersProps, layers};
use place::Corner;
pub(crate) use place::Keeping;

const DRAWER_WIDTH: f32 = 320.0;
/// How long the indicator says a rebuild loaded.
const RELOADED_FOR: Duration = Duration::from_secs(2);
/// How often the panels shown are read again while nothing is pressed or chosen in them.
const PANELS_READ_EVERY: Duration = Duration::from_millis(100);

/// Which panel the inspector drawer shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum DrawerTab {
    #[default]
    Components,
    Accessibility,
    State,
}

/// How far the reading of the panels has come in the frame being made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelsReading {
    NotAsked,
    Asked,
    Answered,
}

/// Everything the widgets read, as signals owned by the canvas: written from outside by [`Overlay`], and by the widgets themselves for what they own, such as the selection.
#[derive(Clone, Copy)]
pub(crate) struct Model {
    pub reading: RwSignal<Reading>,
    pub renderer: RwSignal<Option<String>>,
    pub build: RwSignal<BuildOutcome>,
    pub app_stop: RwSignal<Option<GuestStop>>,
    /// Whether a rebuild is under way.
    pub building: RwSignal<bool>,
    /// The text of the failure whose panel was folded away, which opens again for a different one.
    pub folded: RwSignal<Option<String>>,
    /// Whether a rebuild loaded a moment ago.
    pub reloaded: RwSignal<bool>,
    /// Takes [`reloaded`](Self::reloaded) back, [`RELOADED_FOR`] after the last rebuild.
    said_reloaded: Paced<()>,
    /// What a press on the panel asked for, until whoever holds the [`Overlay`] does it.
    pub asked: RwSignal<Option<DevCommand>>,
    pub panel_open: RwSignal<bool>,
    pub inspector_open: RwSignal<bool>,
    pub drawer_tab: RwSignal<DrawerTab>,
    pub inspection: Inspection,
    pub panels: Panels,
    /// What was last asked of the panels, until it is due to be read again.
    panels_read: RwSignal<Option<PanelAsk>>,
    /// Makes it due, [`PANELS_READ_EVERY`] after it was read, waking an idle app's loop for it.
    read_again: Paced<()>,
    pub drawer_width: RwSignal<f32>,
    /// The corner the person chose for the stats, kept for the app across runs.
    pub corner: RwSignal<Corner>,
    /// What the app draws over its own page, in window coordinates, which the stats step aside from.
    pub overlaid: RwSignal<Vec<Rect>>,
}

impl Model {
    fn new(corner: Corner) -> Self {
        let reloaded = signal(false);
        let panels_read = signal(None);
        Self {
            reading: signal(Reading::default()),
            renderer: signal(None),
            build: signal(BuildOutcome::Loaded),
            app_stop: signal(None),
            building: signal(false),
            folded: signal(None),
            reloaded,
            said_reloaded: Pace::debounce(RELOADED_FOR)
                .run(AtDisposal::Cancel, move |()| reloaded.set(false)),
            asked: signal(None),
            panel_open: signal(false),
            inspector_open: signal(false),
            drawer_tab: signal(DrawerTab::default()),
            inspection: Inspection::new(),
            panels: Panels::new(),
            panels_read,
            read_again: Pace::debounce(PANELS_READ_EVERY)
                .run(AtDisposal::Cancel, move |()| panels_read.set(None)),
            drawer_width: signal(DRAWER_WIDTH),
            corner: signal(corner),
            overlaid: signal(Vec::new()),
        }
    }
}

pub(crate) struct Overlay {
    canvas: SurfaceCanvas,
    model: Model,
    captured: bool,
    hovered: bool,
    keyboard: bool,
    panels_reading: Cell<PanelsReading>,
}

impl Overlay {
    /// The overlay, in the corner the person last chose in `store`, where it keeps the next one they choose.
    pub fn new(store: Arc<dyn PreferenceStore>) -> Result<Self, LayoutError> {
        let corner = Corner::kept_in(&*store);
        let mut built = None;
        let env = SurfaceEnv {
            conventions: telar::surface_conventions(),
            ..SurfaceEnv::default()
        };
        let canvas = SurfaceCanvas::new_in(Size::ZERO, &env, || {
            let model = Model::new(corner);
            place::keep_corner(model.corner, store);
            built = Some(model);
            Ok(box_item(workbench_scope(move || {
                layers(LayersProps::props().model(model).build())
            })?))
        })?;
        let model = built.expect("the canvas runs its build before it returns");
        Ok(Self {
            canvas,
            model,
            captured: false,
            hovered: false,
            keyboard: false,
            panels_reading: Cell::new(PanelsReading::NotAsked),
        })
    }

    pub fn toggle_panel(&self) {
        self.canvas.with_entered(|| {
            self.model.panel_open.toggle();
        })
    }

    pub fn toggle_inspector(&self) {
        self.canvas.with_entered(|| {
            self.model.inspector_open.toggle();
        })
    }

    /// What the event just routed asked for from a control of the overlay's, once.
    pub fn take_asked(&self) -> Option<DevCommand> {
        self.canvas.with_entered(|| {
            let asked = self.model.asked.peek();
            self.model.asked.set_if_changed(None);
            asked
        })
    }

    pub fn show_reading(&self, reading: Reading) {
        self.canvas.with_entered(|| {
            self.model.reading.set_if_changed(reading);
        })
    }

    pub fn set_renderer(&self, renderer: &str) {
        self.canvas.with_entered(|| {
            self.model
                .renderer
                .set_if_changed(Some(renderer.to_owned()));
        })
    }

    pub fn set_building(&self) {
        self.canvas.with_entered(|| {
            self.model.building.set_if_changed(true);
        })
    }

    /// What a build came to; one that loads while a rebuild was under way is said in the corner for a moment.
    pub fn set_build_outcome(&self, outcome: BuildOutcome) {
        let model = self.model;
        self.canvas.with_entered(|| {
            let rebuilt = model.building.peek() && outcome == BuildOutcome::Loaded;
            model.building.set_if_changed(false);
            model.build.set_if_changed(outcome);
            if rebuilt {
                model.reloaded.set(true);
                model.said_reloaded.call(());
            }
        })
    }

    pub fn set_app_stop(&self, stop: Option<GuestStop>) {
        self.canvas.with_entered(|| {
            self.model.app_stop.set_if_changed(stop);
        })
    }

    /// Reads what the runner reported of the app this frame, which only reaches the widgets where it differs from the last.
    pub fn refresh(&self, source: &dyn InspectSource) {
        self.canvas.with_entered(|| {
            self.model.inspection.refresh(source);
        })
    }

    /// Reads what the app draws over its own page this frame, which only reaches the widgets where it differs from the last.
    pub fn set_overlaid(&self, boxes: &[Rect]) {
        self.canvas.with_entered(|| {
            if self.model.overlaid.with(|kept| kept.as_slice() != boxes) {
                self.model.overlaid.set(boxes.to_vec());
            }
        })
    }

    /// Whether an accessibility panel is open, which is what the runner reads the app's audit for.
    pub fn wants_audit(&self) -> bool {
        self.model.inspection.wants_audit()
    }

    /// What to read of the panels in the frame being made, if anything is [due](Self::panels_due).
    pub fn panel_ask(&self) -> Option<PanelAsk> {
        let ask = self.panels_due()?;
        if self.panels_reading.get() == PanelsReading::NotAsked {
            self.panels_reading.set(PanelsReading::Asked);
        }
        Some(ask)
    }

    /// What there is to read of the panels, `None` while none is shown or what is shown was read a moment ago. A change of what is asked for is due at once.
    pub fn panels_due(&self) -> Option<PanelAsk> {
        self.canvas.with_entered(|| {
            let ask = self.model.panels.ask()?;
            let is_fresh = self
                .model
                .panels_read
                .with(|read| read.as_ref() == Some(&ask));
            (!is_fresh).then_some(ask)
        })
    }

    /// Shows the panels as they were read for [`panel_ask`](Self::panel_ask).
    pub fn show_panels(&self, answer: PanelAnswer) {
        self.panels_reading.set(PanelsReading::Answered);
        self.show_read(Some(answer));
        self.canvas.with_entered(|| self.model.read_again.call(()));
    }

    /// Says that the panels cannot be read where they were asked for in this frame and nothing answered: the runner answers before the frame is drawn, or not at all.
    pub fn end_panels_reading(&self) {
        if self.panels_reading.replace(PanelsReading::NotAsked) == PanelsReading::Asked {
            self.show_read(None);
        }
    }

    fn show_read(&self, answer: Option<PanelAnswer>) {
        self.canvas.with_entered(|| {
            let panels = self.model.panels;
            self.model.panels_read.set(panels.ask());
            panels.show(answer);
        });
    }

    /// The control of a panel the event just routed pressed, once, after which the panels are due.
    pub fn take_panel_control(&self) -> Option<u32> {
        self.canvas.with_entered(|| {
            let pressed = self.model.panels.take_pressed()?;
            self.model.panels_read.set(None);
            Some(pressed)
        })
    }

    /// Lets go of the panels' controls, which name nothing in the next build, keeping the panel and the row chosen.
    pub fn forget_panels(&self) {
        self.canvas.with_entered(|| {
            self.model.panels_read.set(None);
            self.model.panels.forget();
        });
    }

    /// Lays the canvas out at the window's logical size, clear of its safe area and the way the language in force reads, whenever any of them changes.
    pub fn fit(&self, size: Size, safe_area: Insets) {
        let locale = telar::peek_locale();
        let reads = Some(
            locale
                .as_ref()
                .map(Direction::for_locale)
                .unwrap_or_default(),
        );
        if untrack(|| self.canvas.direction()) != reads {
            self.canvas.set_direction(reads);
        }
        if self.canvas.size() != size {
            self.canvas.resize(size);
        }
        if self.canvas.safe_area() != safe_area {
            self.canvas.set_safe_area(safe_area);
        }
    }

    /// The overlay's frame in window coordinates, laid out against whatever changed since the last one.
    pub fn frame(&self) -> Ref<'_, Vec<DrawCommand>> {
        self.canvas.relayout_if_dirty();
        self.canvas.frame_commands()
    }

    /// What marks the canvas's frame inside the window's: its element ids name its own boxes, not the app's.
    pub fn marker(&self) -> DrawCommand {
        self.canvas.marker()
    }

    pub fn is_dirty(&self) -> bool {
        self.canvas.relayout_if_dirty();
        self.canvas.is_dirty()
    }

    /// Hands `event` to the widgets if it is theirs, and says whether the app may still have it.
    pub fn route(&mut self, event: &Event) -> OverlayResponse {
        self.canvas.relayout_if_dirty();
        match event {
            Event::PointerPressed { x, y, .. } => self.press(event, *x as f32, *y as f32),
            Event::PointerMoved { x, y, .. } => self.moved(event, *x as f32, *y as f32),
            Event::PointerReleased { .. } if self.captured => {
                self.captured = false;
                self.dispatch(event);
                CONSUMED
            }
            Event::Scrolled { x, y, .. }
            | Event::ScrollEnded { x, y }
            | Event::DragOver { x, y, .. }
            | Event::Dropped { x, y, .. }
                if self.claims(*x as f32, *y as f32) =>
            {
                self.dispatch(event);
                CONSUMED
            }
            Event::CursorLeft if self.hovered => {
                self.hovered = false;
                self.dispatch(event);
                REDRAWN
            }
            Event::KeyPressed(_) | Event::KeyReleased { .. } if self.holds_keyboard() => {
                match self.dispatch(event) {
                    EventResult::Handled => CONSUMED,
                    EventResult::Ignored => OverlayResponse::IGNORED,
                }
            }
            _ => OverlayResponse::IGNORED,
        }
    }

    fn press(&mut self, event: &Event, x: f32, y: f32) -> OverlayResponse {
        if !self.claims(x, y) {
            self.keyboard = false;
            return self.canvas.with_entered(|| {
                if focus::current().is_none() {
                    return OverlayResponse::IGNORED;
                }
                focus::clear();
                REDRAWN
            });
        }
        self.captured = true;
        self.hovered = true;
        self.keyboard = true;
        self.dispatch(event);
        CONSUMED
    }

    fn moved(&mut self, event: &Event, x: f32, y: f32) -> OverlayResponse {
        let over = self.claims(x, y);
        let was_hovered = std::mem::replace(&mut self.hovered, over);
        if over || self.captured {
            self.dispatch(event);
            return CONSUMED;
        }
        if was_hovered {
            self.dispatch(&Event::CursorLeft);
            return REDRAWN;
        }
        OverlayResponse::IGNORED
    }

    /// Whether a point lands on something of the overlay's own: a panel, or a control on one. Everywhere else is the app's.
    fn claims(&self, x: f32, y: f32) -> bool {
        self.canvas
            .with_entered(|| interactive_rects().iter().any(|rect| rect.contains(x, y)))
    }

    /// What the overlay's control holding the keyboard keeps, such as Alt with an arrow on the badge, which the host keeps from its own host while it does; nothing while the keyboard is the app's.
    pub fn held_keys(&self) -> ConsumedKeys {
        match self.holds_keyboard() {
            true => self.canvas.consumed_keys(),
            false => ConsumedKeys::EMPTY,
        }
    }

    fn holds_keyboard(&self) -> bool {
        self.canvas
            .with_entered(|| self.keyboard && focus::current().is_some())
    }

    // Batched like the runner batches the tree's dispatch, so a handler's writes flush after every widget borrow is released.
    fn dispatch(&self, event: &Event) -> EventResult {
        telar::batch(|| self.canvas.dispatch(event))
    }
}

const CONSUMED: OverlayResponse = OverlayResponse {
    consumed: true,
    action: Some(DevAction::Redraw),
};

const REDRAWN: OverlayResponse = OverlayResponse {
    consumed: false,
    action: Some(DevAction::Redraw),
};

/// The frame rate, as the badge and the panel say it.
fn fps_label(model: Model) -> String {
    strings::text_with(FPS, &model.reading.get().fps.to_string())
}

#[cfg(test)]
#[path = "overlay.test.rs"]
mod tests;
