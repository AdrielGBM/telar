[logic]
use std::rc::Rc;

use crate::shared;
use crate::shared::popup::{PanelPaint, PanelWidth};
use telar::{Anchored, NodeId, RwSignal, SizeDimension};

/// The box a panel floats in while it stands beside what it opened from, emerging out of it as it arrives and going back into it as it leaves: as tall as what it holds up to the room it has there.
pub(crate) struct Props {
    /// Where it stands, read whenever it is laid out or drawn, so it follows an anchor that moves and a surface that is resized.
    pub anchored: Rc<dyn Fn() -> Anchored>,
    /// How wide it is.
    pub wide: PanelWidth,
    /// What it is painted in.
    pub paint: PanelPaint,
    /// Receives the box itself.
    pub track_painted: RwSignal<Option<NodeId>>,
    /// The panel.
    #[props(default)]
    pub children: Children,
}

let (anchored, width, placed) = (props.anchored, props.wide, props.track_painted);
let paint = props.paint;
let exactly = match width {
    PanelWidth::Exactly(width) => SizeDimension::Px(width),
    PanelWidth::AtLeast(_) => SizeDimension::Auto,
};
let least = {
    let anchored = Rc::clone(&anchored);
    move || match width {
        PanelWidth::Exactly(_) => SizeDimension::Auto,
        PanelWidth::AtLeast(width) => {
            let room = placed
                .get()
                .and_then(|node| anchored().anchoring(node))
                .map(|anchoring| anchoring.room().width);
            SizeDimension::Px(room.map_or(width, |room| width.min(room)))
        }
    }
};

[view]
col align:stretch width:exactly min_width:(least()) track_node_id:placed anchored:(anchored()) presence:(shared::motion::emerging())
        fill:(shared::surface()) stroke:(shared::border()) stroke_width:(shared::border_width()) radius:(paint.radius()) surface:(paint.style())
    children props.children
