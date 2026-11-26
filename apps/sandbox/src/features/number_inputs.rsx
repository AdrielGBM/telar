[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
let qty = signal(1.0f32);
let seats = signal(2.0f32);
// Written by `on_change` rather than read from the bound signal, so the callback is what proves it fired.
let last_change = signal("no change yet".to_string());

[view]
col gap:20
    doc_header kicker:"INTERACTION" title:"Number input" desc:"number_input is one numeric control: typed in place, stepped by its − / + buttons, the arrow keys, a drag across it and a reader, within its range. Name it with label."
    example title:"number_input — bound value, kept to its range, stepped by step"
        card gap:10
            row gap:16 align:center
                number_input value:qty range:(0.0..=10.0) step:1.0 label:"Quantity"
                text "qty · {$qty}" font_size:14 color:$theme.muted
        code_line code:"number_input value:qty range:(0.0..=10.0) step:1.0 label:\"Quantity\""
    example title:"on_change — a callback beside the binding, for the work a change has to trigger"
        card gap:10
            row gap:16 align:center
                number_input value:seats range:(1.0..=8.0) step:1.0 label:"Seats" on_change:(|v| last_change.set(format!("changed to {v:.0}")))
                text "{$last_change}" font_size:14 color:$theme.muted
        code_line code:"number_input value:seats on_change:|v| last_change.set(…)   (the binding still updates on its own)"
