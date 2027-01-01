[logic]
use telar::{NodeId, use_inherited_text_style};

use crate::IconName;
use crate::artwork::{EMPTY, IconTokens, resolved};

/// Draws the icon `name` in a square `icon_size` px on a side, a monochrome one tinted like the text around it.
///
/// An id that was not baked is resolved by the runtime source the application installed (the `runtime` feature); until it arrives, and when nothing can answer for it, the box is drawn empty at its full size, so nothing around it moves when it lands.
///
/// It is decoration a screen reader skips until the call names it with `a11y_label`, `.a11y_label(…)` from Rust, which makes it a picture by that name: name the icon that is the only thing saying something, such as a button with no text.
#[props(former(size = icon_size))]
pub struct Props {
    /// The icon, `set:name`: `name:"mdi:home"`. A bare name, `name:"home"`, is read in `[telar.icons] default_set`.
    #[props(into)]
    pub name: IconName,
    /// The side of the box in px. Unset (`0`), the theme's `icon_size`.
    #[props(into, default)]
    pub icon_size: Reactive<f32>,
    /// The color the icon is drawn in, as a silhouette. `None` (the default): a monochrome icon takes the color of the text around it, and one of a palette set keeps its own colors.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// The width of every stroke of the icon, in the units it is drawn in: `2` is the weight of a set drawn at 2 in a box of 24, whatever `icon_size` draws it at. In px where `stroke_in_pixels` says so. Unset, the theme's [`IconTokens`], and without one the width each stroke was drawn with.
    ///
    /// It is for an icon drawn in strokes: one whose shapes are filled, or that is drawn as pixels, has none to widen and is drawn as it is, which the bake warns of.
    #[props(some, into, default)]
    pub stroke_width: Option<Reactive<f32>>,
    /// Whether each stroke is as many px wide as its width says, and its dashes as long, at any `icon_size`, rather than growing with the icon. Unset, the theme's [`IconTokens`], and without one it grows.
    #[props(some, into, default)]
    pub stroke_in_pixels: Option<Reactive<bool>>,
}

let (icon_size, color) = (props.icon_size, props.color);
let (stroke_width, stroke_in_pixels) = (props.stroke_width, props.stroke_in_pixels);
let id = props.name.clone();
let sets_strokes = stroke_width.is_some() || stroke_in_pixels.is_some();
let glyph = {
    let name = props.name.clone();
    move || resolved(&name)
};
let drawn = {
    let glyph = glyph.clone();
    move || glyph().map_or_else(|| EMPTY.get(), |glyph| glyph.svg)
};
let node = signal(None::<NodeId>);
let tint = {
    let glyph = glyph.clone();
    move || match color {
        Some(color) => Some(color.get()),
        None if glyph()?.monochrome => node
            .get()
            .map(|node| use_inherited_text_style(node).color.solid_color()),
        None => None,
    }
};
let weight = move || {
    if sets_strokes && glyph().is_some_and(|glyph| !glyph.svg.has_strokes()) {
        crate::runtime::warn_no_strokes(&id.id());
    }
    match stroke_width {
        Some(width) => Some(width.get()),
        None => IconTokens::current().stroke_width,
    }
};
let in_pixels = move || match stroke_in_pixels {
    Some(in_pixels) => in_pixels.get(),
    None => IconTokens::current().stroke_in_pixels(),
};
let side = move || match icon_size.get() {
    side if side > 0.0 => side,
    _ => use_theme_tokens().icon_size(),
};

[view]
box width:(side()) height:(side()) shrink:0 a11y:decorative track_node_id:node
    svg src:(drawn()) color:(tint()) stroke_width:(weight()) stroke_in_pixels:(in_pixels()) width:100% height:100%
