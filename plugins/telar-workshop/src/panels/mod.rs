//! The panels along the canvas: a strip of tabs over the panel it shows, Controls, Actions, Interactions, Layout, Accessibility, State or Snapshot. Layout, Accessibility and State are the devtools' own panels over the mounted canvas, the same ones the overlay shows over a whole window. Source joins the strip as it lands.

telar::rsx_modules!();

mod actions;
mod controls;
mod editors;

use std::cell::Cell;
use std::collections::HashMap;

use telar::__markup::{MarkupCall, markup};
use telar::ControlSize;
use telar::{
    AlignItems, Border, Children, Container, LayoutError, LayoutItem, LayoutStyle, Memo, Press,
    Reactive, Rect, RectStyle, Region, RwSignal, box_item, effect, layout_signal, memo, signal,
};
use telar_components::{
    ButtonProps, ItemProps, ItemToggle, Rows, TabProps, TabsAppearance, TabsProps, TagProps, item,
    metrics, tab, tabs, tag,
};
use telar_devtools::{
    AccessibilityPanelProps, InspectionTogglesProps, InspectorPanelProps, Panels, StatePanelProps,
    WORKBENCH_GRID, accessibility_panel, inspection_toggles, inspector_panel, state_panel,
    use_workbench_tokens, workbench_fill,
};
use telar_icons::icon;

pub(crate) use controls::arg_table;

use crate::more_menu::more_button;
use crate::state::{PanelPosition, PanelTab, WorkshopState};
use crate::strings::{
    self, ACCESSIBILITY, ACTIONS, BACK_TO_LIVE, CONTROLS, FOLD_PANELS, HIDE_PANELS, INTERACTIONS,
    LAYOUT, MEASURE, MORE_PANEL_TOOLS, OUTLINE, PANELS, REPLAY, RESET_ALL, RUN_ON_MOUNT, SNAPSHOT,
    STATE, UNFOLD_PANELS,
};
use crate::tool_button::tool_button;
use crate::{interactions, snapshot};

const TABS: [PanelTab; 7] = [
    PanelTab::Controls,
    PanelTab::Actions,
    PanelTab::Interactions,
    PanelTab::Layout,
    PanelTab::Accessibility,
    PanelTab::State,
    PanelTab::Snapshot,
];

const HEADER_PAD: f32 = WORKBENCH_GRID;
/// The strip of tabs, which is all of the panels that folding them leaves.
pub(crate) const HEADER_HEIGHT: f32 = WORKBENCH_GRID * 5.0;

/// What fills the panels pane the shell sizes: the tabs, each holding its panel, and at the strip's end what acts on the panel shown. Where the tabs and the tools do not fit side by side the tools fold behind one menu before the tabs give up any room, so the tabs only scroll once the tools have gone.
pub(crate) fn panels(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let room = Room::new();
    let folded = room.folded(state.panel_tab());
    let ends = state.clone();
    let holds = state.clone();
    let bar = tabs(
        TabsProps::props()
            .value(state.panel_tab())
            .label(strings::reactive(PANELS))
            .appearance(TabsAppearance::Line)
            .style(subtle_rule)
            .trailing(Children::one(move || end(&ends, &room, folded)))
            .children(Children::new(move || {
                TABS.into_iter()
                    .map(|shown| panel_tab(&holds, shown))
                    .collect()
            }))
            .build(),
    )?;
    telar::place_item(bar.layout_node(), |style| {
        style.grow(1.0).min_width(0.0).min_height(0.0)
    })?;
    unfold_on_a_tab(state);
    Ok(bar)
}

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
            let menu = metrics::control_height(ControlSize::Regular);
            let fold = match folded.peek() {
                false => tools > 0.0 && spare < 1.0,
                true => tools > 0.0 && spare - (tools - menu) < 1.0,
            };
            folded.set_if_changed(fold);
        });
        memo(move || folded.get())
    }
}

