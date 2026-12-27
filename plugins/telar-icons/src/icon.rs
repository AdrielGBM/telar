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
    } = props;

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
    let artwork = Svg::new(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        move || glyph().map_or_else(|| EMPTY.get(), |glyph| glyph.svg),
        tint,
        || ObjectFit::Contain,
    )?;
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
