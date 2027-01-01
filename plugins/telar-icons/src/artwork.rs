//! [`artwork`]: what an icon draws, and the weight a theme draws its strokes at.

use std::sync::Arc;

use telar::SvgData;

use crate::IconName;

/// How a theme draws the strokes of every icon, which an application supplies as a `#[theme(extension)]` field: one weight for all of them, whichever set they come from. An icon that sets its own `stroke_width` or `stroke_in_pixels` draws with it instead.
///
/// An icon with no stroke, for its shapes are filled or it is drawn as pixels, is drawn as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct IconTokens {
    /// The width of every stroke, in the units the icon is drawn in, or in px where `stroke_in_pixels` says so. `None` is the width each was drawn with.
    pub stroke_width: Option<f32>,
    /// Whether a stroke is as many px wide as its width says at any size, rather than growing with the icon. `None` lets it grow.
    #[token(or = || false)]
    pub stroke_in_pixels: Option<bool>,
}

/// Artwork ready to draw, and whether it takes the color around it.
///
/// `monochrome` is decided where the icon was resolved: from the set's `palette` when it declares one, else from whether the SVG paints in `currentColor`. The renderer tints flat — every paint of the artwork becomes the one color — so only a monochrome icon is tinted unasked.
#[derive(Clone)]
pub(crate) struct Glyph {
    pub svg: Arc<SvgData>,
    pub monochrome: bool,
}

telar::released_static! {
    /// What an icon with nothing to draw yet draws: nothing, in a box of any size.
    pub(crate) static EMPTY: Arc<SvgData> = Arc::new(SvgData::from_baked_vector((1.0, 1.0), Vec::new()));
}

/// The artwork `name` stands for as it reads now, for a widget that draws an icon into a shape of its own rather than through [`icon()`](crate::icon()), such as a drawn mark a theme maps to an icon.
///
/// A baked id's artwork, or what the runtime source answers for a named one, subscribing the caller to the id and to that answer; `None` until it arrives, and when nothing can answer for it. It is the artwork as its set draws it: tinting it, as [`icon()`](crate::icon()) does a monochrome one, is the caller's to decide.
pub fn artwork(name: &IconName) -> Option<Arc<SvgData>> {
    resolved(name).map(|glyph| glyph.svg)
}

pub(crate) fn resolved(name: &IconName) -> Option<Glyph> {
    match name {
        IconName::Baked {
            svg, monochrome, ..
        } => Some(Glyph {
            svg: Arc::clone(svg),
            monochrome: *monochrome,
        }),
        IconName::Named(id) => crate::runtime::resolve(&id.get()),
    }
}
