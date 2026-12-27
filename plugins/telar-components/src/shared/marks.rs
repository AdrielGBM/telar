//! The catalog's marks — a caret, a tick, a cross, a window control — each an icon of one set drawn in the ink of the text around it, or the icon the theme in force maps it to.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, ArtworkStroke, Color, Component, ControlSize, Direction, EventResult, IconName,
    LayoutError, LayoutItem, LayoutLeaf, LayoutStyle, NodeId, ObjectFit, Paint, PixelGrid, Rect,
    RenderNode, Role, SvgData, TextStyle, Transform, box_item, style_follows, use_direction_at,
    use_inherited_text_style, use_surface_scale_factor,
};
use telar_icons::IconTokens;

use super::{CAPTION_RATIO, icon_size};

/// A mark a control wears where a text glyph would depend on a face carrying it. `ChevronForward` is toward the end of the line and `ChevronBack` toward its start, so both turn round in a right-to-left region.
///
/// Each is a [Lucide](https://lucide.dev) icon baked with the catalog, its strokes fitted to whole pixels at the size it is drawn. A theme can draw any of them as an icon of its own instead through [`MarkTokens`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, telar::PreviewArg)]
pub enum Mark {
    /// A chevron pointing down: what marks something that opens or expands downward.
    ChevronDown,
    /// A chevron pointing up: the reverse of `ChevronDown`.
    ChevronUp,
    /// A chevron pointing toward the end of the line: what leads on to a next level.
    ChevronForward,
    /// A chevron pointing toward the start of the line: what leads back.
    ChevronBack,
    /// Two strokes crossing diagonally: what dismisses or removes.
    Close,
    /// A tick: what is chosen, or on.
    Check,
    /// A level stroke across the middle: a checkbox standing for a set of which only some are on, and what takes one away.
    Dash,
    /// A level and an upright stroke crossing in the middle: what adds one more.
    Plus,
    /// Three dots in a row: what stands for more than is shown, such as the levels a breadcrumb leaves out.
    Ellipsis,
    /// A level stroke across the middle: a window control that sends the window away.
    Minimize,
    /// A square outline: a window control that makes the window fill the screen.
    Maximize,
    /// Two overlapping square outlines: a window control that returns the window from filling the screen.
    Restore,
    /// A plain circle outline: what is not yet reached, such as a pending step.
    Ring,
    /// Three quarters of a circle, open over its upper left quarter: what a spinner turns.
    Arc,
    /// A magnifying glass: a search field's.
    Search,
    /// A page of a calendar, ringed at its top: what opens a calendar to pick a date from.
    Calendar,
    /// A clock face, its long hand up and its short one toward four: what holds a time of day.
    Clock,
    /// An arrow leaving its box up and toward the end of the line: a link that leaves the application. Turns round in a right-to-left region.
    External,
    /// A frame with a column ruled off at the start of the line: what opens and folds a panel at the start of the page. Turns round in a right-to-left region.
    PanelStart,
    /// A frame with a column ruled off at the end of the line: the same, for a panel at the end of the page.
    PanelEnd,
    /// An open eye: what shows what is hidden, as a password typed.
    Eye,
    /// An eye struck through: what hides again what was shown.
    EyeStruck,
    /// A triangle pointing right: what starts what moves on its own, such as a carousel turning its slides. It points right in a right-to-left region too, as a player's does.
    Play,
    /// Two upright strokes side by side: what holds what moves on its own.
    Pause,
    /// A ring that is not closed, an arrowhead at its top: what tries again what failed.
    Retry,
    /// A page with its upper corner at the end folded down: a file of no kind the catalog draws apart.
    File,
    /// A frame round a hill under a sun: a picture, as a file that holds one.
    Image,
    /// A folded page holding a note: a file of sound, a recording or a song.
    Audio,
    /// A folded page holding a triangle pointing right: a file of video. It points right in a right-to-left region too, as a player's does.
    Video,
    /// A folded page with a zipper down it: an archive, a file holding others packed together.
    Archive,
    /// A folded page lined with text: a document, a spreadsheet or a presentation.
    Document,
    /// A ring round an i: what is worth knowing.
    Info,
    /// A ring round a check: what is done, or went well.
    Success,
    /// A triangle round an exclamation mark: what is worth a look before it becomes a problem.
    Warning,
    /// A ring round a cross: what failed.
    Danger,
}

