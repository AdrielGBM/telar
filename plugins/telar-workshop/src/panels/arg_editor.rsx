[logic]
use telar::preview::ArgValue;
use telar::{Color, SizeDimension};
use telar_components::{
    NumberButtons, NumberInputProps, OptionProps, SelectProps, SliderProps, SwitchProps,
    TabProps, TabsProps, TextInputProps, number_input, option, select, slider, switch, tab,
    tabs, text_input,
};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::panels::editors::{ArgView, Editor, EditorKind, whole_number};
use crate::panels::table_cell::{TableCellProps, table_cell};
use crate::strings::{self, UNSET, UNSET_ARG};

/// The least an editor takes, so a column of them has a width of its own: an editor fills its cell, which gives a column measured by its content nothing to go by.
const FIELD_WIDTH: f32 = 220.0;
const SLIDER_WIDTH: f32 = 160.0;
const SWATCH_SIZE: f32 = 20.0;
/// How many lines a multi-line arg's field grows to before it scrolls.
const MULTILINE_MAX_ROWS: u32 = 8;

/// How much of the room around it a control takes.
#[derive(Clone, Copy)]
struct Room {
    width: Option<SizeDimension>,
    grow: Option<f32>,
    least: f32,
}

/// The whole cell, so the fields of a column stand as wide as its widest editor.
const CELL: Room = Room {
    width: Some(SizeDimension::Percent(1.0)),
    grow: None,
    least: FIELD_WIDTH,
};
/// What the switch beside it leaves of the cell.
const BESIDE: Room = Room {
    width: None,
    grow: Some(1.0),
    least: 0.0,
};

/// The cell an arg is edited in, its control named by the arg: a switch, a slider or a field for a number, a field for text or a color, tabs or a list for a choice, and for an arg that can be left unset the control of its value beside a switch that unsets it.
pub(crate) struct Props {
    pub name: &'static str,
    pub state: ArgView,
    pub editor: Editor,
}

let (name, state, editor) = (props.name, props.state, props.editor);
let color = move || match state.with(|arg| arg.value.clone()) {
    Some(ArgValue::Color(color)) => color,
    _ => Color::TRANSPARENT,
};

[style]
use crate::styles::mono;

[view]
table_cell
    match editor.kind.clone()
        EditorKind::Optional { value, unset }
            row align:center gap:WORKBENCH_GRID width:100% min_width:FIELD_WIDTH
                view control with:(value.kind.clone(), BESIDE)
                switch selected:unset label:(strings::text(UNSET)) a11y_label:(strings::text_with(UNSET_ARG, name))
        kind
            view control with:(kind, CELL)

[view "control" with:(kind: EditorKind, room: Room)]
match kind
    EditorKind::Toggle(on)
        switch label:name label_hidden selected:on width:(room.width) grow:(room.grow) min_width:(room.least)
    EditorKind::Slider { value, min, max, step }
        row align:center gap:WORKBENCH_GRID width:(room.width) grow:(room.grow) min_width:(room.least)
            slider value:value min:min max:max step:step label:name label_hidden width:SLIDER_WIDTH
            text @mono "{state.value_text()}"
    EditorKind::Number { value, range, step, whole }
        number_input value:value min:(range.map(|(min, _)| min)) max:(range.map(|(_, max)| max)) step:step parse:(whole.then(|| Handler::from(whole_number))) label:name label_hidden buttons:(NumberButtons::None) width:(room.width) grow:(room.grow) min_width:(room.least)
    EditorKind::Text { value, multiline }
        text_input value:value label:name label_hidden placeholder:name multiline:multiline max_rows:MULTILINE_MAX_ROWS width:(room.width) grow:(room.grow) min_width:(room.least)
    EditorKind::Color(value)
        row align:center gap:WORKBENCH_GRID width:(room.width) grow:(room.grow) min_width:(room.least)
            box width:SWATCH_SIZE height:SWATCH_SIZE shrink:0 fill:(color()) stroke:(use_workbench_tokens().border_subtle) stroke_width:$theme.border_width radius:$theme.radius_control a11y:hidden
            text_input value:value label:name label_hidden placeholder:name grow:1 min_width:0
    EditorKind::Tabs { value, variants }
        tabs value:value label:name width:(room.width) grow:(room.grow) min_width:(room.least)
            for (at, variant) in variants.iter().copied().enumerate()
                tab value:at label:variant
    EditorKind::Select { value, variants }
        select value:value label:name label_hidden placeholder:name width:(room.width) grow:(room.grow) min_width:(room.least)
            for (at, variant) in variants.iter().copied().enumerate()
                option value:at label:variant
    EditorKind::ReadOnly
        text @mono "{state.shown_text()}" width:(room.width) grow:(room.grow) min_width:(room.least)
    EditorKind::Optional { .. }
