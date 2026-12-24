//! [`Picture`]: what a visitor saw, kept as a file.

use std::path::Path;

use super::{Frame, PlayError, PlayResult};

/// What was on screen at one moment, drawn on the processor in the faces the application declares, as a PNG at one pixel per logical pixel.
#[derive(Clone)]
pub struct Picture {
    png: Vec<u8>,
}

impl Picture {
    pub(super) fn of(frame: &Frame) -> Result<Self, PlayError> {
        let png = frame
            .to_png()
            .map_err(|error| PlayError::new(format!("no picture was drawn: {error}")))?;
        Ok(Self { png })
    }

    /// The picture as the bytes of a PNG file.
    pub fn png(&self) -> &[u8] {
        &self.png
    }

    /// Writes the picture to `path`, making the folders on the way to it.
    pub fn save(&self, path: impl AsRef<Path>) -> PlayResult {
        let path = path.as_ref();
        let failed = |error: std::io::Error| {
            PlayError::new(format!(
                "the picture was not written to {}: {error}",
                path.display()
            ))
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        std::fs::write(path, &self.png).map_err(failed)
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("bytes", &self.png.len())
            .finish()
    }
}
