//! The pages of the Color and paint area.

use crate::core::contents::{Page, concepts};

pub const COLOR: Page = Page {
    intro: "Colors are the theme's tokens rather than fixed values: every one resolves through the theme in force, so choosing another theme in the top bar recolors the whole guide.",
    concepts: concepts![
        paint/color/accent_tokens(AccentTokensProps) "Accent tokens" =>
            "fill:$theme.primary reads a token of the theme in force, and reads it again when the theme changes, with no repaint to ask for.";
        paint/color/neutral_tokens(NeutralTokensProps) "Neutrals and surfaces" =>
            "The ink, the quiet text and the surfaces a page is built on are tokens too; outlined here so the light ones stay visible.";
        paint/color/hex_colors(HexColorsProps) "One-off colors" =>
            "Where no token fits, a hex color is written inline: #rgb, #rrggbb, or #rrggbbaa with its alpha.";
        paint/color/subtree_theme(SubtreeThemeProps) "A theme for one subtree" =>
            "theme: on a box gives it and everything under it a theme of its own, which the theme chosen for the app does not reach; a value reading state switches it.";
        paint/color/component_theme(ComponentThemeProps) "A component's theme reaches what it wraps" =>
            "The panel sets a theme on its root and provides a context with children props.children in:ctx. What the call site nests inside it is built where children stands, so it reads the panel's theme and context rather than the page's.";
    ],
};

pub const BOXES: Page = Page {
    intro: "A box is a styled container: a fill, a stroke and a corner radius. The same paint attributes work on any row or col.",
    concepts: concepts![
        paint/boxes/fill_and_stroke(FillAndStrokeProps) "Fill and stroke" =>
            "fill paints the background and stroke the border, as wide as stroke_width says.";
        paint/boxes/corner_radius(CornerRadiusProps) "Corner radius" =>
            "radius rounds every corner, from sharp at 0 to a full pill at half the box's height.";
        paint/boxes/stroke_width(StrokeWidthProps) "Stroke width" =>
            "stroke_width sets the border's thickness, from a hairline to a heavy frame.";
        paint/boxes/one_side(OneSideProps) "One side at a time" =>
            "stroke_width takes one value per side, top right bottom left, and stroke_width_top, stroke_width_bottom, stroke_width_start and stroke_width_end set one; start and end follow the reading direction.";
        paint/boxes/one_corner(OneCornerProps) "Corners one at a time" =>
            "radius takes one value per corner, and radius_top, radius_bottom, radius_start and radius_end, or a single corner such as radius_top_left, override the rest.";
        paint/boxes/content_alignment(ContentAlignmentProps) "Aligning what a box holds" =>
            "A box is a column, so align and justify place its content: centered here on both axes.";
        paint/boxes/style_classes(StyleClassesProps) "Style classes" =>
            "A class declared under [style] bundles attributes; classes compose, the last one winning, and an attribute written inline wins over them all.";
    ],
};

pub const GRADIENTS: Page = Page {
    intro: "A box's fill or a text's color takes a gradient: name the stops in order, and where any of them sits.",
    concepts: concepts![
        paint/gradients/linear(LinearProps) "Linear" =>
            "linear(…) runs between its stops top to bottom, or along horizontal or diagonal when that leads.";
        paint/gradients/three_stops(ThreeStopsProps) "More stops" =>
            "Any number of stops can follow; a stop with no position of its own takes an even share of the run.";
        paint/gradients/radial(RadialProps) "Radial" =>
            "radial(…) bursts from the center over half the shorter side, or over the radius a leading number names; a number after a stop's color places it between 0 and 1.";
        paint/gradients/text_color(TextColorProps) "Words in a gradient" =>
            "color: on a text takes the same linear(…) and radial(…) a fill does, laid over the box its lines are drawn in.";
    ],
};

pub const SHADOWS: Page = Page {
    intro: "A drop shadow takes an offset, a blur radius and a color: a soft neutral one lifts a surface, one in the fill's own hue makes it glow.",
    concepts: concepts![
        paint/shadows/elevation(ElevationProps) "Elevation" =>
            "shadow_y and shadow_blur lift a surface off the page; a color with a little alpha keeps the shadow soft.";
        paint/shadows/glow(GlowProps) "Colored glows" =>
            "A shadow_color in the fill's own hue reads as a glow rather than a shadow.";
        paint/shadows/offset(OffsetProps) "Offset" =>
            "shadow_x and shadow_y push the shadow along either axis; they default to 0 and 4, and shadow_blur to 8.";
    ],
};

pub const OPACITY: Page = Page {
    intro: "opacity fades a box and everything inside it as a single layer, and a mask shows what is under it only through the shape of its source.",
    concepts: concepts![
        paint/opacity/layer_opacity(LayerOpacityProps) "A box and its content, as one layer" =>
            "opacity fades a box with everything it holds, its fill, its gradient and the boxes on it together, as one layer rather than each part on its own.";
        paint/opacity/nested_opacity(NestedOpacityProps) "Nested opacities multiply" =>
            "A box at 0.6 inside another at 0.6 is drawn at about 0.36: each layer fades what it holds.";
        paint/opacity/masked_text(MaskedTextProps) "A word as a window" =>
            "mask draws its first child as the shape, never shown itself, through which the rest is seen; a11y_label names what it shows.";
    ],
};

