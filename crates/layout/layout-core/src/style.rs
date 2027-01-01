//! The style a node is laid out by, written in logical edges and resolved to taffy's physical ones.

use taffy::style::ExpandedLengthPercentageAuto;
use taffy::{
    Dimension, Display, FlexDirection, FlexWrap, GridPlacement, LengthPercentage,
    LengthPercentageAuto, Overflow, Style,
};

pub use taffy::{AlignItems, AvailableSpace, JustifyContent};

use geometry_core::{LayoutGrid, Size};
use i18n_core::Direction;

use crate::LayoutError;
use crate::rooms::Rooms;
use crate::sticky::StickyInsets;
use crate::track::TemplateTrack;
use crate::tree::Arrangement;

#[derive(Debug, Clone, Copy, PartialEq)]
/// A width or height: a length in logical pixels, a fraction of the parent, a fraction of the surface, `auto`, or the content's own.
///
/// The surface variants are fractions like [`Percent`](Self::Percent) (`0.5` is half), taken of the surface the tree is laid out on — the window, the page, the terminal — rather than of the parent. They have no value until the engine knows that surface, so a style holding one is resolved against it at layout time and again whenever it changes; converted directly into a taffy type, one stands in as `auto` (or zero where there is no `auto`).
pub enum SizeDimension {
    /// A length in logical pixels.
    Px(f32),
    /// A fraction of the parent, where `0.5` is half.
    Percent(f32),
    /// A fraction of the surface's width.
    SurfaceWidth(f32),
    /// A fraction of the surface's height.
    SurfaceHeight(f32),
    /// A fraction of whichever side of the surface is shorter.
    SurfaceMin(f32),
    /// A fraction of whichever side of the surface is longer.
    SurfaceMax(f32),
    /// Whatever the layout makes of it: the content's size, or the room the parent offers.
    Auto,
    /// The size the content takes with nothing wrapped, whatever room the parent offers: never stretched to fill it, and on a box with an aspect ratio, what the ratio makes of the other side when that side is set. It sizes a width, a height, a flex basis and a grid track; anywhere else it is what [`Auto`](Self::Auto) is.
    Content,
}

impl SizeDimension {
    /// Whether this length is a fraction of the surface, and so means nothing until the surface's size is known.
    pub fn is_surface_relative(self) -> bool {
        matches!(
            self,
            SizeDimension::SurfaceWidth(_)
                | SizeDimension::SurfaceHeight(_)
                | SizeDimension::SurfaceMin(_)
                | SizeDimension::SurfaceMax(_)
        )
    }

    /// This length in pixels against `surface` if it is a fraction of one, and unchanged otherwise.
    pub fn against(self, surface: Size) -> Self {
        match self {
            SizeDimension::SurfaceWidth(f) => SizeDimension::Px(f * surface.width),
            SizeDimension::SurfaceHeight(f) => SizeDimension::Px(f * surface.height),
            SizeDimension::SurfaceMin(f) => SizeDimension::Px(f * surface.min_side()),
            SizeDimension::SurfaceMax(f) => SizeDimension::Px(f * surface.max_side()),
            other => other,
        }
    }
}

impl From<f32> for SizeDimension {
    fn from(px: f32) -> Self {
        SizeDimension::Px(px)
    }
}

impl From<SizeDimension> for Dimension {
    fn from(d: SizeDimension) -> Self {
        match d {
            SizeDimension::Px(v) => Dimension::length(v),
            SizeDimension::Percent(v) => Dimension::percent(v),
            SizeDimension::Content => Dimension::max_content(),
            _ => Dimension::auto(),
        }
    }
}

/// For padding and gap, which resolve against the containing block but have no `auto` to fall back on — CSS has none there either, and taffy's type says so. `Auto` is the caller asking for a size decision on a property that makes none, so it is nothing.
impl From<SizeDimension> for LengthPercentage {
    fn from(d: SizeDimension) -> Self {
        match d {
            SizeDimension::Px(v) => LengthPercentage::length(v),
            SizeDimension::Percent(v) => LengthPercentage::percent(v),
            _ => LengthPercentage::length(0.0),
        }
    }
}

/// Every definite length a style is given, put on the surface's grid when the style is resolved, before taffy ever sees it.
///
/// Here rather than in the painter because a box has to *be* a whole number of steps, not merely be drawn as one. A backend that quantizes rounds each edge of a box independently — the only way two boxes sharing an edge share a cell rather than leaving a seam — which makes the steps a box covers `round((y + h) / step) - round(y / step)`: a function of where it is as well as how big it is. Snap `h` and that collapses to `h / step` for every `y`, so a box keeps its size while it scrolls and two identical boxes agree wherever they landed.
///
/// It also buys symmetry for free. `pad_y` sets top and bottom from one value, so snapping that value gives the same cells above and below by construction; it was rounding the two *edges* separately that let one side absorb a cell the other did not.
///
/// Percentages and `auto` pass through untouched: both resolve against a container this cannot see, and a percentage of a snapped parent is the parent's problem, not this one's.
/// The pixels a length resolves to, or zero for a percentage — which cannot be resolved without the containing block, and treating it as no room is the safe half of the guess: the border gets its cell and the box is a shade roomier than it had to be.
pub(crate) fn length_of(v: LengthPercentage) -> f32 {
    let raw = v.into_raw();
    if raw.tag() == taffy::CompactLength::LENGTH_TAG {
        raw.value()
    } else {
        0.0
    }
}

/// The smaller of a resolved max size and `room`: the max where it is a length no larger than the room, and the room otherwise.
fn at_most(max: LengthPercentageAuto, room: f32) -> LengthPercentageAuto {
    let raw = max.into_raw();
    match raw.tag() == taffy::CompactLength::LENGTH_TAG && raw.value() <= room {
        true => max,
        false => LengthPercentageAuto::length(room),
    }
}

fn snapped(d: SizeDimension, grid: LayoutGrid, f: fn(LayoutGrid, f32) -> f32) -> SizeDimension {
    match d {
        SizeDimension::Px(v) if !grid.is_unit() => SizeDimension::Px(f(grid, v)),
        other => other,
    }
}

fn size_x(d: SizeDimension, grid: LayoutGrid) -> SizeDimension {
    snapped(d, grid, LayoutGrid::snap_size_x)
}
fn size_y(d: SizeDimension, grid: LayoutGrid) -> SizeDimension {
    snapped(d, grid, LayoutGrid::snap_size_y)
}
fn space_x(d: SizeDimension, grid: LayoutGrid) -> SizeDimension {
    snapped(d, grid, LayoutGrid::snap_space_x)
}
fn space_y(d: SizeDimension, grid: LayoutGrid) -> SizeDimension {
    snapped(d, grid, LayoutGrid::snap_space_y)
}
fn pos_x(d: SizeDimension, grid: LayoutGrid) -> SizeDimension {
    snapped(d, grid, LayoutGrid::snap_pos_x)
}
fn pos_y(d: SizeDimension, grid: LayoutGrid) -> SizeDimension {
    snapped(d, grid, LayoutGrid::snap_pos_y)
}

/// For margin and inset, where `auto` is a real answer: it is what centers a block and what leaves an edge unpinned.
impl From<SizeDimension> for LengthPercentageAuto {
    fn from(d: SizeDimension) -> Self {
        match d {
            SizeDimension::Px(v) => LengthPercentageAuto::length(v),
            SizeDimension::Percent(v) => LengthPercentageAuto::percent(v),
            _ => LengthPercentageAuto::auto(),
        }
    }
}

/// A physical length property, kept as written until resolution puts it against the surface and on its grid. The logical edges need none: [`LogicalStyle`] already keeps them as [`SizeDimension`]s until resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Width,
    Height,
    MinWidth,
    MinHeight,
    MaxWidth,
    MaxHeight,
    FlexBasis,
    PaddingTop,
    PaddingBottom,
    PaddingLeft,
    PaddingRight,
    MarginTop,
    MarginBottom,
    /// Written only by [`LayoutStyle::margin_left`]: a position in the viewport rather than air around the box.
    MarginLeft,
    InsetTop,
    InsetBottom,
    GapX,
    GapY,
}

impl Slot {
    /// Puts `d` on `grid` as a length of this property: a size, air around a box, or a position.
    fn snap(self, d: SizeDimension, grid: LayoutGrid) -> SizeDimension {
        match self {
            Slot::Width | Slot::MinWidth | Slot::MaxWidth => size_x(d, grid),
            Slot::Height | Slot::MinHeight | Slot::MaxHeight => size_y(d, grid),
            Slot::FlexBasis => d,
            Slot::PaddingLeft | Slot::PaddingRight | Slot::GapX => space_x(d, grid),
            Slot::PaddingTop
            | Slot::PaddingBottom
            | Slot::MarginTop
            | Slot::MarginBottom
            | Slot::GapY => space_y(d, grid),
            Slot::MarginLeft => pos_x(d, grid),
            Slot::InsetTop | Slot::InsetBottom => pos_y(d, grid),
        }
    }

