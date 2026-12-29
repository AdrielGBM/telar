[logic]
use std::rc::Rc;

use crate::shared::floating_panel::{FloatingPanelProps, floating_panel};
use crate::shared::popup::{PanelPaint, PanelWidth};
use crate::shared::standing::{StandingProps, standing};
use telar::{Anchored, CloseRequest, ControlSize, NodeId, RwSignal};

/// A panel opened from a control: a [`floating_panel`], or on a sheet pinned to the bottom of the window while the surface is narrow, moved from one to the other as the surface is resized while it is open.
pub(crate) struct Props {
    /// The size of the control it opens from, which its sheet's handle is drawn at.
    pub size: ControlSize,
    /// Where it floats, as a [`floating_panel`]'s does.
    pub anchored: Rc<dyn Fn() -> Anchored>,
    /// How wide it is while it floats.
    pub wide: PanelWidth,
    /// What it is painted in, in either form.
    pub paint: PanelPaint,
    /// Puts away the sheet.
    #[props(some, default)]
    pub dismiss: Option<Handler>,
    /// Receives the box `paint` is painted on now: the floating panel or the sheet.
    pub track_painted: RwSignal<Option<NodeId>>,
    /// The panel, built once whichever form it takes.
    #[props(default)]
    pub children: Children,
}

let (anchored, wide, paint, painted) =
    (props.anchored, props.wide, props.paint, props.track_painted);
let shut = props.dismiss;
let dismiss = Handler::from(move |_: CloseRequest| {
    if let Some(shut) = shut {
        shut.run();
    }
});

[view]
standing size:props.size dismiss:dismiss press_away:PressAway::DismissesOnPress style:(paint.style()) track_sheet:painted
    children props.children
    floating_panel slot:"floating" with:panel anchored:(Rc::clone(&anchored)) wide:wide paint:(paint.clone()) track_painted:painted
        outlet panel shrink:1 min_width:0 min_height:0
