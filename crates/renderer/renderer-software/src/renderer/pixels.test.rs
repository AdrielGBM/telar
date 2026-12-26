use super::*;

fn noise(width: u32, height: u32, mut seed: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(width, height).expect("a pixmap");
    for pixel in pixmap.pixels_mut() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [red, green, blue, alpha] = seed.to_be_bytes();
        *pixel = tiny_skia::ColorU8::from_rgba(red, green, blue, alpha).premultiply();
    }
    pixmap
}

/// The same thing through a mask the size of the layer, which is what the pixels have to equal.
fn through_a_mask(layer: &mut Pixmap, source: PixmapRef<'_>, origin: (i32, i32)) {
    let mut placed = Pixmap::new(layer.width(), layer.height()).expect("a pixmap");
    placed.draw_pixmap(
        origin.0,
        origin.1,
        source,
        &tiny_skia::PixmapPaint {
            blend_mode: tiny_skia::BlendMode::Source,
            ..Default::default()
        },
        tiny_skia::Transform::identity(),
        None,
    );
    layer.apply_mask(&tiny_skia::Mask::from_pixmap(
        placed.as_ref(),
        tiny_skia::MaskType::Alpha,
    ));
}

#[test]
fn a_layer_shows_only_what_its_source_covers_wherever_it_lies() {
    let layer = noise(37, 29, 1);
    for (width, height) in [(37, 29), (12, 9), (60, 50)] {
        let source = noise(width, height, 2);
        for origin in [
            (0, 0),
            (5, 7),
            (-6, -4),
            (30, 25),
            (-11, 20),
            (37, 0),
            (0, 29),
            (-60, 0),
            (0, -50),
            (500, -500),
        ] {
            let (mut shown, mut masked) = (layer.clone(), layer.clone());
            show_through(&mut shown, source.as_ref(), origin);
            through_a_mask(&mut masked, source.as_ref(), origin);
            assert!(
                shown.data() == masked.data(),
                "a {width}x{height} source at {origin:?}"
            );
        }
    }
}