    fn write(self, style: &mut Style, d: SizeDimension) {
        match self {
            Slot::Width => style.size.width = d.into(),
            Slot::Height => style.size.height = d.into(),
            Slot::MinWidth => style.min_size.width = d.into(),
            Slot::MinHeight => style.min_size.height = d.into(),
            Slot::MaxWidth => style.max_size.width = d.into(),
            Slot::MaxHeight => style.max_size.height = d.into(),
            Slot::FlexBasis => style.flex_basis = d.into(),
            Slot::PaddingTop => style.padding.top = d.into(),
            Slot::PaddingBottom => style.padding.bottom = d.into(),
            Slot::PaddingLeft => style.padding.left = d.into(),
            Slot::PaddingRight => style.padding.right = d.into(),
            Slot::MarginTop => style.margin.top = d.into(),
            Slot::MarginBottom => style.margin.bottom = d.into(),
            Slot::MarginLeft => style.margin.left = d.into(),
            Slot::InsetTop => style.inset.top = d.into(),
            Slot::InsetBottom => style.inset.bottom = d.into(),
            Slot::GapX => style.gap.width = d.into(),
            Slot::GapY => style.gap.height = d.into(),
        }
    }
}

impl Slot {
    /// The builder that writes the length, and the part of a node it speaks of.
    fn speaks_of(self) -> (&'static str, Part) {
        match self {
            Slot::Width => ("width", Part::Itself),
            Slot::Height => ("height", Part::Itself),
            Slot::MinWidth => ("min_width", Part::Itself),
            Slot::MinHeight => ("min_height", Part::Itself),
            Slot::MaxWidth => ("max_width", Part::Itself),
            Slot::MaxHeight => ("max_height", Part::Itself),
            Slot::FlexBasis => ("basis", Part::Itself),
            Slot::PaddingTop | Slot::PaddingBottom | Slot::PaddingLeft | Slot::PaddingRight => {
                ("pad", Part::Padding)
            }
            Slot::MarginTop | Slot::MarginBottom | Slot::MarginLeft => ("margin", Part::Itself),
            Slot::InsetTop | Slot::InsetBottom => ("inset", Part::Itself),
            Slot::GapX | Slot::GapY => ("gap", Part::Between),
        }
    }
}

/// A size or a side of a box named by the way the box lays out what it holds, so one style serves a box that may lie along either axis: the main axis runs across the surface for a row and down it for a column. A side across the surface starts where the text does, and one down it starts at the top, in a reversed row too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Oriented {
    MainSize,
    CrossSize,
    MinMainSize,
    MinCrossSize,
    MaxMainSize,
    MaxCrossSize,
    PadMain,
    PadCross,
    PadMainStart,
    PadMainEnd,
    InsetMainStart,
    InsetMainEnd,
    InsetCrossStart,
    InsetCrossEnd,
}

impl Oriented {
    /// The name of the builder that declares it.
    fn name(self) -> &'static str {
        match self {
            Self::MainSize => "main_size",
            Self::CrossSize => "cross_size",
            Self::MinMainSize => "min_main_size",
            Self::MinCrossSize => "min_cross_size",
            Self::MaxMainSize => "max_main_size",
            Self::MaxCrossSize => "max_cross_size",
            Self::PadMain => "pad_main",
            Self::PadCross => "pad_cross",
            Self::PadMainStart => "pad_main_start",
            Self::PadMainEnd => "pad_main_end",
            Self::InsetMainStart => "inset_main_start",
            Self::InsetMainEnd => "inset_main_end",
            Self::InsetCrossStart => "inset_cross_start",
            Self::InsetCrossEnd => "inset_cross_end",
        }
    }

    /// Whether it names both sides of an axis, which one naming a single side is put over.
    fn is_both_sides(self) -> bool {
        matches!(self, Self::PadMain | Self::PadCross)
    }

    /// Declares `size` on `style` as the size or the side it is on a box that lays out along `main`.
    fn put(self, style: LayoutStyle, main: crate::Axis, size: SizeDimension) -> LayoutStyle {
        use crate::Axis::{Horizontal, Vertical};
        match (self, main) {
            (Self::MainSize, Horizontal) | (Self::CrossSize, Vertical) => style.width(size),
            (Self::MainSize, Vertical) | (Self::CrossSize, Horizontal) => style.height(size),
            (Self::MinMainSize, Horizontal) | (Self::MinCrossSize, Vertical) => {
                style.min_width(size)
            }
            (Self::MinMainSize, Vertical) | (Self::MinCrossSize, Horizontal) => {
                style.min_height(size)
            }
            (Self::MaxMainSize, Horizontal) | (Self::MaxCrossSize, Vertical) => {
                style.max_width(size)
            }
            (Self::MaxMainSize, Vertical) | (Self::MaxCrossSize, Horizontal) => {
                style.max_height(size)
            }
            (Self::PadMain, Horizontal) | (Self::PadCross, Vertical) => style.pad_x(size),
            (Self::PadMain, Vertical) | (Self::PadCross, Horizontal) => style.pad_y(size),
            (Self::PadMainStart, Horizontal) => style.pad_start(size),
            (Self::PadMainStart, Vertical) => style.pad_top(size),
            (Self::PadMainEnd, Horizontal) => style.pad_end(size),
            (Self::PadMainEnd, Vertical) => style.pad_bottom(size),
            (Self::InsetMainStart, Horizontal) | (Self::InsetCrossStart, Vertical) => {
                style.inset_start(size)
            }
            (Self::InsetMainStart, Vertical) | (Self::InsetCrossStart, Horizontal) => {
                style.inset_top(size)
            }
            (Self::InsetMainEnd, Horizontal) | (Self::InsetCrossEnd, Vertical) => {
                style.inset_end(size)
            }
            (Self::InsetMainEnd, Vertical) | (Self::InsetCrossEnd, Horizontal) => {
                style.inset_bottom(size)
            }
        }
    }
}

/// A grid track list, which a fraction of the surface has to be written into again on every resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackSlot {
    TemplateColumns,
    TemplateRows,
    AutoColumns,
    AutoRows,
}

impl TrackSlot {
    fn is_auto(self) -> bool {
        matches!(self, TrackSlot::AutoColumns | TrackSlot::AutoRows)
    }

    fn write(self, style: &mut Style, tracks: &[TemplateTrack], surface: Size) {
        let template = || {
            tracks
                .iter()
                .map(|track| track.template_component(surface))
                .collect()
        };
        let auto = || {
            tracks
                .iter()
                .map(|track| track.track_sizing_function(surface))
                .collect()
        };
        match self {
            TrackSlot::TemplateColumns => style.grid_template_columns = template(),
            TrackSlot::TemplateRows => style.grid_template_rows = template(),
            TrackSlot::AutoColumns => style.grid_auto_columns = auto(),
            TrackSlot::AutoRows => style.grid_auto_rows = auto(),
        }
    }
}

/// The parts of a style that cannot be turned into physical edges until a [`Direction`] is known. Kept alongside the resolved `taffy::Style` rather than folded into it, so a direction flip can re-resolve the original intent instead of trying to un-swap edges it can no longer tell apart from physical ones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LogicalStyle {
    pub(crate) padding_start: Option<SizeDimension>,
    pub(crate) padding_end: Option<SizeDimension>,
    pub(crate) margin_start: Option<SizeDimension>,
    pub(crate) margin_end: Option<SizeDimension>,
    pub(crate) inset_start: Option<SizeDimension>,
    pub(crate) inset_end: Option<SizeDimension>,
    /// Set by [`LayoutStyle::flex_row`]: the main axis is the inline axis, which taffy runs right to left once it is told the direction is RTL. An explicit [`LayoutStyle::flex_row_reverse`] leaves this clear — it runs right to left in either direction.
    pub(crate) row_follows_direction: bool,
    /// Set by the engine as it makes the node: what the box holds.
    pub(crate) holds: Holds,
    /// Set by `LayoutEngine::set_scroll_gutter`: the width a scroll container keeps beside its content for its vertical bar, so the bar covers none of it.
    pub(crate) scroll_gutter: f32,
    /// Set by [`LayoutStyle::shown`] / [`LayoutStyle::display_none`]: what the node's own style says about being in flow. A style is free to say the opposite of what it said last time — which is the whole of `shown:` in a `[view]`, re-resolved from whatever it reads.
    pub(crate) hidden: bool,
    /// Set by `LayoutEngine::set_display`: an answer given *out of band*, which no style knows about and so none may overwrite. `None` leaves the question to [`hidden`](Self::hidden).
    ///
    /// Kept apart from `hidden` so a node hidden once — by either door — can still be shown again by a style: the out-of-band answer is carried forward because nothing else knows it, and the declared one is replaced because the new style is exactly what does.
    pub(crate) display_override: Option<bool>,
    /// Set by `LayoutEngine::set_min_height`: overrides `inner.min_size.height`.
    pub(crate) min_height_override: Option<f32>,
    /// Set by `LayoutEngine::set_height_share`: the share of its own height the node is laid out at, what it holds laid out whole inside it.
    pub(crate) height_share: Option<f32>,
    /// Set by `LayoutEngine::set_own_direction`: the direction this node and everything beneath it resolves against, in place of the one around it.
    pub(crate) direction: Option<Direction>,
    /// Set by `LayoutEngine::set_leading_margin`, and placed by the engine since which physical edge is "leading" depends on the parent's axis.
    pub(crate) leading_margin: Option<f32>,
    /// Set by `LayoutEngine::set_least_extent`; `(is_row, px)`, raising the minimum the node declares along that axis.
    pub(crate) least_extent: Option<(bool, f32)>,
    /// Set by [`LayoutStyle::bordered`] and [`LayoutStyle::bordered_edges`]: on a surface that draws strokes in whole cells, the cells its frame needs are reserved at resolution from the padding the box actually resolved to.
    pub(crate) bordered: Option<Bordered>,
    /// Set by [`LayoutStyle::sticky`] and [`LayoutStyle::sticky_when`]. Taffy has no sticky position and would read the insets as a relative offset, so they are taken out of what it is handed whether the node sticks right now or not.
    pub(crate) sticky: Sticky,
    /// Set by [`LayoutStyle::centers_in_its_height`].
    pub(crate) centers_in_its_height: bool,
    /// Set by [`LayoutStyle::contents`].
    pub(crate) contents: bool,
    /// Set by [`LayoutStyle::cols`], and cleared by [`LayoutStyle::col_tracks`].
    pub(crate) even_columns: Option<u16>,
}

