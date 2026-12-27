//! [`icon`]: one icon, sized like text, colored like the text around it when it is monochrome, and silent to a screen reader unless it is given a name.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, Color, LayoutError, LayoutItem, LayoutStyle, NodeId, ObjectFit, Props, Reactive,
    RectStyle, SizeDimension, StyledContainer, Svg, SvgData, box_item, use_inherited_text_style,
    use_theme_tokens,
};

use crate::IconName;

/// Draws one icon in a square box.
#[derive(Props)]
#[props(former(size = icon_size))]
pub struct IconProps {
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

/// Draws the icon `name` in a square `icon_size` px on a side, a monochrome one tinted like the text around it.
///
/// An id that was not baked is resolved by the runtime source the application installed (the `runtime` feature); until it arrives, and when nothing can answer for it, the box is drawn empty at its full size, so nothing around it moves when it lands.
///
/// It is decoration a screen reader skips until the call names it with `a11y_label`, `.a11y_label(…)` from Rust, which makes it a picture by that name: name the icon that is the only thing saying something, such as a button with no text.
pub fn icon(props: IconProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let IconProps {
        name,
        icon_size,
        color,
        stroke_width,
        stroke_in_pixels,
    } = props;

    let id = name.clone();
    let sets_strokes = stroke_width.is_some() || stroke_in_pixels.is_some();

    let glyph: Rc<dyn Fn() -> Option<Glyph>> = Rc::new(move || resolved(&name));
    let node: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));
    let tint = {
        let glyph = Rc::clone(&glyph);
        let node = Rc::clone(&node);
        move || {
            if let Some(color) = &color {
                return Some(color.get());
            }
            if !glyph()?.monochrome {
                return None;
            }
            node.get()
                .map(|node| use_inherited_text_style(node).color.solid_color())
        }
    };
    let width = {
        let glyph = Rc::clone(&glyph);
        move || {
            if sets_strokes && glyph().is_some_and(|glyph| !glyph.svg.has_strokes()) {
                crate::runtime::warn_no_strokes(&id.id());
            }
            match &stroke_width {
                Some(width) => Some(width.get()),
                None => IconTokens::current().stroke_width,
            }
        }
    };
    let in_pixels = move || match &stroke_in_pixels {
        Some(in_pixels) => in_pixels.get(),
        None => IconTokens::current().stroke_in_pixels(),
    };
    let artwork = Svg::new(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        move || glyph().map_or_else(|| EMPTY.get(), |glyph| glyph.svg),
        tint,
        || ObjectFit::Contain,
    )?
    .stroke_width(width)
    .stroke_in_pixels(in_pixels);
    node.set(Some(artwork.layout_node()));

    let side = move || match icon_size.get() {
        side if side > 0.0 => side,
        _ => use_theme_tokens().icon_size(),
    };
    let frame = StyledContainer::new(
        square(side()),
        |_| RectStyle::default(),
        vec![box_item(artwork)],
    )?
    .styled_by(move || square(side()))
    .a11y_decorative();
    Ok(box_item(frame))
}

fn square(side: f32) -> LayoutStyle {
    LayoutStyle::new().width(side).height(side).shrink(0.0)
}

telar::released_static! {
    /// What an icon with nothing to draw yet draws: nothing, in a box of any size.
    static EMPTY: Arc<SvgData> = Arc::new(SvgData::from_baked_vector((1.0, 1.0), Vec::new()));
}

/// The artwork `name` stands for as it reads now, for a widget that draws an icon into a shape of its own rather than through [`icon()`], such as a drawn mark a theme maps to an icon.
///
/// A baked id's artwork, or what the runtime source answers for a named one, subscribing the caller to the id and to that answer; `None` until it arrives, and when nothing can answer for it. It is the artwork as its set draws it: tinting it, as [`icon()`] does a monochrome one, is the caller's to decide.
pub fn artwork(name: &IconName) -> Option<Arc<SvgData>> {
    resolved(name).map(|glyph| glyph.svg)
}

fn resolved(name: &IconName) -> Option<Glyph> {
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

#[cfg(test)]
#[path = "icon.test.rs"]
mod tests;

#[cfg(doctest)]
#[path = "icon.props.test.rs"]
mod props_tests;