/// The end of the strip: the room the tabs leave, the tools of the panel shown, and the fold button.
fn end(
    state: &WorkshopState,
    room: &Room,
    folded: Memo<bool>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let spacer = Container::new(LayoutStyle::new().grow(1.0).min_width(0.0), Vec::new())?;
    let spare = layout_signal(spacer.layout_node()).expect("the spacer is laid out");
    let measured = room.spare;
    effect(move || {
        measured.set_if_changed(spare.get().width);
    });
    // Level with the tabs, which a line bar stands on its rule.
    let end = Container::new(
        LayoutStyle::row()
            .align(AlignItems::END)
            .grow(1.0)
            .min_height(HEADER_HEIGHT)
            .gap(WORKBENCH_GRID)
            .pad_end(HEADER_PAD),
        vec![
            box_item(spacer),
            tools(state, folded, room.tools)?,
            fold_button(state)?,
        ],
    )?;
    Ok(box_item(end))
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

/// Folds the panels down to their strip of tabs, or unfolds them; with the panels on the right, where a strip of tabs has no room to stand on its own, it hides them instead.
fn fold_button(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (collapsed, position) = (state.panel_collapsed(), state.panel_position());
    let button = Region::new(
        LayoutStyle::row().shrink(0.0),
        move || (collapsed.get(), position.get()),
        move |(folded, position)| {
            let (icon, label) = match (position, folded) {
                (PanelPosition::Right, _) => (icon!("lucide:chevron-right"), HIDE_PANELS),
                (PanelPosition::Bottom, false) => (icon!("lucide:chevron-down"), FOLD_PANELS),
                (PanelPosition::Bottom, true) => (icon!("lucide:chevron-up"), UNFOLD_PANELS),
            };
            tool_button(
                ButtonProps::props()
                    .icon(icon)
                    .label(Reactive::of(move || strings::text(label)))
                    .on_press(move |_| collapsed.update(|folded| *folded = !*folded))
                    .build(),
            )
        },
    )?;
    Ok(box_item(button))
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

/// The tab of panel `shown`, with what it counts after its name, holding the panel.
fn panel_tab(state: &WorkshopState, shown: PanelTab) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let counted = state.clone();
    let trailing = match shown {
        PanelTab::Controls => Children::one(move || controls::count_badge(&counted)),
        PanelTab::Actions => Children::one(move || actions::count_badge(counted.actions())),
        PanelTab::Interactions => Children::one(move || interactions::tab_badge(&counted)),
        PanelTab::State => Children::one(move || state_badge(counted.panels())),
        PanelTab::Snapshot => Children::one(move || snapshot::tab_badge(&counted)),
        PanelTab::Layout | PanelTab::Accessibility => Children::default(),
    };
    let building = state.clone();
    tab(TabProps::props()
        .value(shown)
        .label(strings::reactive(tab_key(shown)))
        .trailing(trailing)
        .children(Children::one(move || panel(&building, shown)))
        .build())
}

fn panel(state: &WorkshopState, shown: PanelTab) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let panel = match shown {
        PanelTab::Controls => controls::controls(state),
        PanelTab::Actions => actions::actions(state),
        PanelTab::Interactions => interactions::panel(state),
        PanelTab::Layout => inspector_panel(
            InspectorPanelProps::props()
                .inspection(state.inspection())
                .build(),
        ),
        PanelTab::Accessibility => accessibility_panel(
            AccessibilityPanelProps::props()
                .inspection(state.inspection())
                .build(),
        ),
        PanelTab::State => state_panel(StatePanelProps::props().panels(state.panels()).build()),
        PanelTab::Snapshot => snapshot::panel(state),
    }?;
    Ok(box_item(Container::new(workbench_fill(), vec![panel])?))
}

/// How many panels the mounted preview registers, and nothing while it registers none.
fn state_badge(panels: Panels) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let count = Region::when(
        LayoutStyle::row(),
        move || (panels.count() > 0).then_some(()),
        move |()| {
            tag(TagProps::props()
                .label(Reactive::of(move || panels.count().to_string()))
                .build())
        },
    )?;
    Ok(box_item(count))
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

/// What acts on the panel shown, at the end of the strip: in place, recording in `widths` how wide the tools of each panel stand, or folded behind one menu.
fn tools(
    state: &WorkshopState,
    folded: Memo<bool>,
    widths: RwSignal<HashMap<PanelTab, f32>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let shown = state.panel_tab();
    let state = state.clone();
    let tools = Region::new(
        LayoutStyle::row().align(AlignItems::CENTER).shrink(0.0),
        move || (shown.get(), folded.get()),
        move |(tab, folded)| match folded {
            true => match tool_rows(&state, tab) {
                Some(rows) => more_button(MORE_PANEL_TOOLS, rows),
                None => nothing(),
            },
            false => {
                let spread = Container::new(
                    LayoutStyle::row().shrink(0.0),
                    vec![spread_tools(&state, tab)?],
                )?;
                let laid = layout_signal(spread.layout_node()).expect("the tools are laid out");
                effect(move || {
                    let width = laid.get().width;
                    if widths.with(|widths| widths.get(&tab) != Some(&width)) {
                        widths.update(|widths| {
                            widths.insert(tab, width);
                        });
                    }
                });
                Ok(box_item(spread))
            }
        },
    )?;
    Ok(box_item(tools))
}