/// The edges of a box a stroke is drawn on, in `[top, right, bottom, left]` order, with the two along the line that follow the writing direction kept apart until it is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bordered {
    edges: [bool; 4],
    start: Option<bool>,
    end: Option<bool>,
}

impl Bordered {
    fn edges_in(self, direction: Direction) -> [bool; 4] {
        let [top, right, bottom, left] = self.edges;
        let (left_named, right_named) = match direction.is_rtl() {
            true => (self.end, self.start),
            false => (self.start, self.end),
        };
        [
            top,
            right_named.unwrap_or(right),
            bottom,
            left_named.unwrap_or(left),
        ]
    }
}

/// How many boxes a container is ever given to lay out, which decides what of a style means anything on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Occupancy {
    /// Any number of them, side by side.
    #[default]
    Many,
    /// One at a time, so nothing stands beside it to keep a gap from or to go on in another line with.
    One,
    /// One that fills it, so there is nothing to place either: only the room kept around it.
    Filling,
    /// The few of a list's rows its window builds, each standing under the ones before it at a place found by their heights alone, so nothing may move one from there.
    Windowed,
}

/// A part of a node that a declaration of its style speaks of, and that not every node has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// What it holds, laid out in its place.
    Contents,
    /// The box itself: its size, and where it stands among the boxes beside it.
    Itself,
    /// The room between its edges and what it holds.
    Padding,
    /// The way it lays out the boxes it holds.
    Display,
    /// Where it places them across that way.
    Across,
    /// Where it places them along that way.
    Along,
    /// The room between them.
    Between,
    /// The lines it breaks them into.
    Lines,
    /// The columns and rows it places them in.
    Tracks,
    /// Its size and its sides by the way it lays them out, along it and across.
    Oriented,
}

/// What a node holds, which decides what of a style means anything on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holds {
    /// The boxes it lays out.
    Boxes(Occupancy),
    /// One content it scrolls: a block box whose overflow scrolls on both axes, so it contributes its content's size yet, as a flex or grid item, may shrink below it.
    Scrolled,
    /// Nothing layout places: what it draws is its own.
    Nothing,
}

impl Default for Holds {
    fn default() -> Self {
        Self::Boxes(Occupancy::Many)
    }
}

/// Whether a node was made sticky, and whether it sticks right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sticky {
    #[default]
    Never,
    Sticking,
    /// Made sticky and switched off: an ordinary box in the flow whose insets wait for it to stick again instead of becoming a relative offset.
    Resting,
}

impl LogicalStyle {
    /// Whether the node is out of flow: what was set out of band if anything was, and what the style declares otherwise.
    pub(crate) fn is_hidden(&self) -> bool {
        match self.display_override {
            Some(shown) => !shown,
            None => self.hidden,
        }
    }
}

/// A box's four margins, named by axis so they follow the writing direction rather than the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Margin {
    /// The margin before the box on the block axis, in logical pixels.
    pub block_start: f32,
    /// The margin after the box on the block axis, in logical pixels.
    pub block_end: f32,
    /// The margin before the box on the inline axis, in logical pixels.
    pub inline_start: f32,
    /// The margin after the box on the inline axis, in logical pixels.
    pub inline_end: f32,
}

impl Margin {
    /// The same margin of `px` logical pixels on every side.
    pub fn all(px: f32) -> Self {
        Self {
            block_start: px,
            block_end: px,
            inline_start: px,
            inline_end: px,
        }
    }

    /// `block` on both block edges and `inline` on both inline edges, in logical pixels.
    pub fn symmetric(block: f32, inline: f32) -> Self {
        Self {
            block_start: block,
            block_end: block,
            inline_start: inline,
            inline_end: inline,
        }
    }
}

#[derive(Clone, PartialEq)]
/// How a node is laid out and placed, written in logical edges and resolved against the active direction.
pub struct LayoutStyle {
    pub(crate) inner: Style,
    pub(crate) logical: LogicalStyle,
    /// Every physical length as written, which [`resolve`](Self::resolve) puts against the surface and on its grid; [`inner`](Self::inner) holds them unsnapped, and a placeholder for a fraction of the surface.
    lengths: Vec<(Slot, SizeDimension)>,
    /// The sizes and sides named by the way the box lays out what it holds, as written: which edges they are is known once the axis is, so [`accepted_by`](Self::accepted_by) puts them there and a node's style holds none.
    oriented: Vec<(Oriented, SizeDimension)>,
    /// The grid track lists naming a fraction of the surface, kept as written for the same reason as [`surface`](Self::surface).
    tracks: Vec<(TrackSlot, Vec<TemplateTrack>)>,
    /// The rooms [`max_size_within`](Self::max_size_within) caps the box to, over the max it declares; `None` for a box capped by its own max alone.
    pub(crate) rooms: Option<Rooms>,
    /// The one of its [`rooms`](Self::rooms) the engine laid the box out in, for a box that fits none as large as it asks to be.
    pub(crate) settled_room: Option<Size>,
}

impl LayoutStyle {
    /// A **block** box, as in CSS: children stack vertically, and nothing arranges them.
    ///
    /// [`gap`](Self::gap), [`justify`](Self::justify), [`align`](Self::align) and [`wrap`](Self::wrap) belong to flex and grid layout, so a style that declares one without having called [`flex_row`](Self::flex_row), [`flex_column`](Self::flex_column) or [`display_grid`](Self::display_grid), nor started from [`row`](Self::row) or [`column`](Self::column), is refused where it is given to a node ([`LayoutError::Idle`]), as is one of them on a leaf or a scroll, or padding on a leaf.
    pub fn new() -> Self {
        Self {
            inner: Style {
                display: Display::Block,
                // Every box is where the absolute boxes in it are placed from, which a `static` one would leave to the box above it.
                position: taffy::Position::Relative,
                ..Style::default()
            },
            logical: LogicalStyle::default(),
            lengths: Vec::new(),
            oriented: Vec::new(),
            tracks: Vec::new(),
            rooms: None,
            settled_room: None,
        }
    }

    /// A flex row: [`new`](Self::new) then [`flex_row`](Self::flex_row), the box a view's `row` starts from before its attributes are applied.
    pub fn row() -> Self {
        Self::new().flex_row()
    }

    /// A flex column: [`new`](Self::new) then [`flex_column`](Self::flex_column), the box a view's `col` or `box` starts from before its attributes are applied.
    pub fn column() -> Self {
        Self::new().flex_column()
    }

    fn put(&mut self, slot: Slot, d: SizeDimension) {
        self.lengths.retain(|(held, _)| *held != slot);
        self.lengths.push((slot, d));
        slot.write(&mut self.inner, d);
    }

    fn put_oriented(mut self, named: Oriented, size: SizeDimension) -> Self {
        self.oriented.retain(|(held, _)| *held != named);
        self.oriented.push((named, size));
        self
    }

    /// Sets a definite width, or `auto` when `None`, exactly as given: what the engine fills a root with is the space it was handed, already on the grid.
    pub(crate) fn set_definite_width(&mut self, width: Option<f32>) {
        self.lengths.retain(|(held, _)| *held != Slot::Width);
        self.inner.size.width = width.map_or(Dimension::auto(), Dimension::length);
    }

