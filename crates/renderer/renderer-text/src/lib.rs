//! Text: font resolution, shaping through cosmic-text, and the glyph atlas both backends sample.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

pub mod colr;
pub mod fonts;
mod measure;
mod shaper;

pub use fonts::font_families;
pub use measure::{
    ShaperMetrics, font_family_available, measure_ink_bounds, measure_min_content, measure_text,
};
pub use shaper::{
    ATLAS_SIZE, ColrGlyph, DecorationStroke, GlyphAtlas, GlyphInfo, LINE_HEIGHT_FACTOR,
    TextCacheKey, TextShaper, TextShaperConfig, make_text_cache_key, text_style_bits,
};

/// Re-export of fontdb::ID so consumers of this crate do not need a direct cosmic-text dependency.
pub use cosmic_text::fontdb;
