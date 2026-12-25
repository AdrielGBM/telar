[logic]
use telar::Tone;
use telar_components::{ButtonProps, SpinnerProps, button, spinner};

use crate::strings::{self, BUILDING, RELOADED};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens, workbench_theme};

/// What the indicator says about the build: nothing while the app runs what was last saved, and otherwise what is happening to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum BuildState {
    #[default]
    Quiet,
    Building,
    /// The rebuild just loaded.
    Reloaded,
    /// A failure is there but its panel is folded away, with what to call it.
    Folded(String),
}

/// The build's state in a corner of the app, shown only while there is something to say: a rebuild under way, one that just loaded, or a failure whose panel was folded, which a press opens again.
pub(crate) struct Props {
    #[props(into)]
    pub state: Reactive<BuildState>,
    /// Opens the folded failure's panel again.
    #[props(some, default)]
    pub on_unfold: Option<Handler<fn()>>,
}

let state = props.state.clone();
let said = move || match state.get() {
    BuildState::Building => strings::text(BUILDING),
    BuildState::Reloaded => strings::text(RELOADED),
    BuildState::Folded(name) => name,
    BuildState::Quiet => String::new(),
};

[view]
col theme:(workbench_theme()) align:end
    // Always present, so a reader already follows it when a rebuild starts or loads.
    col role:status
        match $props.state
            BuildState::Building
                row align:center pad_x:(WORKBENCH_GRID * 1.5) pad_y:(WORKBENCH_GRID / 2.0)
                        fill:(use_workbench_tokens().panel_background) stroke:(use_workbench_tokens().border_subtle)
                        stroke_width:$theme.border_width radius:$theme.radius_control
                    spinner label:(said()) size:small
            BuildState::Reloaded
                row align:center pad_x:(WORKBENCH_GRID * 1.5) pad_y:(WORKBENCH_GRID / 2.0)
                        fill:(use_workbench_tokens().panel_background) stroke:(use_workbench_tokens().border_subtle)
                        stroke_width:$theme.border_width radius:$theme.radius_control
                    text "{said()}" color:$theme.success
            _
                box
    if let BuildState::Folded(name) = $props.state
        button label:$name tone:danger size:small on_press:(move |_| if let Some(unfold) = &props.on_unfold { unfold.run() })
