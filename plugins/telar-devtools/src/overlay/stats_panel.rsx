[logic]
use telar::{CommandSet, DeclaredCommand};
use telar_components::{KbdProps, kbd};

use super::{Model, fps_label};
use crate::DevCommand;
use crate::strings::{self, DEVTOOLS, FRAME_TIME, NODES, RENDERER, RENDERER_STARTING};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens};

const PANEL_WIDTH: f32 = 248.0;
const FPS_SIZE: f32 = 20.0;

fn timing(model: Model) -> String {
    let millis = format!("{:.1}", model.reading.get().frame_millis);
    let nodes = model.inspection.nodes.with(|nodes| nodes.len()).to_string();
    format!(
        "{} · {}",
        strings::text_with(FRAME_TIME, &millis),
        strings::text_with(NODES, &nodes)
    )
}

fn renderer(model: Model) -> String {
    model
        .renderer
        .get()
        .unwrap_or_else(|| strings::text(RENDERER_STARTING))
}

/// The panel the badge opens: the frame rate, the frame time, how many components are mounted, which renderer is drawing, and the chords.
pub(crate) struct Props {
    pub model: Model,
}

let model = props.model;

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
    for command in DevCommand::all()
        row align:center gap:WORKBENCH_GRID
            for keys in command.keys()
                kbd shortcut:keys
            text @muted "{command.label()}"