impl Mark {
    /// The icon it is drawn as where the theme maps it to none, as it reads left to right.
    fn icon(self) -> IconName {
        match self {
            Self::ChevronDown => telar::icon!("lucide:chevron-down"),
            Self::ChevronUp => telar::icon!("lucide:chevron-up"),
            Self::ChevronForward => telar::icon!("lucide:chevron-right"),
            Self::ChevronBack => telar::icon!("lucide:chevron-left"),
            Self::Close => telar::icon!("lucide:x"),
            Self::Check => telar::icon!("lucide:check"),
            Self::Dash | Self::Minimize => telar::icon!("lucide:minus"),
            Self::Plus => telar::icon!("lucide:plus"),
            Self::Ellipsis => telar::icon!("lucide:ellipsis"),
            Self::Maximize => telar::icon!("lucide:square"),
            Self::Restore => telar::icon!("lucide:copy"),
            Self::Ring => telar::icon!("lucide:circle"),
            Self::Arc => telar::icon!("lucide:loader-circle"),
            Self::Search => telar::icon!("lucide:search"),
            Self::Calendar => telar::icon!("lucide:calendar"),
            Self::Clock => telar::icon!("lucide:clock"),
            Self::External => telar::icon!("lucide:external-link"),
            Self::PanelStart => telar::icon!("lucide:panel-left"),
            Self::PanelEnd => telar::icon!("lucide:panel-right"),
            Self::Eye => telar::icon!("lucide:eye"),
            Self::EyeStruck => telar::icon!("lucide:eye-off"),
            Self::Play => telar::icon!("lucide:play"),
            Self::Pause => telar::icon!("lucide:pause"),
            Self::Retry => telar::icon!("lucide:rotate-cw"),
            Self::File => telar::icon!("lucide:file"),
            Self::Image => telar::icon!("lucide:image"),
            Self::Audio => telar::icon!("lucide:file-music"),
            Self::Video => telar::icon!("lucide:file-play"),
            Self::Archive => telar::icon!("lucide:file-archive"),
            Self::Document => telar::icon!("lucide:file-text"),
            Self::Info => telar::icon!("lucide:info"),
            Self::Success => telar::icon!("lucide:circle-check"),
            Self::Warning => telar::icon!("lucide:triangle-exclamation-point"),
            Self::Danger => telar::icon!("lucide:circle-x"),
        }
    }

    /// Whether a control turns it, so its lines rest on whole pixels at no angle and its place is left as it was drawn.
    fn turns(self) -> bool {
        self == Self::Arc
    }

    /// Whether the mark points along the line, and so turns round in a right-to-left region.
    fn follows_the_line(self) -> bool {
        matches!(
            self,
            Self::ChevronForward
                | Self::ChevronBack
                | Self::External
                | Self::PanelStart
                | Self::PanelEnd
        )
    }
}

/// Which words a mark stands beside, whose share of the text around them it is drawn at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MarkBeside {
    /// Beside a control's own words: an icon of the control's size.
    #[default]
    Control,
    /// Beside words drawn as a caption, as a tag's are: at a caption's share of the icon size, as those words are at a caption's share of the text.
    Caption,
}

impl MarkBeside {
    fn icon_size(self, size: ControlSize) -> f32 {
        match self {
            Self::Control => icon_size(size),
            Self::Caption => icon_size(size) * CAPTION_RATIO,
        }
    }
}

