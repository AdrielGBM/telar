//! The catalog's marks — a caret, a tick, a cross, a window control — each an icon of one set drawn in the ink of the text around it, or the icon the theme in force maps it to.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, AlignItems, ArtworkStroke, Color, Component, ControlSize, Declared, Direction,
    EventResult, IconName, JustifyContent, KeptChildren, LayoutError, LayoutItem, LayoutLeaf,
    LayoutStyle, NodeId, ObjectFit, Paint, PixelGrid, Rect, RectStyle, Region, RenderNode, Role,
    RwSignal, SizeDimension, StyledContainer, SvgData, TextStyle, Transform, box_item,
    layout_signal, signal, style_follows, use_direction_at, use_inherited_text_style,
    use_surface_scale_factor,
};
use telar_icons::IconTokens;

use super::{CAPTION_RATIO, IconContent, icon_size};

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

/// What a theme draws the catalog's marks as in place of the catalog's own, which an application's theme supplies through a `#[theme(extension)]` field: every component showing a mark it maps changes together, and every mark it leaves out stays the catalog's.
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
/// A mark is mapped to anything a control takes as its `icon`: an [`IconContent`], or what converts into one. An icon and another of the catalog's marks have their strokes fitted to whole pixels as the catalog's are, and are inked as the mark is, a silhouette in the color the component works out for it, whatever colors a set gives an icon. Content of the application's own, for drawings that change as it runs, is [`IconContent::drawn`], built wherever the mark stands: it reads what it is drawn from as anything on a page does, a signal included, takes the mark's ink from the text around it, and draws in colors of its own where it says so:
///
/// ```ignore
/// let marks = MarkTokens::from([
///     (Mark::Check, IconContent::drawn(Children::one(move || tick_of(pixels)))),
///     (Mark::Close, telar::icon!("app:cross").into()),
/// ]);
/// ```
///
/// Whatever it is, it stands centered in the square the catalog's own would, so mapping a mark moves nothing around it; content that is to fill that square is as wide and as tall as what holds it. Draw it as it reads left to right, as content is laid out there whatever the region: the marks that turn round in a right-to-left region ([`Mark::ChevronForward`], [`Mark::ChevronBack`], [`Mark::External`], [`Mark::PanelStart`], [`Mark::PanelEnd`]) show it mirrored. It turns with a spinner as its arc does, takes no press, and a reader hears no more of it than of the mark: the control it sits in has the name.
#[derive(Clone, Default, telar::ComponentTokens)]
pub struct MarkTokens {
    drawn_as: Rc<BTreeMap<Mark, DrawnAs>>,
}

#[derive(Clone)]
enum DrawnAs {
    Icon(IconName),
    Mark(Mark),
    Changing(Rc<dyn Fn() -> Mark>),
    Content(Content),
}

/// The recipe of a mark's content, the same one as itself alone. Kept, since a theme may outlive the owner it was made under.
#[derive(Clone)]
struct Content(Rc<KeptChildren>);

impl PartialEq for Content {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl From<IconContent> for DrawnAs {
    fn from(content: IconContent) -> Self {
        match content {
            IconContent::Icon(icon) => Self::Icon(icon),
            IconContent::Mark(mark) => Self::Mark(mark),
            IconContent::Changing(shape) => Self::Changing(shape),
            IconContent::Drawn(content) => Self::Content(Content(Rc::new(content.keep()))),
        }
    }
}

impl MarkTokens {
    /// Whether the theme draws `mark` as something of its own rather than leaving it the catalog's.
    pub fn maps(&self, mark: Mark) -> bool {
        self.drawn_as.contains_key(&mark)
    }

