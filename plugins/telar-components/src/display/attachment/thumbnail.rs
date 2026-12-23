//! The thumbnail an [`attachment`](crate::attachment) reads from the picture it is handed as a file.

use std::sync::Arc;

use telar::files::PickedFile;
use telar::{ImageData, RwSignal};

/// Reads `file` and decodes it into `into` once it is decoded, off the UI thread where the target has threads; `into` stays as it was for a file that cannot be read or decoded. Dropped with the attachment, a read still under way writes nothing.
#[cfg(feature = "pictures")]
pub(crate) fn read_into(file: &PickedFile, into: RwSignal<Option<Arc<ImageData>>>) {
    use std::cell::Cell;
    use telar::AssetDecoder;

    let file = file.clone();
    let task = telar::spawn_answer(
        move |answer| {
            file.read(Box::new(move |bytes| {
                let decoded = bytes
                    .ok()
                    .and_then(|bytes| telar_dynamic::ImageDecoder.decode(&bytes).ok());
                answer.send(decoded);
            }))
        },
        move |decoded: Option<Arc<ImageData>>| {
            if decoded.is_some() {
                into.set(decoded);
            }
        },
    );
    let task = Cell::new(Some(task));
    telar::on_cleanup(move || {
        if let Some(task) = task.take() {
            task.cancel();
        }
    });
}

/// Draws no thumbnail: a build without the `pictures` feature has no decoder, so the attachment keeps the mark for a picture.
#[cfg(not(feature = "pictures"))]
pub(crate) fn read_into(_file: &PickedFile, _into: RwSignal<Option<Arc<ImageData>>>) {}