/// The icons a theme draws the catalog's marks as in place of the catalog's own, which an application's theme supplies through a `#[theme(extension)]` field: every component showing a mark it maps changes together, and every mark it leaves out stays the catalog's.
///
/// ```ignore
/// use telar_components::{Mark, MarkTokens};
///
/// #[derive(Clone, ThemeTokens)]
/// pub struct AppTheme {
///     // …
///     #[theme(extension)]
///     pub marks: MarkTokens,
/// }
///
/// let marks = MarkTokens::from([
///     (Mark::Check, telar::icon!("app:tick")),
///     (Mark::ChevronDown, telar::icon!("app:caret")),
/// ]);
/// ```
///
/// Name each icon with `telar::icon!`, so `cargo telar bake` finds it in the theme's source and bakes it with the application; an id handed over any other way is left to a runtime source, and the mark stays the catalog's until one answers for it.
///
/// A mapped icon stands where the catalog's own would, so mapping a mark moves nothing around it, its strokes fitted to whole pixels as the catalog's are; it is inked as the mark is, a silhouette in the color the component works out for it, whatever colors its set gives it. Name it as it reads left to right: the marks that turn round in a right-to-left region ([`Mark::ChevronForward`], [`Mark::ChevronBack`], [`Mark::External`], [`Mark::PanelStart`], [`Mark::PanelEnd`]) draw it mirrored there. It turns with a spinner as its arc does, and a reader hears no more of it than of the mark: the control it sits in has the name.
#[derive(Clone, Default, telar::ComponentTokens)]
pub struct MarkTokens {
    icons: Rc<BTreeMap<Mark, IconName>>,
}

impl MarkTokens {
    /// The icon `mark` is drawn as, `None` for a mark left the catalog's.
    pub fn icon(&self, mark: Mark) -> Option<&IconName> {
        self.icons.get(&mark)
    }
}

impl<const N: usize> From<[(Mark, IconName); N]> for MarkTokens {
    fn from(icons: [(Mark, IconName); N]) -> Self {
        icons.into_iter().collect()
    }
}

impl FromIterator<(Mark, IconName)> for MarkTokens {
    fn from_iter<I: IntoIterator<Item = (Mark, IconName)>>(icons: I) -> Self {
        Self {
            icons: Rc::new(icons.into_iter().collect()),
        }
    }
}

/// The square a mark stands in, an icon of the size it is drawn at: words stand as far from a chevron as from an icon. Its side is even, so the icon's middle falls between two pixels.
fn mark_box(icon: f32) -> LayoutStyle {
    let side = (icon / 2.0).round() * 2.0;
    LayoutStyle::new().width(side).height(side).shrink(0.0)
}

/// The largest square of an even side centered in `room` on whole pixels.
fn square_in(room: Rect) -> Rect {
    let side = (room.width.min(room.height) / 2.0).floor() * 2.0;
    Rect::new(
        ((room.width - side) / 2.0).floor(),
        ((room.height - side) / 2.0).floor(),
        side,
        side,
    )
}

/// The icon `shape` is drawn as: the theme's, or the catalog's own where the theme maps none or nothing has answered for it yet.
fn artwork_of(shape: Mark) -> Option<Arc<SvgData>> {
    MarkTokens::current()
        .icon(shape)
        .and_then(telar_icons::artwork)
        .or_else(|| telar_icons::artwork(&shape.icon()))
}

/// How the strokes of `shape` are drawn: as wide as the theme draws every icon's, in whole pixels of the surface.
fn strokes_of(shape: Mark) -> ArtworkStroke {
    let theme = IconTokens::current();
    ArtworkStroke {
        width: theme.stroke_width,
        in_pixels: theme.stroke_in_pixels(),
        grid: Some(PixelGrid {
            density: use_surface_scale_factor(),
            places: !shape.turns(),
        }),
    }
}

