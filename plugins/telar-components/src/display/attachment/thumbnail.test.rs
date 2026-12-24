use std::io;
use std::sync::mpsc;
use std::time::Duration;

use telar::files::{PickedSource, Reply};
use telar::{AssetDecoder, AssetError};

use super::*;

struct Handed;

impl PickedSource for Handed {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(Ok(b"no picture".to_vec()));
    }
}

struct Refuses;

impl AssetDecoder for Refuses {
    type Output = Arc<ImageData>;

    fn kind(&self) -> &'static str {
        "image"
    }

    fn decode(&self, _: &[u8]) -> Result<Self::Output, AssetError> {
        Err(AssetError::permanent("not a picture"))
    }
}

struct Panics;

impl AssetDecoder for Panics {
    type Output = Arc<ImageData>;

    fn kind(&self) -> &'static str {
        "image"
    }

    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError> {
        panic!("{} bytes no decoder was written for", bytes.len())
    }
}

/// What is shown once a file has been read and `decoder` is done with it.
fn shown_after(decoder: impl AssetDecoder<Output = Arc<ImageData>>) -> Option<Arc<ImageData>> {
    let file = PickedFile::new("photo.png", None, Arc::new(Handed));
    let shown = telar::signal(None);
    let (wake, woken) = mpsc::channel();
    telar::backend::set_task_waker(move || {
        let _ = wake.send(());
    });
    let task = read(&file, decoder, shown);
    while task.is_pending() {
        woken
            .recv_timeout(Duration::from_secs(5))
            .expect("the read ends");
        telar::backend::drain_tasks();
    }
    shown.peek()
}

#[test]
fn a_picture_whose_decoder_fails_or_panics_is_no_picture() {
    assert!(shown_after(Refuses).is_none());
    assert!(shown_after(Panics).is_none());
}