pub const IMAGES: Page = Page {
    intro: "image draws an RGBA bitmap named by its alt: one built in Rust, or a file decoded and baked into the binary at build time.",
    concepts: concepts![
        paint/images/procedural_bitmap(ProceduralBitmapProps) "A bitmap built from pixels" =>
            "Any Arc<ImageData> is a source: this one is generated pixel by pixel when the example is built.";
        paint/images/raster_filter(RasterFilterProps) "Scaling filter" =>
            "raster:smooth smooths a bitmap drawn larger than it is, the default; raster:pixel keeps its hard pixels.";
        paint/images/object_fit(ObjectFitProps) "Fitting a box of another shape" =>
            "fit decides how the bitmap fills a box of another aspect: contain shows all of it, cover fills the box, fill stretches it.";
        paint/images/baked_png(BakedPngProps) "A file baked at build time" =>
            "A quoted path under the app's assets is decoded and baked into the binary, with no loader at run time; on the web it is a file beside the page, and priority fetches it at once rather than lazily.";
    ],
};

pub const SVG: Page = Page {
    intro: "svg draws vector art crisply at any size: tint a single-color glyph, keep full-color gradients, or bake a file from disk.",
    concepts: concepts![
        paint/svg/every_size(EverySizeProps) "One source at every size" =>
            "An Arc<SvgData> parsed at run time draws sharp at whatever size its box is.";
        paint/svg/tint(TintProps) "Tint" =>
            "color recolors a single-color glyph, here from the theme's tokens.";
        paint/svg/full_color(FullColorProps) "Full color, and filters" =>
            "Gradients and overlapping shapes draw as vectors; artwork with a filter falls back to a raster of itself.";
        paint/svg/baked_svg(BakedSvgProps) "A vector baked at build time" =>
            "A quoted path is parsed when the app builds and baked into it, so no parser ships; fit decides how it fills a box of another shape.";
    ],
};

pub const PATHS: Page = Page {
    intro: "Vector geometry is a PathData of lines and curves, filled and stroked: built in Rust and drawn in a canvas, or written in the view as a path.",
    concepts: concepts![
        paint/paths/canvas_paths(CanvasPathsProps) "Paths in a canvas" =>
            "PathData builds subpaths with move_to, line_to, quad_to and cubic_to; RenderNode::path draws one with a fill, a fill rule (winding or even-odd), a stroke and a shadow of its own.";
        paint/paths/declarative_paths(DeclarativePathsProps) "Paths in the view" =>
            "path takes the d of a vector file, with fill, stroke and stroke_width like a box.";
        paint/paths/dashed_strokes(DashedStrokesProps) "Dashed strokes" =>
            "A dash pattern alternates drawn and skipped lengths, and an offset says where the stroke starts in it: Stroke::with_dash in Rust, stroke_dash and stroke_dash_offset in the view, with round caps turning zero-length dashes into dots.";
    ],
};

pub const TRANSFORMS: Page = Page {
    intro: "An affine matrix scales, rotates or moves what it wraps, and matrices compose: rotate, then scale, around the same point.",
    concepts: concepts![
        paint/transforms/canvas_transforms(CanvasTransformsProps) "Matrices in a canvas" =>
            "Transform::scale_around and rotate_around turn about a pivot, .then composes two matrices into one, and RenderNode::transform_with applies one to what it wraps.";
        paint/transforms/declarative_transforms(DeclarativeTransformsProps) "Transforms in the view" =>
            "rotate, scale, translate_x and translate_y transform a box as it is drawn, without moving it in the layout.";
        paint/transforms/transform_origin(TransformOriginProps) "The pivot" =>
            "transform_origin picks the point rotate and scale hold still: the center by default, start, end, or one value per axis.";
    ],
};

pub const BLEND: Page = Page {
    intro: "blend composites a box and everything inside it onto what is beneath it through a mode, so a texture multiplies or screens over a picture instead of covering it.",
    concepts: concepts![
        paint/blend/blend_modes(BlendModesProps) "Blend modes" =>
            "blend takes normal, multiply, screen, overlay, darken, lighten, color_dodge, color_burn, hard_light, soft_light, difference, exclusion, hue, saturation, color, luminosity or plus; normal costs nothing. A box blends with its own backdrop rather than the page above it, and a terminal ignores the attribute.";
    ],
};

pub const BACKDROP: Page = Page {
    intro: "backdrop_blur blurs what the surface drew beneath a box before the box paints, so a translucent fill reads as frosted glass over whatever is behind it.",
    concepts: concepts![
        paint/backdrop/frosted_panel(FrostedPanelProps) "A frosted panel" =>
            "The value is a radius, as shadow_blur is, and animates with transition(backdrop_blur …). A document writes it as a backdrop filter, the GPU and software renderers blur what lies under the box, and a terminal shows the translucent fill alone.";
    ],
};
