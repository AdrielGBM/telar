[logic]
use telar::{AnyCommand, CommandScope, CommandSet, ControlSize};
use telar_components::metrics::control_height;
use telar_components::{KbdProps, kbd};

use super::{Model, fps_label};
use crate::DevCommand;
use crate::strings::{self, DEVTOOLS, FRAME_TIME, NODES, RENDERER, RENDERER_STARTING};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens};

const PANEL_WIDTH: f32 = 264.0;
const FPS_SIZE: f32 = 20.0;
/// How far a button's fill reaches past what the panel lines up on.
const ROW_PAD: f32 = WORKBENCH_GRID / 2.0;

fn timing(model: Model) -> String {
    let millis = strings::tenths(model.reading.get().frame_millis.into());
    let nodes = model.inspection.nodes.with(|nodes| nodes.len());
    format!(
        "{} · {}",
        strings::text_with(FRAME_TIME, &millis),
        strings::text_count(NODES, nodes)
    )
}

fn renderer(model: Model) -> String {
    model
        .renderer
        .get()
        .unwrap_or_else(|| strings::text(RENDERER_STARTING))
}

/// Whether what `command` shows is on show, `None` for one that shows nothing.
fn shown_by(model: Model, command: DevCommand) -> Option<RwSignal<bool>> {
    match command {
        DevCommand::SwitchRenderer => None,
        DevCommand::ShowInspector => Some(model.inspector_open),
        DevCommand::ShowPanel => Some(model.panel_open),
    }
}

/// The panel the badge opens: the frame rate, the frame time, how many components are mounted, which renderer is drawing, and a button for each thing the overlay does, beside the chord that does it too.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;
let can_switch = model.can_switch_renderer;
let commands: Vec<_> = DevCommand::all()
    .into_iter()
    .map(|command| (command, AnyCommand::from(command), shown_by(model, command)))
    .collect();
let runs = telar::commands(CommandScope::Within, move |command: DevCommand| {
    model.asked.set(Some(command));
});

[style]
use crate::styles::{card, mono, muted};

[view]
col @card width:PANEL_WIDTH max_width:100% gap:WORKBENCH_GRID pad:(WORKBENCH_GRID * 1.5) fill:(use_workbench_tokens().panel_background)
        role:section a11y_label:(strings::text(DEVTOOLS)) input_opaque
    text "{strings::text(DEVTOOLS)}" font_weight:semibold
    text "{fps_label(model)}" font_size:FPS_SIZE font_weight:semibold color:$theme.success
    text @muted "{timing(model)}"
    row align:center gap:WORKBENCH_GRID
        text @muted "{strings::text(RENDERER)}"
        text @mono "{renderer(model)}"
    box height:1 shrink:0 fill:(use_workbench_tokens().border_subtle)
    col commands:runs
        for (runs, command, shown) in commands
            if runs != DevCommand::SwitchRenderer || $can_switch
                row align:center gap:WORKBENCH_GRID min_height:(control_height(ControlSize::Regular)) pad_x:ROW_PAD margin_start:(-ROW_PAD) margin_end:(-ROW_PAD)
                        radius:$theme.radius_control
                        hover_style(fill:$theme.surface_alt) role:button a11y_label:(command.label()) toggled:shown command:(command.clone())
                    for keys in command.keys()
                        kbd shortcut:keys
                    text @muted "{command.label()}"
