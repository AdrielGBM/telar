[logic]
use std::rc::Rc;

use telar::preview::Globals;
use telar::{Clip, NestedCanvas, Rect, RwSignal, Size, SizeDimension};
use telar_components::{
    ResizeCorner, ResizeEdge, ResizeGrowth, ResizeHandleProps, resize_handle,
};
use telar_devtools::{InspectionMarksProps, inspection_marks, use_workbench_tokens};

use crate::canvas::frame::{
    BEZEL_COLOR, BEZEL_RADIUS, BORDER, HANDLE, KEY_STEP, Resize, STAGE_MARGIN, VIEWPORT_MIN,
    checker, edge, follow_custom_room, follow_zoom,
};
use crate::canvas::guides::{self, Measured};
use crate::canvas::surface_frame::{SurfaceFrameProps, surface_frame};
use crate::interactions::frame_layer::{FrameLayerProps, frame_layer};
use crate::state::WorkshopState;
use crate::strings::{self, VIEWPORT_HEIGHT, VIEWPORT_WIDTH};

/// The stage of a preview shown in a frame: its canvas centered inside a viewport frame, or a device's bezel, at the size the toolbar, the handles or the preview ask for or else filling the stage, zoomed as the toolbar asks, with handles that resize it and the rulers along its edges.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub canvas: Rc<NestedCanvas>,
    /// What the preview is built against: the viewport and the background it is shown in.
    pub globals: Globals,
    /// Kept at the largest canvas the stage shows whole.
    pub custom_room: RwSignal<Option<Size>>,
    /// Kept at the zoom the canvas is shown at.
    pub scale: RwSignal<f32>,
}

let (state, canvas) = (props.state, props.canvas);
let (custom_room, scale) = (props.custom_room, props.scale);
let (viewport, background) = (props.globals.viewport(), props.globals.background());
let settings = state.canvas_settings();
let device = memo(move || settings.with(|settings| settings.device().is_some()));
let fixed = memo(move || viewport.get().is_some());
let (stage, frame) = (signal(Rect::default()), signal(Rect::default()));
follow_custom_room(settings, stage, custom_room);
follow_zoom(settings, viewport, stage, device, scale, &canvas);

let edge = move || edge(device.get());
let side = move |of: fn(Size) -> f32| match viewport.get() {
    Some(size) => SizeDimension::Px(of(size) * scale.get() + 2.0 * edge()),
    None => SizeDimension::Auto,
};
let grow = move || if fixed.get() { 0.0 } else { 1.0 };
let least = move || match fixed.get() {
    true => SizeDimension::Auto,
    false => SizeDimension::Px(0.0),
};
let backing = move |rect| checker(rect, edge(), background.get());
let rulers = guides::rulers(
    settings,
    Rc::downgrade(&canvas),
    Measured { frame, stage, edge },
    STAGE_MARGIN,
);

let resize = Resize {
    settings,
    viewport: frame,
    room: custom_room,
    scale,
};
let (size, room) = (resize.size(), resize.bounds());
let corner = ResizeCorner::new();
let least_size = Size::new(VIEWPORT_MIN, VIEWPORT_MIN);
let corner_radius = move || if device.get() { BEZEL_RADIUS } else { 0.0 };

[view]
col grow:1 min_width:0 min_height:0 clip:(Clip::both().paint_only())
    col grow:1 min_width:0 min_height:0 pad:STAGE_MARGIN align:center justify:center track_rect:stage
        row grow:(grow()) shrink:(grow()) min_width:(least()) min_height:(least()) width:(if $fixed { SizeDimension::Auto } else { SizeDimension::Percent(1.0) })
            col grow:(grow()) min_width:(least()) min_height:(least())
                col track_rect:frame pad:(edge()) width:(side(|size| size.width)) height:(side(|size| size.height)) grow:(grow()) shrink:(grow())
                        min_width:(least()) min_height:(least()) fill:($device.then_some(BEZEL_COLOR)) radius:(corner_radius())
                        stroke:((!$device).then(|| use_workbench_tokens().border_subtle)) stroke_width:BORDER
                    canvas absolute:fill a11y:hidden paint:backing
                    col grow:1 min_width:0 min_height:0 width:100%
                        col grow:1 min_width:0 min_height:0 width:100%
                            if $fixed
                                surface_frame canvas:(canvas.clone()) sized shrink:0
                            else
                                surface_frame canvas:(canvas.clone()) grow:1 min_width:0 min_height:0 width:100%
                        frame_layer state:(state.clone())
                    inspection_marks inspection:(state.inspection())
                view handle with:(ResizeEdge::Bottom, VIEWPORT_HEIGHT)
            view handle with:(ResizeEdge::End, VIEWPORT_WIDTH)
    col absolute:fill input_transparent
        canvas absolute:fill a11y:hidden paint:rulers

[view "handle" with:(along: ResizeEdge, name: &'static str)]
resize_handle edge:along content_size:size edits:(resize.edits()) min:least_size max:room growth:ResizeGrowth::Centered scale:scale
        step:KEY_STEP thickness:HANDLE corner:corner radius:(corner_radius()) label:(strings::text(name))