/// One mark in a leaf of its own, its icon read on each paint, so a theme that maps it, or stops, redraws it where it stands.
struct MarkLeaf {
    leaf: LayoutLeaf,
    shape: Box<dyn Fn() -> Mark>,
    ink: Box<dyn Fn(&TextStyle) -> Paint>,
}

impl MarkLeaf {
    /// A mark filling the box `style` lays it out in.
    fn laid_out(
        style: LayoutStyle,
        shape: impl Fn() -> Mark + 'static,
        ink: impl Fn(&TextStyle) -> Paint + 'static,
    ) -> Result<Self, LayoutError> {
        Ok(Self {
            leaf: LayoutLeaf::register(style)?,
            shape: Box::new(shape),
            ink: Box::new(ink),
        })
    }
}

impl Component for MarkLeaf {
    fn view(&self) -> RenderNode {
        let rect = self.leaf.rect.get();
        let square = square_in(rect);
        let shape = (self.shape)();
        // A collapsed box draws nothing, rather than over whatever made room for it.
        let Some(artwork) = artwork_of(shape).filter(|_| square.width > 0.0) else {
            return RenderNode::Empty;
        };
        let ink: Color = (self.ink)(&use_inherited_text_style(self.leaf.node)).solid_color();
        let commands = artwork.commands_for(
            square.width,
            square.height,
            Some(ink),
            strokes_of(shape),
            ObjectFit::Contain,
        );
        let placed = RenderNode::translate(
            square.x,
            square.y,
            [RenderNode::group(
                commands.iter().cloned().map(RenderNode::Primitive),
            )],
        );
        let is_mirrored =
            shape.follows_the_line() && use_direction_at(self.leaf.node) == Direction::Rtl;
        let drawing = match is_mirrored {
            true => RenderNode::transform_with(
                Transform::scale_around(
                    -1.0,
                    1.0,
                    square.x + square.width / 2.0,
                    square.y + square.height / 2.0,
                ),
                [placed],
            ),
            false => placed,
        };
        self.leaf.at_layout_position_as(Role::Drawing, drawing)
    }

    fn on_event(&mut self, _event: &telar::Event) -> EventResult {
        EventResult::Ignored
    }

    fn debug_name(&self) -> &'static str {
        "Mark"
    }
}

impl LayoutItem for MarkLeaf {
    fn layout_node(&self) -> NodeId {
        self.leaf.node
    }
}

/// A mark drawn rather than spelled, since a face cannot be relied on to carry a caret, a tick or a cross at the size and weight of the label beside it: its icon, or the one the theme in force maps it to ([`MarkTokens`]), as large as an icon at `size`, at the share of it the words it stands `beside` take. `ink` picks its color from the text the tree above it declared, so it follows a region that declared its own. Hidden from readers: the control it sits in has the name.
pub fn drawn_mark(
    size: ControlSize,
    beside: MarkBeside,
    shape: impl Fn() -> Mark + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    mark_at(move || beside.icon_size(size), shape, ink)
}

/// A [`drawn_mark`] sized from the icon size `icon` reads, followed as it changes: for a mark standing in running text, whose size is the text's.
pub(crate) fn mark_at(
    icon: impl Fn() -> f32 + 'static,
    shape: impl Fn() -> Mark + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let drawn = MarkLeaf::laid_out(mark_box(icon()), shape, ink)?.a11y_hidden();
    style_follows(drawn.layout_node(), move || mark_box(icon()));
    Ok(box_item(drawn))
}

/// A mark filling the box it is laid out in, which its caller sizes, rather than one as large as an icon.
pub(crate) fn filling_mark(
    shape: impl Fn() -> Mark + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let drawn = MarkLeaf::laid_out(LayoutStyle::new().shrink(0.0), shape, ink)?.a11y_hidden();
    Ok(box_item(drawn))
}

#[cfg(test)]
#[path = "marks.test.rs"]
mod tests;
