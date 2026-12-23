use super::*;

#[test]
fn a_body_that_is_not_a_bitmap_fails_rather_than_producing_an_empty_raster() {
    assert!(
        ImageDecoder.decode(b"<html>404 Not Found</html>").is_err(),
        "an error page is not a bitmap"
    );
}

/// The format knobs, checked where it matters: that turning one on actually reaches `image`.
///
/// A feature that forwards nowhere looks identical to one that works — [`ImageDecoder`] keeps compiling either way, and the difference only shows as a decode failure on a user's file. GIF stands in for all thirteen: it is behind `image-gif` exactly as the others are behind theirs, and `image` can encode it, so the test can make its own input instead of carrying hand-written bytes for a format nobody can read in review.
#[cfg(feature = "image-gif")]
#[test]
fn a_format_behind_a_feature_decodes_once_that_feature_is_on() {
    let source = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        2,
        3,
        image::Rgba([10, 20, 30, 255]),
    ));
    let mut bytes = Vec::new();
    source
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Gif,
        )
        .expect("the gif encoder is part of the same feature");

    let decoded = ImageDecoder
        .decode(&bytes)
        .expect("gif decodes with `image-gif` on");
    assert_eq!((decoded.width(), decoded.height()), (2, 3));
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::DynamicImage::ImageLuma8(image::GrayImage::new(width, height))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

#[test]
fn a_bitmap_wider_than_the_limit_is_rejected_before_it_is_allocated() {
    assert!(ImageDecoder.decode(&png(MAX_DIMENSION + 1, 1)).is_err());
    assert!(ImageDecoder.decode(&png(1, MAX_DIMENSION + 1)).is_err());
}

#[test]
fn a_bitmap_at_the_limit_still_decodes() {
    let decoded = ImageDecoder.decode(&png(MAX_DIMENSION, 1)).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (MAX_DIMENSION, 1));
}

fn sides(decoded: &ImageData) -> (u32, u32) {
    (decoded.width(), decoded.height())
}

#[test]
fn a_thumbnail_keeps_the_fewest_pixels_that_still_cover_its_box() {
    let wide = ThumbnailDecoder::covering(50, 50)
        .decode(&png(400, 200))
        .unwrap();
    assert_eq!(sides(&wide), (100, 50));
    let tall = ThumbnailDecoder::covering(50, 50)
        .decode(&png(200, 400))
        .unwrap();
    assert_eq!(sides(&tall), (50, 100));
}

#[test]
fn a_thumbnail_for_a_band_follows_the_band_wider_than_the_picture_is() {
    let decoded = ThumbnailDecoder::covering(300, 60)
        .decode(&png(1200, 1200))
        .unwrap();
    assert_eq!(sides(&decoded), (300, 300));
}

#[test]
fn a_picture_smaller_than_its_box_is_never_enlarged() {
    let decoded = ThumbnailDecoder::covering(500, 500)
        .decode(&png(40, 20))
        .unwrap();
    assert_eq!(sides(&decoded), (40, 20));
}

#[test]
fn a_thumbnail_is_held_to_the_same_limits_as_any_picture() {
    assert!(
        ThumbnailDecoder::covering(10, 10)
            .decode(&png(MAX_DIMENSION + 1, 1))
            .is_err()
    );
    assert!(
        ThumbnailDecoder::covering(10, 10)
            .decode(b"<html>404 Not Found</html>")
            .is_err()
    );
}