fn spread_tools(state: &WorkshopState, tab: PanelTab) -> Result<Box<dyn LayoutItem>, LayoutError> {
    match tab {
        PanelTab::Controls => reset_all(state),
        PanelTab::Interactions => interactions::tools(state),
        PanelTab::Layout => inspection_toggles(
            InspectionTogglesProps::props()
                .inspection(state.inspection())
                .build(),
        ),
        PanelTab::Actions | PanelTab::Accessibility | PanelTab::State | PanelTab::Snapshot => {
            nothing()
        }
    }
}

/// The tools of panel `tab` as the rows of a menu, built as it opens; `None` for a panel with none on the strip.
fn tool_rows(state: &WorkshopState, tab: PanelTab) -> Option<Rows<&'static str>> {
    let state = state.clone();
    let rows = match tab {
        PanelTab::Controls => markup(move |rows| {
            let edited = state
                .selected()
                .map(|entry| state.args(&entry))
                .filter(|args| args.states().iter().any(|arg| arg.edited));
            let enabled = edited.is_some();
            let reset = action_row(RESET_ALL, enabled, move |_| {
                if let Some(args) = &edited {
                    args.reset();
                }
            });
            MarkupCall::call(rows, reset, item)
        }),
        PanelTab::Interactions => markup(move |rows| {
            let interactions = state.interactions().clone();
            if interactions.picked().is_some() {
                let live = interactions.clone();
                let back = action_row(BACK_TO_LIVE, true, move |_| live.back_to_live());
                MarkupCall::call(rows, back, item)?;
            }
            MarkupCall::call(
                rows,
                switch_row(RUN_ON_MOUNT, interactions.auto_run()),
                item,
            )?;
            let replaying = state.clone();
            let replay = action_row(REPLAY, true, move |_| interactions::replay(&replaying));
            MarkupCall::call(rows, replay, item)
        }),
        PanelTab::Layout => {
            let inspection = state.inspection();
            markup(move |rows| {
                MarkupCall::call(rows, switch_row(OUTLINE, inspection.outline()), item)?;
                MarkupCall::call(rows, switch_row(MEASURE, inspection.measure()), item)
            })
        }
        PanelTab::Actions | PanelTab::Accessibility | PanelTab::State | PanelTab::Snapshot => {
            return None;
        }
    };
    Some(rows)
}

/// A row running `act`, named by the string `label` names, which is its key too, so a row that comes and goes before it moves no other.
fn action_row(
    label: &'static str,
    enabled: bool,
    act: impl Fn(Press) + 'static,
) -> ItemProps<&'static str> {
    ItemProps::props()
        .key(label)
        .label(Reactive::of(move || strings::text(label)))
        .disabled(Reactive::of(move || !enabled))
        .on_press(act)
        .build()
}

/// A row switching `on`, named and keyed as [`action_row`] names its rows.
fn switch_row(label: &'static str, on: RwSignal<bool>) -> ItemProps<&'static str> {
    ItemProps::props()
        .key(label)
        .label(Reactive::of(move || strings::text(label)))
        .selected(on)
        .toggle(ItemToggle::Switch)
        .build()
}

/// Puts every arg of the selected preview back to its default, offered only while one holds something else.
fn reset_all(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let edited = state.clone();
    let state = state.clone();
    let cell = Region::when(
        LayoutStyle::row(),
        move || {
            edited
                .selected()
                .filter(|entry| edited.args(entry).states().iter().any(|arg| arg.edited))
        },
        move |entry| {
            let args = state.args(&entry);
            let on_press = move |_| args.reset();
            tool_button(
                ButtonProps::props()
                    .label(Reactive::of(|| strings::text(RESET_ALL)))
                    .on_press(on_press)
                    .build(),
            )
        },
    )?;
    Ok(box_item(cell))
}

fn nothing() -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
}

#[cfg(test)]
#[path = "panels.test.rs"]
mod tests;