    /// The height counterpart of [`set_definite_width`](Self::set_definite_width).
    pub(crate) fn set_definite_height(&mut self, height: Option<f32>) {
        self.lengths.retain(|(held, _)| *held != Slot::Height);
        self.inner.size.height = height.map_or(Dimension::auto(), Dimension::length);
    }

    fn put_tracks(&mut self, slot: TrackSlot, tracks: Vec<TemplateTrack>) {
        if slot.is_auto() {
            tracks.iter().for_each(TemplateTrack::assert_single);
        }
        slot.write(&mut self.inner, &tracks, Size::ZERO);
        self.tracks.retain(|(held, _)| *held != slot);
        if tracks.iter().any(TemplateTrack::is_surface_relative) {
            self.tracks.push((slot, tracks));
        }
    }

    fn surface_slot(&self, slot: Slot) -> Option<SizeDimension> {
        self.lengths
            .iter()
            .find_map(|&(held, d)| (held == slot && d.is_surface_relative()).then_some(d))
    }

    /// Whether anything in this style is a fraction of the surface, and so has to be resolved again when the surface changes size.
    pub fn is_surface_relative(&self) -> bool {
        let logical = &self.logical;
        self.lengths.iter().any(|(_, d)| d.is_surface_relative())
            || self.oriented.iter().any(|(_, d)| d.is_surface_relative())
            || !self.tracks.is_empty()
            || [
                logical.padding_start,
                logical.padding_end,
                logical.margin_start,
                logical.margin_end,
                logical.inset_start,
                logical.inset_end,
            ]
            .into_iter()
            .flatten()
            .any(SizeDimension::is_surface_relative)
    }

    /// The style as a node holding what `holds` says keeps it: every size and side named by the box's own axis put on the edge it is there. Refused where it declares what such a node has nothing to apply it to.
    pub(crate) fn accepted_by(mut self, holds: Holds) -> Result<Self, LayoutError> {
        self.logical.holds = holds;
        self.refuse_idle(holds)?;
        let main = match self.inner.flex_direction {
            FlexDirection::Row | FlexDirection::RowReverse => crate::Axis::Horizontal,
            FlexDirection::Column | FlexDirection::ColumnReverse => crate::Axis::Vertical,
        };
        let mut oriented = std::mem::take(&mut self.oriented);
        oriented.sort_by_key(|(named, _)| !named.is_both_sides());
        Ok(oriented
            .into_iter()
            .fold(self, |style, (named, size)| named.put(style, main, size)))
    }

    /// Refuses a style that declares what a node holding what `holds` says, laid out as the style itself says, has nothing to apply it to.
    fn refuse_idle(&self, holds: Holds) -> Result<(), LayoutError> {
        let idle = self
            .declared()
            .into_iter()
            .find(|&(_, part)| !self.has(holds, part));
        match idle {
            Some((declared, part)) => {
                let (on, instead) = self.why_idle(holds, part);
                Err(LayoutError::Idle {
                    declared,
                    on,
                    instead,
                })
            }
            None => Ok(()),
        }
    }

    /// Whether a node holding what `holds` says, laid out as this style says, has the `part` a declaration speaks of.
    fn has(&self, holds: Holds, part: Part) -> bool {
        let windowed = holds == Holds::Boxes(Occupancy::Windowed);
        let arranges = windowed || matches!(holds, Holds::Boxes(Occupancy::Many | Occupancy::One));
        if part == Part::Contents {
            return arranges;
        }
        if self.logical.contents {
            return false;
        }
        let display = self.inner.display;
        match part {
            Part::Contents | Part::Itself => true,
            Part::Padding => holds != Holds::Nothing,
            Part::Display if windowed => {
                display == Display::Flex && self.inner.flex_direction == FlexDirection::Column
            }
            Part::Display => arranges,
            Part::Across => arranges && display != Display::Block,
            Part::Along => arranges && !windowed && display != Display::Block,
            Part::Between => holds == Holds::Boxes(Occupancy::Many) && display != Display::Block,
            Part::Lines => holds == Holds::Boxes(Occupancy::Many) && display == Display::Flex,
            Part::Tracks => arranges && display == Display::Grid,
            Part::Oriented => arranges && display == Display::Flex,
        }
    }

    /// The kind of node a declaration about a `part` it has not got was given to, and what to write in its place.
    fn why_idle(&self, holds: Holds, part: Part) -> (&'static str, &'static str) {
        const NO_AXIS: &str = "it lays nothing out along an axis for this to be read by, so name the side itself, as `width` or `inset_top` do";
        match (holds, part) {
            (Holds::Nothing, Part::Contents) => {
                ("a leaf", "it holds no box to be laid out in its place")
            }
            (_, _) if self.logical.contents && part != Part::Contents => (
                "a box with `contents`",
                "it takes no part in layout, so give this to the box around it, which lays out what it holds",
            ),
            (Holds::Nothing, Part::Oriented) => ("a leaf", NO_AXIS),
            (Holds::Scrolled, Part::Oriented) => ("a scroll", NO_AXIS),
            (Holds::Boxes(Occupancy::Filling), Part::Oriented) => {
                ("a box its picture fills", NO_AXIS)
            }
            (Holds::Boxes(_), Part::Oriented) if self.inner.display == Display::Grid => {
                ("a grid", NO_AXIS)
            }
            (Holds::Nothing, _) => (
                "a leaf",
                "it holds no box, so give this to the container around it",
            ),
            (Holds::Scrolled, _) => (
                "a scroll",
                "it holds one content and places nothing in it, so give this to the container it scrolls",
            ),
            (Holds::Boxes(Occupancy::Filling), _) => (
                "a box its picture fills",
                "the picture takes all of it, so give this to the container around it",
            ),
            (Holds::Boxes(Occupancy::One), Part::Between | Part::Lines) => (
                "a box that holds one other",
                "nothing stands beside what it holds, so give this to the container inside it",
            ),
            (
                Holds::Boxes(Occupancy::Windowed),
                Part::Between | Part::Lines | Part::Along | Part::Display,
            ) => (
                "a virtual list",
                "its rows stand in a column, each found by the heights of those before it, so give the room between them to the row itself, as its padding",
            ),
            (Holds::Boxes(_), Part::Tracks) => (
                "a box that is no grid",
                "it has no columns or rows of its own, so start the style from `display_grid`",
            ),
            (Holds::Boxes(_), Part::Lines) if self.inner.display == Display::Grid => (
                "a grid",
                "its columns decide where a line ends, so give this to a row or a column",
            ),
            (Holds::Boxes(_), _) => (
                "a block box",
                "it stacks what it holds, so start the style from `flex_row`, `flex_column` or `display_grid`",
            ),
        }
    }

    /// What the style declares, each by the name of its builder and with the part of a node it speaks of.
    fn declared(&self) -> Vec<(&'static str, Part)> {
        // Every field is named, so one added later has to be placed here or said to be no declaration of the node's own.
        let LogicalStyle {
            padding_start,
            padding_end,
            margin_start,
            margin_end,
            inset_start,
            inset_end,
            sticky,
            contents,
            row_follows_direction: _,
            even_columns: _,
            hidden: _,
            bordered: _,
            centers_in_its_height: _,
            holds: _,
            scroll_gutter: _,
            display_override: _,
            min_height_override: _,
            height_share: _,
            direction: _,
            leading_margin: _,
            least_extent: _,
        } = self.logical;
        let untouched = Self::new().inner;
        let style = &self.inner;
        let mut declared: Vec<(&'static str, Part)> = [
            ("contents", Part::Contents, contents),
            (
                "pad",
                Part::Padding,
                padding_start.or(padding_end).is_some(),
            ),
            ("display", Part::Display, style.display != untouched.display),
            (
                "align",
                Part::Across,
                style.align_items != untouched.align_items,
            ),
            (
                "justify",
                Part::Along,
                style.justify_content != untouched.justify_content,
            ),
            ("wrap", Part::Lines, style.flex_wrap != untouched.flex_wrap),
            (
                "justify_items",
                Part::Tracks,
                style.justify_items != untouched.justify_items,
            ),
            (
                "col_tracks",
                Part::Tracks,
                style.grid_template_columns != untouched.grid_template_columns,
            ),
            (
                "row_tracks",
                Part::Tracks,
                style.grid_template_rows != untouched.grid_template_rows,
            ),
            (
                "auto_cols",
                Part::Tracks,
                style.grid_auto_columns != untouched.grid_auto_columns,
            ),
            (
                "auto_rows",
                Part::Tracks,
                style.grid_auto_rows != untouched.grid_auto_rows,
            ),
            ("max_size_within", Part::Itself, self.rooms.is_some()),
            ("aspect", Part::Itself, self.has_aspect()),
            ("grow", Part::Itself, style.flex_grow != untouched.flex_grow),
            (
                "shrink",
                Part::Itself,
                style.flex_shrink != untouched.flex_shrink,
            ),
            (
                "align_self",
                Part::Itself,
                style.align_self != untouched.align_self,
            ),
            (
                "margin",
                Part::Itself,
                margin_start.or(margin_end).is_some(),
            ),
            ("inset", Part::Itself, inset_start.or(inset_end).is_some()),
            (
                "absolute",
                Part::Itself,
                style.position != untouched.position,
            ),
            ("sticky", Part::Itself, sticky != Sticky::Never),
            (
                "col_span",
                Part::Itself,
                style.grid_column != untouched.grid_column,
            ),
            (
                "row_span",
                Part::Itself,
                style.grid_row != untouched.grid_row,
            ),
        ]
        .into_iter()
        .filter_map(|(name, part, declared)| declared.then_some((name, part)))
        .collect();
        declared.extend(self.lengths.iter().map(|(slot, _)| slot.speaks_of()));
        declared.extend(
            self.oriented
                .iter()
                .map(|(named, _)| (named.name(), Part::Oriented)),
        );
        declared
    }

