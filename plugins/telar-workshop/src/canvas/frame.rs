//! What the stage a canvas sits on works out: how large the canvas and the frame around it are, at the size and the zoom the toolbar, the handles or the preview ask for, and what shows through a transparent one.

use std::rc::Rc;

use telar::{
    Color, Memo, NestedCanvas, Reactive, Rect, RectStyle, RenderNode, RwSignal, ShapeStyle, Size,
    effect, memo,
};
use telar_components::SizeEdit;
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::settings::{CanvasSettings, CanvasSize, fit_scale};

pub(super) const STAGE_MARGIN: f32 = WORKBENCH_GRID * 2.0;
pub(super) const HANDLE: f32 = WORKBENCH_GRID;
pub(super) const BORDER: f32 = 1.0;
const BEZEL: f32 = WORKBENCH_GRID * 1.5;
pub(super) const VIEWPORT_MIN: f32 = WORKBENCH_GRID * 4.0;
pub(super) const BEZEL_RADIUS: f32 = WORKBENCH_GRID * 3.0;
pub(super) const BEZEL_COLOR: Color = Color::rgb(0.11, 0.11, 0.12);
pub(super) const KEY_STEP: f32 = WORKBENCH_GRID;
const CHECKER: f32 = WORKBENCH_GRID * 2.0;

/// `size` kept at least [`VIEWPORT_MIN`] each way and at most `room`.
pub(super) fn clamp_viewport(size: Size, room: Size) -> Size {
    let clamp = |value: f32, max: f32| value.clamp(VIEWPORT_MIN, max.max(VIEWPORT_MIN));
    Size::new(
        clamp(size.width, room.width),
        clamp(size.height, room.height),
    )
}

/// Keeps `custom_room` at the largest canvas the stage shows whole at the zoom the toolbar asks for, in the canvas's logical px, once the stage has been laid out. A custom size has no bezel, so it is measured inside a hairline frame.
pub(super) fn follow_custom_room(
    settings: RwSignal<CanvasSettings>,
    stage: RwSignal<Rect>,
    custom_room: RwSignal<Option<Size>>,
) {
    let zoom = memo(move || settings.with(|settings| settings.zoom.fixed_scale().unwrap_or(1.0)));
    effect(move || {
        let stage = stage.get();
        let measured = stage.width > 0.0 && stage.height > 0.0;
        custom_room.set_if_changed(measured.then(|| logical(room(stage, BORDER), zoom.get())));
    });
}

/// Keeps the canvas at the zoom the toolbar asks for: a fixed one, or, to fit, actual size unless the stage cannot show the whole canvas at that.
pub(super) fn follow_zoom(
    settings: RwSignal<CanvasSettings>,
    viewport: RwSignal<Option<Size>>,
    stage: RwSignal<Rect>,
    device: Memo<bool>,
    scale: RwSignal<f32>,
    canvas: &Rc<NestedCanvas>,
) {
    let zoom = memo(move || settings.with(|settings| settings.zoom));
    let canvas = Rc::downgrade(canvas);
    effect(move || {
        let next = zoom.get().fixed_scale().unwrap_or_else(|| {
            viewport.get().map_or(1.0, |size| {
                fit_scale(size, room(stage.get(), edge(device.get())))
            })
        });
        scale.set_if_changed(next);
        if let Some(canvas) = canvas.upgrade() {
            canvas.set_scale(next);
        }
    });
}

/// How far the frame's box sits outside the canvas on each side: a bezel around a device, a hairline otherwise.
pub(super) fn edge(device: bool) -> f32 {
    if device { BEZEL } else { BORDER }
}

/// The largest canvas a stage of `stage` shows whole inside a frame `edge` thick, in the stage's px.
fn room(stage: Rect, edge: f32) -> Size {
    let chrome = 2.0 * STAGE_MARGIN + HANDLE + 2.0 * edge;
    Size::new(stage.width - chrome, stage.height - chrome)
}

/// What a handle reads and writes: the settings it sets a custom size in, the frame's box, the room the stage gives a custom size and the zoom the canvas is shown at.
#[derive(Clone, Copy)]
pub(super) struct Resize {
    pub(super) settings: RwSignal<CanvasSettings>,
    pub(super) viewport: RwSignal<Rect>,
    pub(super) room: RwSignal<Option<Size>>,
    pub(super) scale: RwSignal<f32>,
}

impl Resize {
    /// The canvas's size, in its own logical px, as it is when a stroke asks.
    pub(super) fn size(self) -> Reactive<Size> {
        Reactive::of(move || {
            let device = self
                .settings
                .peek_with(|settings| settings.device().is_some());
            logical(inner(self.viewport.peek(), edge(device)), self.scale.peek())
        })
    }

    /// The largest size the stage has room for.
    pub(super) fn bounds(self) -> Reactive<Size> {
        Reactive::of(move || self.largest())
    }

    /// Writes each size into the settings. A canceled drag puts back those it started from, a preset or the preview's own size included.
    pub(super) fn edits(self) -> SizeEdit<CanvasSettings> {
        SizeEdit::new(self.settings, move |settings, size| {
            self.apply(settings, size)
        })
    }

    fn largest(&self) -> Size {
        self.room.peek().unwrap_or(Size::ZERO)
    }

    /// Writes `size` into `settings` as a custom size, within the room the canvas has.
    fn apply(&self, settings: &mut CanvasSettings, size: Size) {
        let size = clamp_viewport(size, self.largest());
        settings.size = CanvasSize::Custom {
            width: size.width,
            height: size.height,
        };
        settings.rotated = false;
    }
}

/// A transparent background shows through to the checker; anything else covers it, so it is not drawn.
pub(super) fn checker(rect: Rect, edge: f32, background: Option<Color>) -> RenderNode {
    if background.is_none_or(|color| color.a >= 1.0) {
        return RenderNode::Empty;
    }
    let tokens = use_workbench_tokens();
    let inside = inner(rect, edge);
    let area = Rect::new(rect.x + edge, rect.y + edge, inside.width, inside.height);
    let mut cells = vec![RenderNode::rect(
        area,
        RectStyle::default().with_fill(tokens.checker_a),
    )];
    let (columns, rows) = (
        (area.width / CHECKER).ceil() as usize,
        (area.height / CHECKER).ceil() as usize,
    );
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let (x, y) = (column as f32 * CHECKER, row as f32 * CHECKER);
            let cell = Rect::new(
                area.x + x,
                area.y + y,
                CHECKER.min(area.width - x),
                CHECKER.min(area.height - y),
            );
            cells.push(RenderNode::rect(
                cell,
                RectStyle::default().with_fill(tokens.checker_b),
            ));
        }
    }
    RenderNode::group(cells)
}

fn inner(rect: Rect, edge: f32) -> Size {
    Size::new(
        (rect.width - 2.0 * edge).max(0.0),
        (rect.height - 2.0 * edge).max(0.0),
    )
}

/// `shown` outer px, at `scale`, in the canvas's logical px.
fn logical(shown: Size, scale: f32) -> Size {
    Size::new(shown.width / scale, shown.height / scale)
}
