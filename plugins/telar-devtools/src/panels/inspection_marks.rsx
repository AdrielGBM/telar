[logic]
use telar::Rect;

use crate::inspect::Inspection;
use crate::panels::marks::drawn_over;

/// A layer that fills the box it is given and draws the inspection's marks over what is inspected, through the source's placement, clipped to that box. It answers no pointer and tells a reader nothing, so whatever it covers keeps both.
///
/// The selection is marked while an inspector panel is mounted, and the accessibility panel's chosen row while one of those is; the outline and the measure follow their toggles.
pub struct Props {
    /// What the marks are drawn over.
    pub inspection: Inspection,
}

let inspection = props.inspection;
let laid = signal(Rect::default());

[view]
col absolute:fill input_transparent track_rect:laid
    canvas absolute:fill a11y:hidden paint:(move |area| drawn_over(inspection, laid.get(), area))