    /// What the tree lays the node out by beside the style taffy reads.
    pub(crate) fn arrangement(&self) -> Arrangement {
        Arrangement {
            contents: self.logical.contents,
            even_columns: self.logical.even_columns,
        }
    }

    /// Whether the width or the height is the content's own, which makes how the box aligns depend on its parent.
    pub(crate) fn is_content_sized(&self) -> bool {
        self.inner.size.width.is_sizing_keyword() || self.inner.size.height.is_sizing_keyword()
    }

    /// A flex row along the inline axis: items run left-to-right under [`Direction::Ltr`] and right-to-left under [`Direction::Rtl`], the way `flex-direction: row` follows `dir` on the web. Use [`flex_row_reverse`](Self::flex_row_reverse) for a row that is reversed in both directions.
    pub fn flex_row(mut self) -> Self {
        self.inner.display = Display::Flex;
        self.inner.flex_direction = FlexDirection::Row;
        self.logical.row_follows_direction = true;
        self
    }

    /// A flex row laid out against the writing direction, unconditionally. Unlike [`flex_row`](Self::flex_row) this is a physical choice and does not flip with [`Direction`].
    pub fn flex_row_reverse(mut self) -> Self {
        self.inner.display = Display::Flex;
        self.inner.flex_direction = FlexDirection::RowReverse;
        self.logical.row_follows_direction = false;
        self
    }

    /// Flex children laid along `axis`: [`flex_row`](Self::flex_row) along [`Axis::Horizontal`](crate::Axis::Horizontal), following the writing direction, and [`flex_column`](Self::flex_column) along [`Axis::Vertical`](crate::Axis::Vertical).
    pub fn flex_axis(self, axis: crate::Axis) -> Self {
        match axis {
            crate::Axis::Horizontal => self.flex_row(),
            crate::Axis::Vertical => self.flex_column(),
        }
    }

    /// A flex column.
    pub fn flex_column(mut self) -> Self {
        self.inner.display = Display::Flex;
        self.inner.flex_direction = FlexDirection::Column;
        self.logical.row_follows_direction = false;
        self
    }

    /// Lets flex items wrap onto further lines instead of shrinking to fit one.
    pub fn wrap(mut self) -> Self {
        self.inner.flex_wrap = FlexWrap::Wrap;
        self
    }

    /// Whether the node is in layout flow at all — the declarative half of the question, re-read whenever the style is: `shown:` in a `[view]` is this builder, so an area that comes and goes with what it reads keeps its subtree and its state, where an `if` would build it again from nothing.
    ///
    /// Says nothing about `LayoutEngine::set_display`, which answers out of band and wins while it holds.
    pub fn shown(mut self, shown: bool) -> Self {
        self.logical.hidden = !shown;
        self
    }

    /// Whether the style itself keeps the node in flow, what [`shown`](Self::shown) last said: a caller placing the node reads it to hide what the node shows without showing what it hides.
    pub fn is_shown(&self) -> bool {
        !self.logical.hidden
    }

    /// Whether the style works one side of the box out from the other with [`aspect`](Self::aspect).
    pub fn has_aspect(&self) -> bool {
        self.inner.aspect_ratio.is_some()
    }

    /// Declares the node out of layout flow (no space, not laid out) as part of its own style — e.g. a tab panel that should start inactive, as opposed to the out-of-band `LayoutEngine::set_display`.
    pub fn display_none(self) -> Self {
        self.shown(false)
    }

    /// Takes the box out of layout while keeping what it holds in it, as CSS `display: contents` does: each box it holds is laid out by the box holding this one, as if held there directly, so a grid places them in its own columns. Its own box is the smallest covering them, which is where it is hit, drawn and read; declaring anything else of it but whether it is [`shown`](Self::shown), a size, a padding or a way to lay out what it holds, is refused where the style is given to a node ([`LayoutError::Idle`]). A style that is `contents` only some of the time declares them only while it is not.
    ///
    /// What a box that only groups needs, such as a row of cells a reader hears as one, whose cells line up with every other row's.
    pub fn contents(mut self) -> Self {
        self.logical.contents = true;
        self
    }

    /// Whether [`contents`](Self::contents) takes the box out of layout.
    pub fn is_contents(&self) -> bool {
        self.logical.contents
    }

    /// Takes the node out of normal flow (`position: absolute`) with all four insets pinned to 0, so it fills its containing block without affecting sibling layout — used by `overlay` to cover the viewport. Combine with `flex_column`/alignment to position the overlay's content within the layer.
    pub fn absolute_fill(mut self) -> Self {
        self.inner.position = taffy::Position::Absolute;
        self.logical.sticky = Sticky::Never;
        let zero = LengthPercentageAuto::length(0.0);
        self.inner.inset = taffy::Rect {
            left: zero,
            right: zero,
            top: zero,
            bottom: zero,
        };
        self.lengths
            .retain(|(held, _)| !matches!(held, Slot::InsetTop | Slot::InsetBottom));
        self
    }

    /// Takes the node out of normal flow (`position: absolute`) leaving every inset at `auto`, so the edges it is pinned by are exactly the ones the caller names. [`absolute_fill`](Self::absolute_fill) is this plus all four insets at 0; a floating panel wants three of them and its own size on the fourth axis, which pinning everything would override.
    pub fn absolute(mut self) -> Self {
        self.inner.position = taffy::Position::Absolute;
        self.logical.sticky = Sticky::Never;
        self
    }

    /// Keeps the node in the flow but sticks it to the edges its insets name while its nearest scroll viewport scrolls, as CSS `position: sticky` does: it keeps that distance from the viewport's edge and never leaves its parent's content box.
    ///
    /// Layout places it exactly as it would an ordinary box. The displacement is a pass run after layout against the part of the tree the viewport shows (see [`LayoutEngine::walk_in_view`](crate::LayoutEngine::walk_in_view)), so a scroll moves it without laying anything out again. A percentage inset is a fraction of the viewport.
    pub fn sticky(self) -> Self {
        self.sticky_when(true)
    }

    /// [`sticky`](Self::sticky) while `on`, and otherwise an ordinary box in the flow, as CSS `position: static` is: the insets wait for it to stick again and never become a relative offset.
    ///
    /// What a style that follows state writes, so a box can stop sticking (under reduced motion, say) without being rebuilt. Like `sticky`, it replaces whatever position came before it.
    pub fn sticky_when(mut self, on: bool) -> Self {
        self.inner.position = taffy::Position::Relative;
        self.logical.sticky = if on {
            Sticky::Sticking
        } else {
            Sticky::Resting
        };
        self
    }

    /// Whether the box sticks: [`sticky`](Self::sticky), or [`sticky_when`](Self::sticky_when) with `true`, was the last position this style was given.
    pub fn is_sticky(&self) -> bool {
        self.logical.sticky == Sticky::Sticking
    }

