//! Decoding a bitmap into the premultiplied pixels a renderer draws.

use std::io::Cursor;
use std::sync::Arc;

use image::{DynamicImage, ImageReader, Limits};
use telar::ImageData;
use telar::{AssetDecoder, AssetError};

const MAX_DIMENSION: u32 = 8192;
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;

/// Decodes bitmap bytes into the `Arc<ImageData>` the `Image` widget takes.
///
/// A side beyond 8192 pixels, or a decode needing more than 256 MiB, is refused before the pixels are allocated, so a small hostile file cannot claim a huge raster.
///
/// Which formats it understands is a build decision: PNG and JPEG always, plus whatever `image-*` feature the application turned on. A format nobody enabled is not a compile error — `image` dispatches on what was compiled in, so it comes back as a decode failure here, on the one file the user happened to open.
pub struct ImageDecoder;

impl AssetDecoder for ImageDecoder {
    fn kind(&self) -> &'static str {
        "image"
    }

    type Output = Arc<ImageData>;

    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError> {
        drawn(decoded(bytes)?)
    }
}

/// Decodes bitmap bytes as [`ImageDecoder`] does, then keeps only as many pixels as a box of the size it was made [`covering`](Self::covering) shows when the picture fills it cropped: the fewest that still cover the box, in the picture's own proportions. A picture no larger than that is kept as it is, never enlarged.
///
/// What a thumbnail is decoded with, so a photo shown as a small tile holds a tile's worth of pixels rather than the camera's.
pub struct ThumbnailDecoder {
    width: u32,
    height: u32,
}

impl ThumbnailDecoder {
    /// A decoder for a picture drawn into a box of `width` by `height` device pixels, each side at least one.
    pub fn covering(width: u32, height: u32) -> Self {
        Self {
            width: width.max(1),
            height: height.max(1),
        }
    }

    fn shrunk(&self, picture: DynamicImage) -> DynamicImage {
        let (width, height) = (picture.width(), picture.height());
        let (box_width, box_height) = (u64::from(self.width), u64::from(self.height));
        let wider_box = box_width * u64::from(height) >= box_height * u64::from(width);
        let (to_width, to_height) = match wider_box {
            true => (
                box_width,
                (u64::from(height) * box_width).div_ceil(u64::from(width)),
            ),
            false => (
                (u64::from(width) * box_height).div_ceil(u64::from(height)),
                box_height,
            ),
        };
        if to_width >= u64::from(width) {
            return picture;
        }
        picture.thumbnail_exact(to_width as u32, to_height as u32)
    }
}

impl AssetDecoder for ThumbnailDecoder {
    fn kind(&self) -> &'static str {
        "image"
    }

    type Output = Arc<ImageData>;

    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError> {
        drawn(self.shrunk(decoded(bytes)?))
    }
}

fn failure(e: &dyn std::fmt::Display) -> AssetError {
    AssetError::permanent(format!("failed to decode image: {e}"))
}

fn decoded(bytes: &[u8]) -> Result<DynamicImage, AssetError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| failure(&e))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    reader.decode().map_err(|e| failure(&e))
}

fn drawn(picture: DynamicImage) -> Result<Arc<ImageData>, AssetError> {
    let rgba = picture.into_rgba8();
    let (width, height) = rgba.dimensions();
    ImageData::new(rgba.into_raw(), width, height)
        .map(Arc::new)
        .map_err(|e| failure(&e))
}

#[cfg(test)]
#[path = "image.test.rs"]
mod tests;
