//! The thumbnail an [`attachment`](crate::attachment) reads from the picture it is handed as a file.

use std::sync::Arc;

use telar::files::PickedFile;
use telar::{ImageData, RwSignal, Size};

/// Reads `file` and decodes it into `into`, off the UI thread where the target has threads, keeping no more pixels than the box `drawn` reads shows at the surface's scale factor; `into` stays as it was for a file that cannot be read or decoded. Read again only when that box grows past the one it was last read for, so a box that shrinks keeps the sharper picture. Dropped with the attachment, a read still under way writes nothing.
#[cfg(feature = "pictures")]
pub(crate) fn read_into(
    file: &PickedFile,
    drawn: impl Fn() -> Size + 'static,
    into: RwSignal<Option<Arc<ImageData>>>,
) {
    use std::cell::Cell;
    use std::rc::Rc;

    let file = file.clone();
    let asked = Cell::new((0, 0));
    let under_way: Rc<Cell<Option<telar::Task>>> = Rc::default();
    let reading = Rc::clone(&under_way);
    telar::effect(move || {
        let factor = telar::use_surface_scale_factor();
        let drawn = drawn();
        let needed = (pixels(drawn.width, factor), pixels(drawn.height, factor));
        let (width, height) = asked.get();
        if needed.0 == 0 || needed.1 == 0 || (needed.0 <= width && needed.1 <= height) {
            return;
        }
        let covering = (needed.0.max(width), needed.1.max(height));
        asked.set(covering);
        if let Some(task) = reading.replace(Some(read(&file, covering, into))) {
            task.cancel();
        }
    });
    telar::on_cleanup(move || {
        if let Some(task) = under_way.take() {
            task.cancel();
        }
    });
}

#[cfg(feature = "pictures")]
fn pixels(length: f32, factor: f32) -> u32 {
    (length * factor).ceil().max(0.0) as u32
}

#[cfg(feature = "pictures")]
fn read(
    file: &PickedFile,
    (width, height): (u32, u32),
    into: RwSignal<Option<Arc<ImageData>>>,
) -> telar::Task {
    use telar::AssetDecoder;

    let file = file.clone();
    telar::spawn_answer(
        move |answer| {
            file.read(Box::new(move |bytes| {
                let decoded = bytes.ok().and_then(|bytes| {
                    telar_dynamic::ThumbnailDecoder::covering(width, height)
                        .decode(&bytes)
                        .ok()
                });
                answer.send(decoded);
            }))
        },
        move |decoded: Option<Arc<ImageData>>| {
            if decoded.is_some() {
                into.set(decoded);
            }
        },
    )
}

/// Draws no thumbnail: a build without the `pictures` feature has no decoder, so the attachment keeps the mark for a picture.
#[cfg(not(feature = "pictures"))]
pub(crate) fn read_into(
    _file: &PickedFile,
    _drawn: impl Fn() -> Size + 'static,
    _into: RwSignal<Option<Arc<ImageData>>>,
) {
}