    /// Inset from the top edge, for a node taken out of flow or made [`sticky`](Self::sticky). Physical, not logical: `top` does not swap under RTL the way [`inset_start`](Self::inset_start) does.
    pub fn inset_top(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::InsetTop, size.into());
        self
    }

    /// Inset from the bottom edge, for a node taken out of flow or made [`sticky`](Self::sticky).
    pub fn inset_bottom(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::InsetBottom, size.into());
        self
    }

    /// The node's `width` in pixels if it is a definite length, else `None` (e.g. percent, a fraction of the surface, or auto). Lets widgets with an intrinsic size (e.g. `<svg>`/`<img>`) inspect a caller-supplied width before registering their layout leaf.
    pub fn width_px(&self) -> Option<f32> {
        self.inner.size.width.into_option()
    }

    /// True when `width` was left at its default, which taffy also treats as `auto`.
    pub fn is_width_auto(&self) -> bool {
        self.inner.size.width.is_auto() && self.surface_slot(Slot::Width).is_none()
    }

    /// The width of the box.
    pub fn width(mut self, dim: impl Into<SizeDimension>) -> Self {
        self.put(Slot::Width, dim.into());
        self
    }

    /// The node's `height` in pixels if it is a definite length, else `None` (e.g. percent, a fraction of the surface, or auto).
    pub fn height_px(&self) -> Option<f32> {
        self.inner.size.height.into_option()
    }

    /// True when `height` was left at its default, which taffy also treats as `auto`.
    pub fn is_height_auto(&self) -> bool {
        self.inner.size.height.is_auto() && self.surface_slot(Slot::Height).is_none()
    }

    /// The height of the box.
    pub fn height(mut self, dim: impl Into<SizeDimension>) -> Self {
        self.put(Slot::Height, dim.into());
        self
    }

    /// The least width the box may be sized to.
    pub fn min_width(mut self, dim: impl Into<SizeDimension>) -> Self {
        self.put(Slot::MinWidth, dim.into());
        self
    }

    /// The least height the box may be sized to.
    pub fn min_height(mut self, dim: impl Into<SizeDimension>) -> Self {
        self.put(Slot::MinHeight, dim.into());
        self
    }

    /// The most width the box may be sized to.
    pub fn max_width(mut self, dim: impl Into<SizeDimension>) -> Self {
        self.put(Slot::MaxWidth, dim.into());
        self
    }

    /// The most height the box may be sized to.
    pub fn max_height(mut self, dim: impl Into<SizeDimension>) -> Self {
        self.put(Slot::MaxHeight, dim.into());
        self
    }

    /// How long the box is along the way it lays out what it holds: the [`width`](Self::width) of a row, the [`height`](Self::height) of a column. This and every other size or side named by the main or the cross axis is read once the style is given to a node, whichever order the axis was set in, and stands over the same side named outright. On a style that lays nothing out in a line, a block, a grid, a leaf or a scroll, it is refused ([`LayoutError::Idle`]).
    pub fn main_size(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::MainSize, size.into())
    }

    /// How thick the box is across the way it lays out what it holds: the [`height`](Self::height) of a row, the [`width`](Self::width) of a column.
    pub fn cross_size(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::CrossSize, size.into())
    }

    /// The least [`main_size`](Self::main_size) may be.
    pub fn min_main_size(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::MinMainSize, size.into())
    }

    /// The least [`cross_size`](Self::cross_size) may be.
    pub fn min_cross_size(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::MinCrossSize, size.into())
    }

    /// The most [`main_size`](Self::main_size) may be.
    pub fn max_main_size(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::MaxMainSize, size.into())
    }

    /// The most [`cross_size`](Self::cross_size) may be.
    pub fn max_cross_size(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::MaxCrossSize, size.into())
    }

    /// Caps the box at `rooms`, a [`Size`] or the [`Rooms`] it may choose from, on each axis on top of the [`max_width`](Self::max_width) and [`max_height`](Self::max_height) it declares, the smaller winning; a max written as a fraction of the parent cannot be compared before layout, so the room takes its place.
    ///
    /// A box with a choice is laid out as large as it asks to be in either, and again in the one it takes where neither holds it at that size.
    pub fn max_size_within(mut self, rooms: impl Into<Rooms>) -> Self {
        self.rooms = Some(rooms.into());
        self.settled_room = None;
        self
    }

    /// How much of the room left over on the main axis this item takes, relative to its siblings' factors.
    pub fn grow(mut self, grow: f32) -> Self {
        self.inner.flex_grow = grow;
        self
    }

    /// How much this item shrinks, relative to its siblings' factors, when the main axis has too little room.
    pub fn shrink(mut self, shrink: f32) -> Self {
        self.inner.flex_shrink = shrink;
        self
    }

    /// The size the item starts from on the main axis, before it grows or shrinks.
    pub fn basis(mut self, dim: impl Into<SizeDimension>) -> Self {
        self.put(Slot::FlexBasis, dim.into());
        self
    }

    /// Padding on all four sides.
    pub fn pad(mut self, size: impl Into<SizeDimension>) -> Self {
        let d = size.into();
        // Snapped per axis, not once: the two steps differ, and a cell is taller than it is wide.
        for slot in [
            Slot::PaddingLeft,
            Slot::PaddingRight,
            Slot::PaddingTop,
            Slot::PaddingBottom,
        ] {
            self.put(slot, d);
        }
        self
    }

    /// Padding on the left and right edges. Physical, so it does not swap under RTL.
    pub fn pad_x(mut self, size: impl Into<SizeDimension>) -> Self {
        let d = size.into();
        self.put(Slot::PaddingLeft, d);
        self.put(Slot::PaddingRight, d);
        self
    }

    /// Padding on the top and bottom edges.
    pub fn pad_y(mut self, size: impl Into<SizeDimension>) -> Self {
        let d = size.into();
        self.put(Slot::PaddingTop, d);
        self.put(Slot::PaddingBottom, d);
        self
    }

    /// Padding on the top edge.
    pub fn pad_top(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::PaddingTop, size.into());
        self
    }

    /// Padding on the bottom edge.
    pub fn pad_bottom(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::PaddingBottom, size.into());
        self
    }

    /// Padding on the left edge in logical pixels. Physical, so it does not swap under RTL the way [`pad_start`](Self::pad_start) does.
    pub fn pad_left(mut self, px: f32) -> Self {
        self.put(Slot::PaddingLeft, SizeDimension::Px(px));
        self
    }

    /// Padding on the right edge in logical pixels. Physical, so it does not swap under RTL the way [`pad_end`](Self::pad_end) does.
    pub fn pad_right(mut self, px: f32) -> Self {
        self.put(Slot::PaddingRight, SizeDimension::Px(px));
        self
    }

    /// Padding on the edge the text starts from — `left` under [`Direction::Ltr`], `right` under [`Direction::Rtl`].
    pub fn pad_start(mut self, size: impl Into<SizeDimension>) -> Self {
        self.logical.padding_start = Some(size.into());
        self
    }

    /// Padding on the edge the text runs toward — `right` under [`Direction::Ltr`], `left` under [`Direction::Rtl`].
    pub fn pad_end(mut self, size: impl Into<SizeDimension>) -> Self {
        self.logical.padding_end = Some(size.into());
        self
    }

    /// Padding at both ends of the way the box lays out what it holds: [`pad_x`](Self::pad_x) on a row, [`pad_y`](Self::pad_y) on a column. Read as [`main_size`](Self::main_size) is.
    pub fn pad_main(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::PadMain, size.into())
    }

    /// Padding on both sides of the way the box lays out what it holds: [`pad_y`](Self::pad_y) on a row, [`pad_x`](Self::pad_x) on a column.
    pub fn pad_cross(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::PadCross, size.into())
    }

    /// Padding before the first box it holds: [`pad_start`](Self::pad_start) on a row, [`pad_top`](Self::pad_top) on a column, over the [`pad_main`](Self::pad_main) of both ends.
    pub fn pad_main_start(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::PadMainStart, size.into())
    }

    /// Padding after the last box it holds: [`pad_end`](Self::pad_end) on a row, [`pad_bottom`](Self::pad_bottom) on a column.
    pub fn pad_main_end(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::PadMainEnd, size.into())
    }

    /// All four margins at once, named by axis rather than by side so they follow the writing direction.
    pub fn margin(self, m: Margin) -> Self {
        self.margin_top(m.block_start)
            .margin_bottom(m.block_end)
            .margin_start(m.inline_start)
            .margin_end(m.inline_end)
    }

    /// Margin on the edge the block axis starts from — the top, in every writing mode this engine supports.
    pub fn margin_top(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::MarginTop, size.into());
        self
    }

    /// Margin on the edge the block axis ends at — the bottom.
    pub fn margin_bottom(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::MarginBottom, size.into());
        self
    }

    /// Margin on the edge the text starts from — `left` under [`Direction::Ltr`], `right` under [`Direction::Rtl`].
    pub fn margin_start(mut self, size: impl Into<SizeDimension>) -> Self {
        self.logical.margin_start = Some(size.into());
        self
    }

    /// Margin on the edge the text runs toward — `right` under [`Direction::Ltr`], `left` under [`Direction::Rtl`].
    pub fn margin_end(mut self, size: impl Into<SizeDimension>) -> Self {
        self.logical.margin_end = Some(size.into());
        self
    }

    /// A margin from the viewport's physical left edge, which does **not** follow the writing direction.
    ///
    /// The one place that is right: placing an in-flow box at an x already worked out in physical viewport coordinates — a dropdown panel under its trigger, a picker under its anchor. Those come from a laid-out rect, so mirroring them under RTL would put the panel on the wrong side of the screen. For a margin that is part of a box's own spacing, use [`margin_start`](Self::margin_start).
    ///
    /// The right margin goes `auto` with it, which pins the box to that x in a column under either direction: a column's cross-axis start is the inline start, the right edge under RTL, and an auto margin outranks the alignment that would otherwise carry the box there.
    pub fn margin_left(mut self, px: f32) -> Self {
        self.put(Slot::MarginLeft, SizeDimension::Px(px));
        self.inner.margin.right = LengthPercentageAuto::auto();
        self
    }

    /// Inset from the edge the text starts from, for a node taken out of flow (see [`absolute_fill`](Self::absolute_fill)) or made [`sticky`](Self::sticky).
    pub fn inset_start(mut self, size: impl Into<SizeDimension>) -> Self {
        self.logical.inset_start = Some(size.into());
        self
    }

    /// Inset from the edge the text runs toward, for a node taken out of flow or made [`sticky`](Self::sticky).
    pub fn inset_end(mut self, size: impl Into<SizeDimension>) -> Self {
        self.logical.inset_end = Some(size.into());
        self
    }

    /// Inset from the edge the box starts laying out what it holds from, for a node taken out of flow or made [`sticky`](Self::sticky): [`inset_start`](Self::inset_start) on a row, [`inset_top`](Self::inset_top) on a column. Read as [`main_size`](Self::main_size) is.
    pub fn inset_main_start(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::InsetMainStart, size.into())
    }

    /// Inset from the edge it lays them out toward: [`inset_end`](Self::inset_end) on a row, [`inset_bottom`](Self::inset_bottom) on a column.
    pub fn inset_main_end(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::InsetMainEnd, size.into())
    }

    /// Inset from the first of the two edges beside them: [`inset_top`](Self::inset_top) on a row, [`inset_start`](Self::inset_start) on a column.
    pub fn inset_cross_start(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::InsetCrossStart, size.into())
    }

    /// Inset from the second of the two edges beside them: [`inset_bottom`](Self::inset_bottom) on a row, [`inset_end`](Self::inset_end) on a column.
    pub fn inset_cross_end(self, size: impl Into<SizeDimension>) -> Self {
        self.put_oriented(Oriented::InsetCrossEnd, size.into())
    }

    /// Reserves the room a painted stroke takes on a surface that draws it in whole cells.
    ///
    /// On a raster backend a stroke is drawn inside the box and costs no layout at all — a one-pixel rule overlaps the padding and nobody notices. A terminal has no sub-cell line: a border claims an entire cell on each side. A box laid out with no room for one therefore has its own frame and its content competing for the same row, and below three rows the text is drawn on top of the frame.
    ///
    /// A box whose `height` or `min_height` is a single row is a line with a frame rather than a place that holds others, as every control is: its frame is drawn at its sides alone, `│ Save │`, and no row is reserved for the top and the bottom of it, however many lines what it holds then runs to. Columns are not scarce as rows are, so there what the box pads past the column its frame takes keeps a column of its own.
    ///
    /// Nothing on a unit grid, so a desktop window keeps exactly the geometry it had.
    pub fn bordered(mut self) -> Self {
        self.logical.bordered = Some(Bordered {
            edges: [true; 4],
            start: None,
            end: None,
        });
        self
    }

    /// Reserves room as [`bordered`](Self::bordered) does for a stroke `widths` thick in `[top, right, bottom, left]` order, `start` and `end` over the edge the writing direction puts each on: an edge with no stroke reserves nothing.
    pub fn bordered_edges(
        mut self,
        widths: [f32; 4],
        start: Option<f32>,
        end: Option<f32>,
    ) -> Self {
        let drawn = |width: f32| width > 0.0;
        self.logical.bordered = Some(Bordered {
            edges: widths.map(drawn),
            start: start.map(drawn),
            end: end.map(drawn),
        });
        self
    }

    /// The gap between rows and between columns.
    pub fn gap(mut self, size: impl Into<SizeDimension>) -> Self {
        let d = size.into();
        self.put(Slot::GapX, d);
        self.put(Slot::GapY, d);
        self
    }

    /// The gap between columns.
    pub fn gap_x(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::GapX, size.into());
        self
    }

    /// The gap between rows.
    pub fn gap_y(mut self, size: impl Into<SizeDimension>) -> Self {
        self.put(Slot::GapY, size.into());
        self
    }

    /// How children are aligned on the cross axis.
    pub fn align(mut self, value: AlignItems) -> Self {
        self.inner.align_items = value;
        self
    }

    /// Where this child stands across the axis its parent lays it out along, over the parent's own `align`: centered, a child of a fixed size keeps it where a stretched one would not.
    pub fn align_self(mut self, value: AlignItems) -> Self {
        self.inner.align_self = value.into();
        self
    }

    /// Stretches this child across the cross axis unless an `align_self` is written on it already, which then stands: what a leaf that would otherwise collapse to nothing across takes by default.
    pub fn align_self_stretch_unless_set(mut self) -> Self {
        self.inner
            .align_self
            .get_or_insert(taffy::AlignSelf::STRETCH);
        self
    }

    /// Says that this leaf centers what it draws in the height it is given, as a text centers its lines by their capitals rather than by their line box. A box that would center it up and down gives it its whole height instead, unless an `align_self` is written on it; anywhere else it stands where the box's `align` places it.
    pub fn centers_in_its_height(mut self) -> Self {
        self.logical.centers_in_its_height = true;
        self
    }

    /// How children are spread along the main axis.
    pub fn justify(mut self, value: JustifyContent) -> Self {
        self.inner.justify_content = value;
        self
    }

    /// Lays children out in a grid.
    pub fn display_grid(mut self) -> Self {
        self.inner.display = Display::Grid;
        self
    }

    /// How each item of a grid sits across its cell: at a side, centered, or stretched to the cell's width, the default; [`align`](Self::align) places it down the cell.
    pub fn justify_items(mut self, value: AlignItems) -> Self {
        self.inner.justify_items = value;
        self
    }

    /// The explicit column tracks of a grid.
    pub fn col_tracks(mut self, tracks: Vec<TemplateTrack>) -> Self {
        self.logical.even_columns = None;
        self.put_tracks(TrackSlot::TemplateColumns, tracks);
        self
    }

    /// `count` columns of one width, a whole number of steps, the widest that fit side by side: as the grid widens they all widen by a step at once, where shares of the room would hand each step to one column after another and shift every box beside it. The room less than a step a column left over is split to either side. A column is wider only where what it holds cannot fit in it, and where the grid's width is not known yet each takes what its content needs, as `1fr` does. A count of 0 is one column, so a count read from state can pass through it.
    pub fn cols(mut self, count: u16) -> Self {
        let count = count.max(1);
        self.put_tracks(
            TrackSlot::TemplateColumns,
            vec![TemplateTrack::repeat(count, TemplateTrack::fr(1.0))],
        );
        self.logical.even_columns = Some(count);
        self
    }

    /// The explicit row tracks of a grid.
    pub fn row_tracks(mut self, tracks: Vec<TemplateTrack>) -> Self {
        self.put_tracks(TrackSlot::TemplateRows, tracks);
        self
    }

    /// Sizes the implicit rows a grid creates beyond its `row_tracks` — the tracks explicit placement (`row_at`) or overflow auto-placed items land on. Defaults to `auto`, which is what taffy assumes when this is never called.
    pub fn auto_rows(mut self, tracks: Vec<TemplateTrack>) -> Self {
        self.put_tracks(TrackSlot::AutoRows, tracks);
        self
    }

    /// Sizes the implicit columns, as [`Self::auto_rows`] does for rows.
    pub fn auto_cols(mut self, tracks: Vec<TemplateTrack>) -> Self {
        self.put_tracks(TrackSlot::AutoColumns, tracks);
        self
    }

    /// Has the item span `count` column tracks from the line [`Self::col_at`] names, or from where auto-placement puts it.
    pub fn col_span(mut self, count: u16) -> Self {
        spans(&mut self.inner.grid_column, count);
        self
    }

    /// Has the item span `count` row tracks, as [`Self::col_span`] does for columns.
    pub fn row_span(mut self, count: u16) -> Self {
        spans(&mut self.inner.grid_row, count);
        self
    }

    /// Places the item at an explicit column line (1-based, or negative to count from the end, as CSS defines), one track wide unless [`Self::col_span`] says otherwise. Overlap with another explicitly placed item is not checked — that's the caller's job. Leaving the row auto on an otherwise-pinned item still moves taffy's shared auto-placement cursor, which can shift where a later, fully auto-placed sibling lands — pin both axes to avoid that.
    pub fn col_at(mut self, line: i16) -> Self {
        starts_at(&mut self.inner.grid_column, line);
        self
    }

    /// Places the item at an explicit row line, as [`Self::col_at`] does for columns.
    pub fn row_at(mut self, line: i16) -> Self {
        starts_at(&mut self.inner.grid_row, line);
        self
    }

    /// The ratio of width to height the box keeps when only one of the two is set.
    pub fn aspect(mut self, ratio: f32) -> Self {
        self.inner.aspect_ratio = Some(ratio);
        self
    }

    /// The physical `taffy::Style` this describes under `direction`, on a surface of `surface` size that resolves to `grid`. Called by the engine at every point a style reaches a node, and again for each affected node when the direction flips, the surface is resized or its grid changes.
    ///
    /// Does not place the leading margin ([`LogicalStyle::leading_margin`]) — the engine does that afterwards, since it needs the parent's axis to know which physical edge "leading" means.
    ///
    /// A sticky node's insets are left out, whether it sticks right now or not: taffy would read them as a relative offset. [`sticky_insets`](Self::sticky_insets) is where they go instead.
    pub(crate) fn resolve(&self, direction: Direction, surface: Size, grid: LayoutGrid) -> Style {
        let mut style = self.resolve_all(direction, surface, grid);
        if self.logical.sticky != Sticky::Never {
            style.inset = taffy::Rect {
                left: LengthPercentageAuto::auto(),
                right: LengthPercentageAuto::auto(),
                top: LengthPercentageAuto::auto(),
                bottom: LengthPercentageAuto::auto(),
            };
        }
        style
    }

    /// The padding written for the left and the right edge, in pixels, before any grid rounds it.
    fn padding_across(&self, direction: Direction, surface: Size) -> [f32; 2] {
        let px = |size: SizeDimension| match size.against(surface) {
            SizeDimension::Px(px) => px,
            _ => 0.0,
        };
        let written = |slot| {
            let named = self.lengths.iter().find(|(named, _)| *named == slot);
            named.map_or(0.0, |&(_, size)| px(size))
        };
        let (left, right) = match direction.is_rtl() {
            true => (self.logical.padding_end, self.logical.padding_start),
            false => (self.logical.padding_start, self.logical.padding_end),
        };
        [
            left.map_or_else(|| written(Slot::PaddingLeft), px),
            right.map_or_else(|| written(Slot::PaddingRight), px),
        ]
    }

    /// The physical edges a sticky node sticks by, resolved as [`resolve`](Self::resolve) would have resolved its insets; `None` for a node that does not stick.
    pub(crate) fn sticky_insets(
        &self,
        direction: Direction,
        surface: Size,
        grid: LayoutGrid,
    ) -> Option<StickyInsets> {
        self.is_sticky()
            .then(|| StickyInsets::of(self.resolve_all(direction, surface, grid).inset))
    }

    fn resolve_all(&self, direction: Direction, surface: Size, grid: LayoutGrid) -> Style {
        let mut style = self.inner.clone();
        for &(slot, d) in &self.lengths {
            if d.is_surface_relative() || !grid.is_unit() {
                slot.write(&mut style, slot.snap(d.against(surface), grid));
            }
        }
        if let Some(room) = self
            .settled_room
            .or_else(|| self.rooms.map(|rooms| rooms.widest()))
        {
            style.max_size.width = at_most(style.max_size.width, grid.snap_size_x(room.width));
            style.max_size.height = at_most(style.max_size.height, grid.snap_size_y(room.height));
        }
        let logical = &self.logical;
        // Taffy is told the direction on every node rather than only having a row's main axis reversed for it: a column's cross-axis alignment, a block's placement of a narrower child and a grid's columns all follow the inline direction too, and only taffy sees all of them.
        style.direction = taffy_direction(direction);
        if logical.row_follows_direction {
            style.flex_direction = FlexDirection::Row;
        } else if style.flex_direction == FlexDirection::RowReverse && direction.is_rtl() {
            // An explicit reverse runs right to left on screen in both directions, and under RTL that is what a plain row already does.
            style.flex_direction = FlexDirection::Row;
        }
        if logical.holds == Holds::Scrolled {
            style.display = Display::Block;
            style.overflow = taffy::Point {
                x: Overflow::Hidden,
                y: Overflow::Scroll,
            };
            style.scrollbar_width = logical.scroll_gutter;
        }
        if logical.is_hidden() {
            style.display = Display::None;
        }
        if let Some(min_height) = logical.min_height_override {
            style.min_size.height = LengthPercentageAuto::length(min_height);
        }
        // Read before a joined box lengthens what it holds, which it does by the room this frame takes.
        let one_row = !grid.is_unit() && is_one_row(&style, grid);
        if let Some((is_row, px)) = logical.least_extent {
            let least = match is_row {
                true => &mut style.min_size.width,
                false => &mut style.min_size.height,
            };
            *least = match least.expand() {
                ExpandedLengthPercentageAuto::Length(own) => {
                    LengthPercentageAuto::length(own.max(px))
                }
                ExpandedLengthPercentageAuto::Auto => LengthPercentageAuto::length(px),
                ExpandedLengthPercentageAuto::Percent(_)
                | ExpandedLengthPercentageAuto::Calc(_) => *least,
            };
        }
        let (start, end) = if direction.is_rtl() {
            (Edge::Right, Edge::Left)
        } else {
            (Edge::Left, Edge::Right)
        };
        for (edge, size) in [(start, logical.padding_start), (end, logical.padding_end)] {
            if let Some(size) = size {
                *edge.of_mut(&mut style.padding) = space_x(size.against(surface), grid).into();
            }
        }
        for (edge, size) in [(start, logical.margin_start), (end, logical.margin_end)] {
            if let Some(size) = size {
                *edge.of_mut(&mut style.margin) = space_x(size.against(surface), grid).into();
            }
        }
        for (edge, size) in [(start, logical.inset_start), (end, logical.inset_end)] {
            if let Some(size) = size {
                *edge.of_mut(&mut style.inset) = pos_x(size.against(surface), grid).into();
            }
        }
        for (slot, tracks) in &self.tracks {
            slot.write(&mut style, tracks, surface);
        }
        if let Some(bordered) = logical.bordered.filter(|_| !grid.is_unit()) {
            let [top, right, bottom, left] = bordered.edges_in(direction);
            // Only what the padding does not already give: a raster backend draws a stroke inside the box over its padding, and the cell equivalent is a frame in the outermost cell, so a box padded by a cell or more already has the room. Read from the resolved padding, logical and surface-relative edges included, so the builder order does not matter.
            let short = |drawn: bool, padding: LengthPercentage, step: f32, clear: f32| {
                LengthPercentage::length(match drawn {
                    true => (step + clear - length_of(padding)).clamp(0.0, step),
                    false => 0.0,
                })
            };
            let [left_clear, right_clear] = match one_row {
                true => self
                    .padding_across(direction, surface)
                    .map(|written| ((written / grid.x()).ceil() - 1.0).max(0.0) * grid.x()),
                false => [0.0; 2],
            };
            style.border = taffy::geometry::Rect {
                left: short(left, style.padding.left, grid.x(), left_clear),
                right: short(right, style.padding.right, grid.x(), right_clear),
                top: short(top && !one_row, style.padding.top, grid.y(), 0.0),
                bottom: short(bottom && !one_row, style.padding.bottom, grid.y(), 0.0),
            };
        }
        style
    }
}

