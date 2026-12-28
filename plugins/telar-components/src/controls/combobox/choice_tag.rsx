[logic]
use crate::layout::control_part::part_button::{PartButtonProps, part_button};
use crate::shared::Mark;
use crate::strings;
use crate::{TagProps, tag};
use telar::focus::{self, FocusId};
use telar::{ControlSize, Handler, RwSignal};

/// A choice of a combobox of several, drawn as a tag with a button that takes it out and leaves the keyboard in the field: Backspace and the list take a choice away from the keyboard.
pub(crate) struct Props {
    /// What the choice is called.
    #[props(into)]
    pub label: Reactive<String>,
    /// How large the combobox is drawn.
    pub size: ControlSize,
    /// Takes the choice out.
    #[props(some, default)]
    pub on_remove: Option<Handler>,
    /// The field that keeps the keyboard.
    pub line: RwSignal<Option<FocusId>>,
}

let (on_remove, line) = (props.on_remove, props.line);
let taken_out = move || {
    if let Some(remove) = on_remove {
        remove.run();
    }
    if let Some(field) = line.peek() {
        focus::pass_to(field);
    }
};

[view]
tag label:(props.label.clone()) size:props.size
    part_button slot:"action" label:(strings::text_with(strings::REMOVE, &[("label", &props.label.get())])) icon:Mark::Close on_press:taken_out
