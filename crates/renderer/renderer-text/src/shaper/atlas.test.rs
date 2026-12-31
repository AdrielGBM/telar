use geometry_core::Rect;
use renderer_core::{Color, TextStyle};

use super::*;
use crate::shaper::TextShaper;

#[test]
fn nothing_touches_a_glyph_in_the_atlas() {
    let mut shaper = TextShaper::new();
    let mut glyphs = Vec::new();
    let rect = Rect::new(0.0, 0.0, 2000.0, 40.0);
    let style = TextStyle::new(17.0, Color::BLACK);
    let alphabet = "MHEFTILabdefghijklmnopqrstuvwxyz";
    shaper.layout_glyphs(alphabet, None, rect, &style, 1.0, &mut glyphs);
    let texel = |at: f32| (at * ATLAS_SIZE as f32).round() as u32;
    let alpha = |x: u32, y: u32| shaper.atlas.pixels[((y * ATLAS_SIZE + x) * 4 + 3) as usize];
    for glyph in glyphs {
        let [left, top] = glyph.uv_min.map(texel);
        let [right, bottom] = glyph.uv_max.map(texel);
        for y in top - 1..=bottom {
            assert_eq!((alpha(left - 1, y), alpha(right, y)), (0, 0));
        }
        for x in left - 1..=right {
            assert_eq!((alpha(x, top - 1), alpha(x, bottom)), (0, 0));
        }
    }
}
