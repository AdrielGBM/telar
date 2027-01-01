[logic]
use crate::shared;
use telar::{ControlSize, SizeDimension};

/// The outline a [`skeleton`] standing alone takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum SkeletonShape {
    /// A rectangle at the theme's control radius: a picture, a control, a block of content.
    #[default]
    Rectangle,
    /// A disc: an avatar's place, or an icon's. Rounded whole, so a call that sizes it wider than tall draws a pill.
    Circle,
}

/// A placeholder standing where content is still coming: a picture, a paragraph, the controls of a form, the rows of a table, drawn in the shapes they will take so the page does not move when they arrive.
///
/// Every skeleton is the kernel's loading placeholder (`loading:` on a box), the one an `image` draws while its picture loads, so a page that is loading looks and moves as one: filled with the theme's `loading_fill`, pulsing, shimmering or still as its `loading_motion` says at its `loading_period`, every placeholder of a surface in step, and held still while the person asked for less motion. It takes no color of its own: `style` is the one way to amend its paint, and the loading fill still replaces the fill.
///
/// A rectangle fills the width it is given, as the content it stands for would, and stands as tall as a control of its `size`, so a form's skeleton matches the controls it stands for; a circle is that height square, the place of an avatar of the same size. A `width` or a `height` on the call sizes either. `lines` draws a paragraph instead: that many bars at the height of the text in force, each a line apart, the last one shorter on the side the text ends, the left in right-to-left text, so nobody works out line heights by hand.
///
/// No reader hears a skeleton, so one does not walk empty boxes: the region that is loading says it once, in a `status` box of its own ("Loading profile"), and then shows its content.
pub struct Props {
    /// The outline of a skeleton standing alone. Lines are bars at the theme's control radius, so a skeleton of `lines` takes no shape.
    #[props(default)]
    pub shape: SkeletonShape,
    /// How many lines of text the skeleton stands for, drawn as bars a line apart at the height of the text in force, the last one shorter where there are several. `None` (the default) draws one box of the skeleton's `shape`.
    #[props(some, default, excludes(shape))]
    pub lines: Option<u32>,
    /// The size of the control the skeleton stands for: a box's height, and a circle's side, are a control's of this size, and lines stand at the text such a control holds, as [`ControlSize`] scales it.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of every box the skeleton draws, a bar of its lines included — its **principal surface** — its corners and frame, since its fill stays the theme's loading paint.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// How much of a line's text size a bar stands: about the height its letters take, so a line apart leaves the gap between lines of text.
const BAR_EMS: f32 = 0.75;
/// How much of the width the last of several lines takes: a paragraph's last line rarely runs to its end.
const LAST_LINE_SHARE: f32 = 0.6;

/// How wide line `line` of `count` is drawn.
fn line_width(line: u32, count: u32) -> SizeDimension {
    match count > 1 && line + 1 == count {
        true => SizeDimension::Percent(LAST_LINE_SHARE),
        false => SizeDimension::Percent(1.0),
    }
}

/// How wide and how tall a skeleton stands, and how far it shrinks in a row too narrow for it: lines and a rectangle fill the width they are given, a circle keeps the side of an icon's square.
fn room(
    lines: Option<u32>,
    shape: SkeletonShape,
    size: ControlSize,
) -> (SizeDimension, SizeDimension, f32) {
    match (lines, shape) {
        (Some(_), _) => (SizeDimension::Percent(1.0), SizeDimension::Auto, 1.0),
        (None, SkeletonShape::Rectangle) => (
            SizeDimension::Percent(1.0),
            SizeDimension::Px(shared::control_height(size)),
            1.0,
        ),
        (None, SkeletonShape::Circle) => {
            let side = SizeDimension::Px(shared::control_width(size));
            (side, side, 0.0)
        }
    }
}

let size = props.size;
let lines = props.lines;
let (width, height, shrink) = room(lines, props.shape, size);
let corner = match props.shape {
    SkeletonShape::Rectangle => shared::radius_control(),
    SkeletonShape::Circle => BorderRadius::FULL,
};

[view]
col width:(width) height:(height) shrink:(shrink) min_width:0 font_size:(size.text_scale())em
    match lines
        Some(count)
            for line in 0..count
                row height:($text.line) align:center
                    row skeleton:true height:(BAR_EMS)em width:(line_width(line, count)) min_width:0
                            radius:(shared::radius_control()) surface:props.style
        None
            row skeleton:true grow:1 radius:(corner) surface:props.style
