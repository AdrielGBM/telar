[logic]
use telar::backend::{PanelControl, PanelTone};
use telar::{ControlSize, Tone, Variant};
use telar_components::{ButtonProps, SwitchProps, button, switch};

use super::told::tone_of;
use crate::state::Panels;

/// A button or a switch of a panel's own, which does what it does in the application.
pub(crate) struct Props {
    pub panels: Panels,
    pub control: Memo<PanelControl>,
}

let (panels, control) = (props.panels, props.control);
let is_switch = matches!(control.peek(), PanelControl::Switch { .. });
let label = move || match control.get() {
    PanelControl::Button { label, .. } | PanelControl::Switch { label, .. } => label,
};
let tone = move || match control.get() {
    PanelControl::Button {
        tone: PanelTone::Neutral,
        ..
    }
    | PanelControl::Switch { .. } => Tone::Ink,
    PanelControl::Button { tone, .. } => tone_of(tone),
};
let disabled = move || matches!(control.get(), PanelControl::Button { disabled: true, .. });
let press = move || match control.peek() {
    PanelControl::Button { action, .. } | PanelControl::Switch { action, .. } => {
        panels.press(action)
    }
};
let is_on =
    move |control: PanelControl| matches!(control, PanelControl::Switch { on: true, .. });
let on = signal(is_on(control.peek()));
effect(move || {
    on.set_if_changed(is_on(control.get()));
});
// The application decides whether it turns over, and what it answers is what the switch shows.
let held = Binding::from(on).on_set(move |_| {
    on.set(is_on(control.peek()));
    press();
});

[view]
if is_switch
    switch label:(label()) selected:held size:(ControlSize::Small)
else
    button label:(label()) tone:(tone()) variant:(Variant::Outline) size:(ControlSize::Small) disabled:(disabled()) on_press:(move |_| press())
