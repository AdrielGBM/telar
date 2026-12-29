[logic]
use telar::Rect;

use crate::collections::reorder_zones::reorder_zones::ReorderGroup;
use crate::shared;

/// The rule drawn across a container of a [`ReorderGroup`] at the gap a payload would land in: for a payload from elsewhere, and for one of the group's own where the containers make no room for it.
pub(crate) struct Props<P: Clone + 'static> {
    /// The group.
    pub group: ReorderGroup<P>,
    /// The container.
    pub zone: usize,
    /// The space between its items.
    pub gap: f32,
}

let (zone, gap) = (props.zone, props.gap);
let group = props.group;
let rule = memo(move || group.rule(zone, gap));
let laid: RwSignal<Rect> = signal(Rect::default());

[view]
box absolute input_transparent inset_top:0 inset_start:0 track_rect:laid
        width:($rule.map_or(0.0, |rule| rule.width)) height:($rule.map_or(0.0, |rule| rule.height)) fill:($rule.map(|_| shared::accent()))
        translate_x:($rule.map_or(0.0, |rule| rule.x - $laid.x)) translate_y:($rule.map_or(0.0, |rule| rule.y - $laid.y))