    fn content(&self, mark: Mark) -> Option<Content> {
        match self.drawn_as.get(&mark)? {
            DrawnAs::Content(content) => Some(content.clone()),
            DrawnAs::Icon(_) | DrawnAs::Mark(_) | DrawnAs::Changing(_) => None,
        }
    }
}

impl<T: Into<IconContent>, const N: usize> From<[(Mark, T); N]> for MarkTokens {
    fn from(marks: [(Mark, T); N]) -> Self {
        marks.into_iter().collect()
    }
}

impl<T: Into<IconContent>> FromIterator<(Mark, T)> for MarkTokens {
    fn from_iter<I: IntoIterator<Item = (Mark, T)>>(marks: I) -> Self {
        let drawn_as = marks
            .into_iter()
            .map(|(mark, content)| (mark, content.into().into()))
            .collect();
        Self {
            drawn_as: Rc::new(drawn_as),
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

/// What stands for a mark where it is drawn.
enum Standing {
    /// An icon's artwork, and whether it points along the line.
    Artwork(Arc<SvgData>, bool),
    /// Content of the theme's.
    Content,
}

/// What `shape` is drawn as: what the theme maps it to, or the catalog's own where the theme maps it to nothing or nothing has answered for its icon yet.
fn standing_for(shape: Mark) -> Option<Standing> {
    let own = || telar_icons::artwork(&shape.icon());
    let of = |other: Mark| {
        (
            telar_icons::artwork(&other.icon()),
            other.follows_the_line(),
        )
    };
    let (artwork, follows) = match MarkTokens::current().drawn_as.get(&shape) {
        Some(DrawnAs::Content(_)) => return Some(Standing::Content),
        Some(DrawnAs::Icon(icon)) => (telar_icons::artwork(icon).or_else(own), false),
        Some(DrawnAs::Mark(other)) => of(*other),
        Some(DrawnAs::Changing(other)) => of(other()),
        None => (own(), false),
    };
    Some(Standing::Artwork(
        artwork?,
        follows || shape.follows_the_line(),
    ))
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

/// `rect` turned round from left to right.
fn mirrored(rect: Rect) -> Transform {
    Transform::scale_around(
        -1.0,
        1.0,
        rect.x + rect.width / 2.0,
        rect.y + rect.height / 2.0,
    )
}

type Shape = Rc<dyn Fn() -> Option<Mark>>;
type Ink = Rc<dyn Fn(&TextStyle) -> Paint>;

/// One mark in a box of its own, what it is drawn as read on each paint, so a theme that maps it, or stops, redraws it where it stands: an icon is painted by the box, and content of the theme's is built in it.
struct MarkBox {
    leaf: LayoutLeaf,
    content: Region,
    shape: Shape,
    ink: Ink,
}

impl MarkBox {
    /// The mark `shape` reads, filling the box `style` lays it out in, and nothing in that box while it reads none.
    fn laid_out(
        style: LayoutStyle,
        shape: impl Fn() -> Option<Mark> + 'static,
        ink: impl Fn(&TextStyle) -> Paint + 'static,
    ) -> Result<Self, LayoutError> {
        let shape: Shape = Rc::new(shape);
        let ink: Ink = Rc::new(ink);
        let place = signal(None::<NodeId>);
        let content = Region::when(
            style,
            {
                let shape = Rc::clone(&shape);
                move || MarkTokens::current().content(shape()?)
            },
            {
                let (shape, ink) = (Rc::clone(&shape), Rc::clone(&ink));
                move |content: Content| content_in(place, &content, &shape, &ink)
            },
        )?;
        let node = content.layout_node();
        place.set(Some(node));
        let rect = layout_signal(node).expect("a region has a node laid out");
        Ok(Self {
            leaf: LayoutLeaf { node, rect },
            content,
            shape,
            ink,
        })
    }
}

/// `content` centered in the mark's box, laid out left to right in the mark's ink, and turned round where the mark points along a line read right to left.
fn content_in(
    place: RwSignal<Option<NodeId>>,
    content: &Content,
    shape: &Shape,
    ink: &Ink,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let turns_round = {
        let shape = Rc::clone(shape);
        move || {
            shape().is_some_and(Mark::follows_the_line)
                && place.get().is_some_and(|at| use_direction_at(at).is_rtl())
        }
    };
    let ink = Rc::clone(ink);
    let centered = StyledContainer::new(
        LayoutStyle::row()
            .align(AlignItems::CENTER)
            .justify(JustifyContent::CENTER)
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        |_| RectStyle::default(),
        content.0.build()?,
    )?
    .dir(Direction::Ltr)
    .declaring(move || match place.get() {
        Some(at) => {
            Declared::default().with_color(ink(&use_inherited_text_style(at)).solid_color())
        }
        None => Declared::default(),
    })
    .transform(move |rect| turns_round().then(|| mirrored(rect)));
    Ok(box_item(centered))
}

impl Component for MarkBox {
    fn view(&self) -> RenderNode {
        let square = square_in(self.leaf.rect.get());
        let shape = (self.shape)();
        // A collapsed box draws nothing, rather than over whatever made room for it.
        let Some((shape, standing)) = shape
            .filter(|_| square.width > 0.0)
            .and_then(|shape| Some((shape, standing_for(shape)?)))
        else {
            return RenderNode::Empty;
        };
        let (artwork, follows) = match standing {
            Standing::Content => return self.content.view(),
            Standing::Artwork(artwork, follows) => (artwork, follows),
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
        let drawing = match follows && use_direction_at(self.leaf.node).is_rtl() {
            true => RenderNode::transform_with(mirrored(square), [placed]),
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

impl LayoutItem for MarkBox {
    fn layout_node(&self) -> NodeId {
        self.leaf.node
    }
}

/// A mark drawn rather than spelled, since a face cannot be relied on to carry a caret, a tick or a cross at the size and weight of the label beside it: its icon, or what the theme in force maps it to ([`MarkTokens`]), as large as an icon at `size`, at the share of it the words it stands `beside` take. `ink` picks its color from the text the tree above it declared, so it follows a region that declared its own. Hidden from readers: the control it sits in has the name.
pub fn drawn_mark(
    size: ControlSize,
    beside: MarkBeside,
    shape: impl Fn() -> Mark + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    drawn_mark_while(size, beside, move || Some(shape()), ink)
}

/// A [`drawn_mark`] whose square stands empty while `shape` reads none, so what shows and hides it moves nothing around it: a row's tick, seen while the row is on.
pub(crate) fn drawn_mark_while(
    size: ControlSize,
    beside: MarkBeside,
    shape: impl Fn() -> Option<Mark> + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    mark_at(move || beside.icon_size(size), shape, ink)
}

/// A [`drawn_mark`] sized from the icon size `icon` reads, followed as it changes: for a mark standing in running text, whose size is the text's.
pub(crate) fn mark_at(
    icon: impl Fn() -> f32 + 'static,
    shape: impl Fn() -> Option<Mark> + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let drawn = MarkBox::laid_out(mark_box(icon()), shape, ink)?.a11y_hidden();
    style_follows(drawn.layout_node(), move || mark_box(icon()));
    Ok(box_item(drawn))
}

/// A mark filling the box it is laid out in, which its caller sizes, rather than one as large as an icon; the box stands empty while `shape` reads none.
pub(crate) fn filling_mark(
    shape: impl Fn() -> Option<Mark> + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let drawn = MarkBox::laid_out(LayoutStyle::new().shrink(0.0), shape, ink)?.a11y_hidden();
    Ok(box_item(drawn))
}

#[cfg(test)]
#[path = "marks.test.rs"]
mod tests;
