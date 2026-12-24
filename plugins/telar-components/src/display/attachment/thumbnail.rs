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

    let file = file.clone();
    let asked = Cell::new((0, 0));
    let reading = Cell::new(None::<telar::Task>);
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
        let decoder = telar_dynamic::ThumbnailDecoder::covering(covering.0, covering.1);
        if let Some(task) = reading.replace(Some(read(&file, decoder, into))) {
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
    decoder: impl telar::AssetDecoder<Output = Arc<ImageData>>,
    into: RwSignal<Option<Arc<ImageData>>>,
) -> telar::Task {
    let file = file.clone();
    let decoded = async move {
        let (sender, decoded) = telar::answer();
        telar::run_on_worker(move |_| {
            file.read(Box::new(move |bytes| {
                sender.send(bytes.ok().and_then(|bytes| picture_in(&bytes, &decoder)));
            }));
        })
        .await;
        decoded.await.ok().flatten()
    };
    telar::spawn_future(decoded, move |picture: Option<Arc<ImageData>>| {
        if picture.is_some() {
            into.set(picture);
        }
    })
}

/// `None` however the decoding fails, a panic over a file nobody vouched for included.
#[cfg(feature = "pictures")]
fn picture_in(
    bytes: &[u8],
    decoder: &impl telar::AssetDecoder<Output = Arc<ImageData>>,
) -> Option<Arc<ImageData>> {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let decoded = catch_unwind(AssertUnwindSafe(|| decoder.decode(bytes)));
    decoded.ok()?.ok()
}

/// Draws no thumbnail: a build without the `pictures` feature has no decoder, so the attachment keeps the mark for a picture.
#[cfg(not(feature = "pictures"))]
pub(crate) fn read_into(
    _file: &PickedFile,
    _drawn: impl Fn() -> Size + 'static,
    _into: RwSignal<Option<Arc<ImageData>>>,
) {
}

#[cfg(all(test, feature = "pictures"))]
#[path = "thumbnail.test.rs"]
mod tests;
