[logic]
use std::rc::Rc;

use super::Model;
use super::badge::{BadgeProps, badge};
use super::build::indicator_state;
use super::place::Place;
use super::stats_panel::{StatsPanelProps, stats_panel};
use crate::build_indicator::{BuildIndicatorProps, build_indicator};
use crate::workbench::WORKBENCH_GRID;

/// The badge, the panel it opens and the build's indicator, in the corner of the room they stand in, the badge nearest that corner and the others stacked away from it: the panel nearest the badge, above it in a corner at the bottom and below it in one at the top.
pub(crate) struct Props {
    pub model: Model,
    /// The box the stats are shown in, once it is built.
    pub room: RwSignal<Option<NodeId>>,
}

let model = props.model;
let badge_node: RwSignal<Option<NodeId>> = signal(None);
let place = Place::new(model, props.room, badge_node);
let at_top = memo({
    let place = Rc::clone(&place);
    move || place.stand().corner.top()
});

[view]
col absolute input_transparent inset_top:(place.stand().inset_top()) inset_bottom:(place.stand().inset_bottom())
        inset_start:WORKBENCH_GRID inset_end:WORKBENCH_GRID align:(place.stand().align())
        translate_x:(place.offset().x) translate_y:(place.offset().y)
    col input_transparent max_width:100%
        if !$at_top
            col gap:(WORKBENCH_GRID / 2.0) pad_bottom:(WORKBENCH_GRID / 2.0) align:(place.stand().align()) max_width:100%
                view indicator
                view panel
    badge model:model place:place node:badge_node
    col input_transparent max_width:100%
        if $at_top
            col gap:(WORKBENCH_GRID / 2.0) pad_top:(WORKBENCH_GRID / 2.0) align:(place.stand().align()) max_width:100%
                view panel
                view indicator
    box role:status absolute:fill input_transparent announces:(place.said())

[view "indicator"]
build_indicator state:(indicator_state(model)) on_unfold:(move || model.folded.set(None))

[view "panel"]
box input_transparent max_width:100%
    if model.panel_open.get()
        stats_panel model:model
