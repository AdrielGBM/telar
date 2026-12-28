[logic]
use crate::layout::control_part::control_part::ControlPartContext;
use crate::layout::control_part::control_parts::{ControlPartsProps, control_parts};
use crate::shared::IconContent;
use crate::{ButtonProps, button};
use telar::{ControlSize, Handler, Tone, Variant};

/// A button a control builds inside itself: small, ghost and in the ink of the text around it, a shortcut for the pointer rather than a Tab stop of its own ([`ControlPartContext`]), which a reader finds by its name.
pub(crate) struct Props {
    /// What a reader calls it.
    #[props(into)]
    pub label: Reactive<String>,
    /// What it draws.
    #[props(into)]
    pub icon: IconContent,
    /// Runs as it is pressed.
    #[props(some, default)]
    pub on_press: Option<Handler>,
}

let on_press = props.on_press;

[view]
control_parts
    button label:props.label icon:(props.icon.clone()) size:small variant:ghost tone:ink on_press:(move |_| if let Some(press) = on_press { press.run() })