/// Whether `style`, resolved on `grid`, makes a box one row tall, or at least one row: the height or the least height it declares is a single step.
fn is_one_row(style: &Style, grid: LayoutGrid) -> bool {
    let (height, least) = (
        style.size.height.into_raw(),
        style.min_size.height.into_raw(),
    );
    let px = |raw: taffy::CompactLength| match raw.tag() == taffy::CompactLength::LENGTH_TAG {
        true => raw.value(),
        false => 0.0,
    };
    let declared = px(height).max(px(least));
    height.tag() != taffy::CompactLength::PERCENT_TAG && declared > 0.0 && declared <= grid.y()
}

/// `direction` as taffy spells it.
pub(crate) fn taffy_direction(direction: Direction) -> taffy::Direction {
    match direction {
        Direction::Ltr => taffy::Direction::Ltr,
        Direction::Rtl => taffy::Direction::Rtl,
    }
}

#[derive(Clone, Copy)]
enum Edge {
    Left,
    Right,
}

impl Edge {
    fn of_mut<T>(self, rect: &mut taffy::geometry::Rect<T>) -> &mut T {
        match self {
            Edge::Left => &mut rect.left,
            Edge::Right => &mut rect.right,
        }
    }
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self::new()
    }
}

/// Has the item placed by `along` span `count` tracks, from the line it is pinned to if there is one.
fn spans(along: &mut taffy::geometry::Line<GridPlacement>, count: u16) {
    match along.start {
        GridPlacement::Line(_) => along.end = GridPlacement::Span(count),
        _ => along.start = GridPlacement::Span(count),
    }
}

/// Pins the item placed by `along` to `line`, as many tracks long as it spans already.
fn starts_at(along: &mut taffy::geometry::Line<GridPlacement>, line: i16) {
    let span = match (&along.start, &along.end) {
        (GridPlacement::Span(count), _) | (_, GridPlacement::Span(count)) => *count,
        _ => 1,
    };
    *along = taffy::geometry::Line {
        start: GridPlacement::Line(line.into()),
        end: GridPlacement::Span(span),
    };
}

#[cfg(test)]
#[path = "style.border_reservation.test.rs"]
mod border_reservation_tests;

#[cfg(test)]
#[path = "style.surface.test.rs"]
mod surface_tests;

#[cfg(test)]
#[path = "style.test.rs"]
mod tests;
