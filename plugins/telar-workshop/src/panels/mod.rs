//! The panels along the canvas: a strip of tabs over the panel it shows, Controls, Actions, Interactions, Layout, Accessibility, State or Snapshot. Layout, Accessibility and State are the devtools' own panels over the mounted canvas, the same ones the overlay shows over a whole window. Source joins the strip as it lands.

telar::rsx_modules!();

mod actions;
mod controls;
mod editors;

use std::cell::Cell;
use std::collections::HashMap;

use telar::preview::host::Args;
use telar::{
    Border, ControlSize, Memo, Reactive, Rect, RectStyle, RwSignal, Tone, effect, memo, signal,
};
use telar_components::metrics;
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::interactions;
use crate::state::{PanelTab, WorkshopState};
use crate::strings::{ACCESSIBILITY, ACTIONS, CONTROLS, INTERACTIONS, LAYOUT, SNAPSHOT, STATE};

/// The strip of tabs, which is all of the panels that folding them leaves.
pub(crate) const HEADER_HEIGHT: f32 = WORKBENCH_GRID * 5.0;

/// What the strip measures to decide whether a panel's tools fold: the room its end leaves beyond everything drawn there, and how wide the tools of each panel stand in place.
#[derive(Clone, Copy)]
struct Room {
    spare: RwSignal<f32>,
    tools: RwSignal<HashMap<PanelTab, f32>>,
}

impl Room {
    fn new() -> Self {
        Self {
            spare: signal(0.0),
            tools: signal(HashMap::new()),
        }
    }

    /// Whether the tools of the panel `shown` names are folded, held between frames: tabs squeezed beside the tools fold them, and folded tools come back once the room spare beside the menu holds them.
    fn folded(self, shown: RwSignal<PanelTab>) -> Memo<bool> {
        let folded = signal(false);
        let Room { spare, tools } = self;
        effect(move || {
            let tools = tools.with(|widths| widths.get(&shown.get()).copied().unwrap_or(0.0));
            let spare = spare.get();
            // Folding swaps the tools for the menu, one square tool, so the spare room changes by the difference between them.
            let menu = metrics::control_width(ControlSize::Regular);
            let fold = match folded.peek() {
                false => tools > 0.0 && spare < 1.0,
                true => tools > 0.0 && spare - (tools - menu) < 1.0,
            };
            folded.set_if_changed(fold);
        });
        memo(move || folded.get())
    }
}

/// The strip's rule in the workbench's own quiet line.
fn subtle_rule(style: RectStyle, _: Rect) -> RectStyle {
    match style.border {
        Some(border) => style.with_border(Border {
            paint: use_workbench_tokens().border_subtle.into(),
            ..border
        }),
        None => style,
    }
}

/// Unfolds the panels whenever a tab is chosen, the one already chosen included: choosing a tab is asking to see it.
fn unfold_on_a_tab(state: &WorkshopState) {
    let (tab, collapsed) = (state.panel_tab(), state.panel_collapsed());
    let first = Cell::new(true);
    effect(move || {
        let _ = tab.get();
        if !first.replace(false) {
            collapsed.set_if_changed(false);
        }
    });
}

fn tab_key(tab: PanelTab) -> &'static str {
    match tab {
        PanelTab::Controls => CONTROLS,
        PanelTab::Actions => ACTIONS,
        PanelTab::Interactions => INTERACTIONS,
        PanelTab::Layout => LAYOUT,
        PanelTab::Accessibility => ACCESSIBILITY,
        PanelTab::State => STATE,
        PanelTab::Snapshot => SNAPSHOT,
    }
}

/// Whether the tab of panel `tab` says what it counts.
fn counts(tab: PanelTab) -> bool {
    !matches!(tab, PanelTab::Layout | PanelTab::Accessibility)
}

/// What the tab of a panel says it holds, nothing while it holds none: the args of the selected preview, the calls its callbacks took since the log was last emptied, the steps its play took on the canvas, the panels it registers, or its snapshots the last test run failed.
fn count(state: &WorkshopState, tab: PanelTab) -> Reactive<Option<usize>> {
    let state = state.clone();
    Reactive::of(move || {
        let counted = match tab {
            PanelTab::Controls => state.args(&state.selected()?).states().len(),
            PanelTab::Actions => state.actions().count() as usize,
            PanelTab::Interactions => return interactions::outcome(&state).map(|(steps, _)| steps),
            PanelTab::State => state.panels().count(),
            PanelTab::Snapshot => state.snapshots().drifted(state.selected()?.id),
            PanelTab::Layout | PanelTab::Accessibility => 0,
        };
        (counted > 0).then_some(counted)
    })
}

/// What the color of that count says: how the play went, and that a snapshot failed.
fn tone(state: &WorkshopState, tab: PanelTab) -> Reactive<Tone> {
    let state = state.clone();
    match tab {
        PanelTab::Interactions => Reactive::of(move || match interactions::outcome(&state) {
            Some((_, verdict)) => Tone::from(interactions::verdict_color(verdict)),
            None => Tone::default(),
        }),
        PanelTab::Snapshot => Reactive::of(|| Tone::Danger),
        _ => Reactive::default(),
    }
}

/// The args of the selected preview while one of them holds something else than its default.
fn edited_args(state: &WorkshopState) -> Option<Args> {
    let args = state.args(&state.selected()?);
    args.states().iter().any(|arg| arg.edited).then_some(args)
}

#[cfg(test)]
#[path = "panels.test.rs"]
mod tests;
