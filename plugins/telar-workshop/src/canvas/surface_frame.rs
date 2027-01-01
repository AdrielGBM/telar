use std::rc::Rc;

use telar::{LayoutError, LayoutStyle, NestedCanvas, SurfaceFrame};

/// A canvas as a box of the page: its own size times its zoom where `sized`, so the zoom never rounds its logical size, and otherwise as large as it is placed, the canvas's size following it.
#[telar::component]
pub(crate) fn surface_frame(
    canvas: Rc<NestedCanvas>,
    #[props(default)] sized: bool,
) -> Result<SurfaceFrame, LayoutError> {
    match sized {
        true => SurfaceFrame::sized(canvas, LayoutStyle::new()),
        false => SurfaceFrame::filling(canvas, LayoutStyle::new()),
    }
}
