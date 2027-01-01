[logic]
use std::rc::{Rc, Weak};

use telar::{NestedCanvas, RwSignal, Size};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::settings::{CanvasSettings, CanvasSize};
use crate::strings::{self, VIEWPORT_RESET};

/// The canvas's size as `W × H`, in its own logical px whatever the zoom, and the zoom where it is not actual size, which resets the viewport when pressed.
pub(crate) struct Props {
    pub settings: RwSignal<CanvasSettings>,
    pub canvas: Rc<NestedCanvas>,
    /// The zoom the canvas is shown at.
    pub scale: RwSignal<f32>,
}

let (settings, scale) = (props.settings, props.scale);
let canvas: Weak<NestedCanvas> = Rc::downgrade(&props.canvas);
let said = move || {
    let size = canvas.upgrade().map_or(Size::ZERO, |canvas| canvas.size());
    let size = format!("{} × {}", size.width.round(), size.height.round());
    let percent = (scale.get() * 100.0).round();
    match percent == 100.0 {
        true => size,
        false => format!("{size} · {percent}%"),
    }
};
let reset = move |_| {
    settings.update(|settings| {
        settings.size = CanvasSize::Preview;
        settings.rotated = false;
    })
};

[style]
use crate::styles::mono;

[view]
row pad_x:(WORKBENCH_GRID / 2.0) role:button a11y_label:(strings::text(VIEWPORT_RESET)) on_press:reset
    text @mono "{said()}" color:(use_workbench_tokens().text_muted) text_wrap:nowrap
