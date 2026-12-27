//! The catalog's marks — a caret, a tick, a cross, a window control — drawn as strokes in the ink of the text around them, or as the icon the theme in force maps one to.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, Color, Component, ControlSize, Direction, EventResult, IconName, LayoutError,
    LayoutItem, LayoutLeaf, LayoutStyle, LineCap, LineJoin, NodeId, ObjectFit, Paint, PathData,
    PathStyle, Point, Rect, RenderNode, Role, Stroke, SvgData, TextStyle, Transform, box_item,
    style_follows, use_direction_at, use_inherited_text_style,
};

use super::{CAPTION_RATIO, border_width_strong, icon_size};

/// A drawn mark: what a control wears where a text glyph would depend on a face carrying it. `ChevronForward` is toward the end of the line and `ChevronBack` toward its start, so both turn round in a right-to-left region.
///
/// Every mark is drawn by default, and a theme can draw any of them as an icon instead through [`MarkTokens`].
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
    fn share(self) -> f32 {
        match self {
            Self::ChevronDown | Self::ChevronUp | Self::ChevronForward | Self::ChevronBack => {
                CHEVRON_RATIO
            }
            Self::Close
            | Self::Check
            | Self::Dash
            | Self::Plus
            | Self::Minimize
            | Self::Maximize
            | Self::Restore
            | Self::Ring
            | Self::Search
            | Self::Calendar
            | Self::Clock
            | Self::External
            | Self::Play
            | Self::Pause => SQUARE_RATIO,
            Self::File
            | Self::Image
            | Self::Audio
            | Self::Video
            | Self::Archive
            | Self::Document => PAGE_RATIO,
            Self::Arc
            | Self::Ellipsis
            | Self::Retry
            | Self::PanelStart
            | Self::PanelEnd
            | Self::Eye
            | Self::EyeStruck
            | Self::Info
            | Self::Success
            | Self::Warning
            | Self::Danger => ARC_RATIO,
        }
    }

    /// Whether the mark is drawn in round strokes, as a sign with a dot among them and a row of dots are, rather than in the square-ended strokes of a control's marks.
    fn is_round(self) -> bool {
        matches!(
            self,
            Self::Info | Self::Success | Self::Warning | Self::Danger | Self::Ellipsis
        )
    }

    /// How thick its strokes are: a row of dots twice a control's mark, so each dot reads at a glance.
    fn stroke_width(self) -> f32 {
        match self {
            Self::Ellipsis => border_width_strong() * 2.0,
            _ => border_width_strong(),
        }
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

/// The icons a theme draws the catalog's marks as, which an application's theme supplies through a `#[theme(extension)]` field: every component showing a mark it maps changes together, and every mark it leaves out stays drawn.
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
///     (Mark::Check, telar::icon!("lucide:check")),
///     (Mark::ChevronDown, telar::icon!("lucide:chevron-down")),
/// ]);
/// ```
///
/// Name each icon with `telar::icon!`, so `cargo telar bake` finds it in the theme's source and bakes it with the application; an id handed over any other way is left to a runtime source. An icon is drawn through `telar-icons`, so only under this crate's `icons` feature: without it, and until a runtime source answers for an id the bake did not take, the mark draws itself.
///
/// A mapped icon stands where its mark is laid out, at the size the mark's own drawing would span, so mapping a mark moves nothing around it; it is inked as the mark is, a silhouette in the color the component works out for it, whatever colors its set gives it. Name it as it reads left to right: the marks that turn round in a right-to-left region ([`Mark::ChevronForward`], [`Mark::ChevronBack`], [`Mark::External`], [`Mark::PanelStart`], [`Mark::PanelEnd`]) draw it mirrored there. It turns with a spinner as its arc does, and a reader hears no more of it than of the mark: the control it sits in has the name.
#[derive(Clone, Default, telar::ComponentTokens)]
pub struct MarkTokens {
    icons: Rc<BTreeMap<Mark, IconName>>,
}

impl MarkTokens {
    /// The icon `mark` is drawn as, `None` for a mark left drawn.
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

/// A chevron's long side as a share of the icon size: wide enough to read beside a label at the body size, narrow enough not to compete with it.
const CHEVRON_RATIO: f32 = 0.7;

/// The side of the square the other marks fill, as a share of the icon size: smaller than a chevron's span, since a cross or a box is dense where a chevron is two strokes.
const SQUARE_RATIO: f32 = 0.6;

/// The side of the square an arc, a row of dots or a sign fills, as a share of the icon size: strokes with little inside them, so it stands as large as an icon's drawing in its box.
const ARC_RATIO: f32 = 0.875;

/// How far the square behind a restore mark stands up and across from the one in front, as a share of the mark's side.
const RESTORE_OFFSET: f32 = 0.3;

/// Where a calendar mark's page starts below its rings, where the line under its heading runs, and where its two rings stand across it, as shares of the mark's side.
const CALENDAR_POINTS: (f32, f32, [f32; 2]) = (0.15, 0.4, [0.3, 0.7]);

/// Where a panel mark's rule stands across its frame, from the side its panel is on, as a share of the mark's side.
const PANEL_RULE: f32 = 0.35;

/// How far a retry mark's arrowhead runs back from its point, as a share of the mark's side; the ring is inset by half of it so the head stays inside the box.
const RETRY_HEAD: f32 = 0.3;

/// The side of the square a file's mark fills, as a share of the icon size: a sheet is drawn as large as an icon set draws one, so the sign on it stays legible.
const PAGE_RATIO: f32 = 0.9;

/// How far a file mark's page stands in from each side, and how far down and across its corner is folded, as shares of the mark's side.
const FILE_POINTS: (f32, f32) = (0.1, 0.3);

/// Where an audio mark's note head stands across and down, how wide it is, and how high its stem rises and its flag reaches across, as shares of the mark's side.
const AUDIO_NOTE: (f32, f32, f32, f32, f32) = (0.4, 0.74, 0.24, 0.34, 0.2);

/// Where a video mark's triangle starts and ends across, and its top and foot, as shares of the mark's side.
const VIDEO_PLAY: (f32, f32, f32, f32) = (0.36, 0.7, 0.4, 0.84);

/// Where an archive mark's zipper runs down, where its teeth stand, each to the other side, how wide each is, and where its pull starts and its side, as shares of the mark's side.
const ARCHIVE_ZIPPER: (f32, [f32; 3], f32, (f32, f32)) =
    (0.4, [0.12, 0.27, 0.42], 0.16, (0.56, 0.24));

/// Where a document mark's lines of text run down, and how far in from the page's sides they stand, as shares of the mark's side; the last is shorter, as a paragraph's is.
const DOCUMENT_LINES: ([f32; 3], f32) = ([0.46, 0.64, 0.82], 0.12);

/// Where an image mark's hill rises from its frame's side, its two peaks and the dip between them, and where it meets the other side, as shares of the mark's width and height.
const IMAGE_HILL: [(f32, f32); 5] = [
    (0.0, 0.85),
    (0.38, 0.45),
    (0.6, 0.68),
    (0.75, 0.55),
    (1.0, 0.78),
];
/// Where an image mark's sun stands across and down, and how wide it is, as shares of the mark's side.
const IMAGE_SUN: (f32, f32, f32) = (0.68, 0.3, 0.18);

/// Where a clock mark's long hand and short hand end, as shares of the mark's width and height; both start at its middle.
const CLOCK_HANDS: [(f32, f32); 2] = [(0.5, 0.2), (0.7, 0.62)];

/// The distance of a cubic handle from its end, as a share of the radius, that best fits a quarter circle.
const CIRCLE_HANDLE: f32 = 0.552_284_8;

/// A magnifying glass's lens, as a share of the mark's side; the handle runs from the lens's edge to the far corner.
const SEARCH_LENS: f32 = 0.7;

/// Where a circle's edge crosses its diagonal toward the far corner, as a share of its diameter: the middle plus the radius times one over the square root of two.
const CIRCLE_EDGE: f32 = 0.5 + std::f32::consts::FRAC_1_SQRT_2 / 2.0;

/// How far above and below its middle an eye's lids are pulled, and its pupil's side, as shares of the mark's side: the lids meet at its two ends.
const EYE_POINTS: (f32, f32) = (0.36, 0.34);

/// Where a pause mark's two strokes stand across it, as shares of its side.
const PAUSE_STROKES: [f32; 2] = [0.2, 0.8];

/// How far an arrowhead's two strokes run back from its point, as a share of the mark's side.
const EXTERNAL_HEAD: f32 = 0.6;

/// Where a check's ends and elbow sit in its box, as shares of its width and height.
const CHECK_POINTS: [(f32, f32); 3] = [(0.0, 0.55), (0.38, 0.95), (1.0, 0.1)];

/// Where the symbol inside a sign's ring starts and ends, as shares of the sign's side.
const SIGN_INSET: (f32, f32) = (0.32, 0.68);

/// Where an i's stem starts and ends and where its dot sits, as shares of the sign's height.
const INFO_POINTS: [f32; 3] = [0.46, 0.72, 0.29];

/// Where an exclamation mark's stem starts and ends and where its dot sits, as shares of the warning sign's height.
const WARNING_POINTS: [f32; 3] = [0.4, 0.62, 0.78];

/// How far below its box's top a warning sign's point stands and how far down its base runs, as shares of its height, so its weight sits where a ring's would.
const WARNING_SPAN: (f32, f32) = (0.04, 0.94);

/// How long the stroke drawing a dot runs, as a share of the sign's side: its round caps make it a dot, and a stroke of no length draws nothing.
const DOT: f32 = 0.01;

/// Where an ellipsis mark's three dots stand across it, as shares of its width, a dot's round cap kept inside its box.
const ELLIPSIS_DOTS: [f32; 3] = [0.15, 0.5, 0.85];

/// `length` in whole, even pixels, so what is centered on it meets at the same point wherever its box lands on the pixel grid.
fn even(length: f32) -> f32 {
    (length / 2.0).round() * 2.0
}

/// The square a mark stands in, an icon of the size it is drawn at, as an icon set's square holds its drawing with air round it: words stand as far from a chevron as from an icon, and a theme that maps a mark to an icon moves nothing.
fn mark_box(icon: f32) -> LayoutStyle {
    let side = even(icon);
    LayoutStyle::new().width(side).height(side).shrink(0.0)
}

/// How large a mark's strokes are drawn.
enum Strokes {
    /// At the mark's share of the icon size this reads, centered in the square of that size the mark stands in.
    AtIcon(Rc<dyn Fn() -> f32>),
    /// Filling the box the mark is laid out in, which the control around it sizes, as a checkbox insets its check in its box.
    Filling,
}

impl Strokes {
    /// The long side of the strokes of `shape` inside `room`, in whole even pixels.
    fn long(&self, shape: Mark, room: Rect) -> f32 {
        match self {
            Self::AtIcon(icon) => even(icon() * shape.share()),
            Self::Filling => {
                let fits = match shape {
                    Mark::ChevronDown | Mark::ChevronUp => room.width.min(room.height * 2.0),
                    Mark::ChevronForward | Mark::ChevronBack => room.height.min(room.width * 2.0),
                    _ => room.width.min(room.height),
                };
                (fits / 2.0).floor() * 2.0
            }
        }
    }

    /// Where the strokes of `shape` run inside `room`: their own box, centered on whole pixels.
    fn rect(&self, shape: Mark, room: Rect) -> Rect {
        let long = self.long(shape, room);
        let (width, height) = match shape {
            Mark::ChevronDown | Mark::ChevronUp => (long, long / 2.0),
            Mark::ChevronForward | Mark::ChevronBack => (long / 2.0, long),
            _ => (long, long),
        };
        Rect::new(
            ((room.width - width) / 2.0).floor(),
            ((room.height - height) / 2.0).floor(),
            width,
            height,
        )
    }

    /// The square the icon a theme maps `shape` to is drawn in: the mark's own square, or, for strokes filling a box the control sized, one as much larger than the strokes as an icon is than the mark's share of it, centered on them, so the icon's artwork spans what the strokes would.
    fn artwork(&self, shape: Mark, room: Rect) -> Rect {
        match self {
            Self::AtIcon(_) => room,
            Self::Filling => {
                let side = self.long(shape, room) / shape.share();
                Rect::new(
                    (room.width - side) / 2.0,
                    (room.height - side) / 2.0,
                    side,
                    side,
                )
            }
        }
    }
}

fn mark_path(shape: Mark, rect: Rect, direction: Direction) -> PathData {
    let (w, h) = (rect.width, rect.height);
    let at = |(x, y): (f32, f32)| Point::new(rect.x + x, rect.y + y);
    let stroke = |points: &[(f32, f32)]| {
        let mut path = PathData::new().move_to(at(points[0]));
        for point in &points[1..] {
            path = path.line_to(at(*point));
        }
        path
    };
    let page = || {
        let (side, fold) = (FILE_POINTS.0 * w, FILE_POINTS.1 * w);
        let (start, end) = (side, w - side);
        stroke(&[
            (start, 0.0),
            (end - fold, 0.0),
            (end, fold),
            (end, h),
            (start, h),
        ])
        .close()
        .move_to(at((end - fold, 0.0)))
        .line_to(at((end - fold, fold)))
        .line_to(at((end, fold)))
    };
    let panelled = |rule: f32| {
        stroke(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)])
            .close()
            .move_to(at((rule, 0.0)))
            .line_to(at((rule, h)))
    };
    match (shape, direction) {
        (Mark::ChevronDown, _) => stroke(&[(0.0, 0.0), (w / 2.0, h), (w, 0.0)]),
        (Mark::ChevronUp, _) => stroke(&[(0.0, h), (w / 2.0, 0.0), (w, h)]),
        (Mark::ChevronForward, Direction::Rtl) | (Mark::ChevronBack, Direction::Ltr) => {
            stroke(&[(w, 0.0), (0.0, h / 2.0), (w, h)])
        }
        (Mark::ChevronForward | Mark::ChevronBack, _) => {
            stroke(&[(0.0, 0.0), (w, h / 2.0), (0.0, h)])
        }
        (Mark::Close, _) => stroke(&[(0.0, 0.0), (w, h)])
            .move_to(at((w, 0.0)))
            .line_to(at((0.0, h))),
        (Mark::Check, _) => stroke(&CHECK_POINTS.map(|(x, y)| (x * w, y * h))),
        (Mark::Dash, _) => stroke(&[(0.0, h / 2.0), (w, h / 2.0)]),
        (Mark::Plus, _) => stroke(&[(0.0, h / 2.0), (w, h / 2.0)])
            .move_to(at((w / 2.0, 0.0)))
            .line_to(at((w / 2.0, h))),
        (Mark::Ellipsis, _) => ELLIPSIS_DOTS.iter().fold(PathData::new(), |path, x| {
            path.move_to(at((x * w, h / 2.0)))
                .line_to(at((x * w + DOT * w, h / 2.0)))
        }),
        (Mark::Minimize, _) => stroke(&[(0.0, h / 2.0), (w, h / 2.0)]),
        (Mark::Maximize, _) => stroke(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]).close(),
        (Mark::Restore, _) => {
            let offset = (w * RESTORE_OFFSET).round();
            stroke(&[
                (0.0, offset),
                (w - offset, offset),
                (w - offset, h),
                (0.0, h),
            ])
            .close()
            .move_to(at((offset, offset)))
            .line_to(at((offset, 0.0)))
            .line_to(at((w, 0.0)))
            .line_to(at((w, h - offset)))
            .line_to(at((w - offset, h - offset)))
        }
        (Mark::Ring, _) => ring(rect),
        (Mark::Arc, _) => arc(rect),
        (Mark::Search, _) => {
            let lens = (w * SEARCH_LENS).round();
            let reach = lens * CIRCLE_EDGE;
            ring(Rect::new(0.0, 0.0, lens, lens))
                .move_to(at((reach, reach)))
                .line_to(at((w, h)))
        }
        (Mark::Calendar, _) => {
            let (page, heading, rings) = CALENDAR_POINTS;
            let (page, heading) = (page * h, heading * h);
            let [first, second] = rings.map(|x| x * w);
            stroke(&[(0.0, page), (w, page), (w, h), (0.0, h)])
                .close()
                .move_to(at((0.0, heading)))
                .line_to(at((w, heading)))
                .move_to(at((first, 0.0)))
                .line_to(at((first, page + (heading - page) / 2.0)))
                .move_to(at((second, 0.0)))
                .line_to(at((second, page + (heading - page) / 2.0)))
        }
        (Mark::Clock, _) => {
            let middle = at((w / 2.0, h / 2.0));
            let [long, short] = CLOCK_HANDS.map(|(x, y)| at((x * w, y * h)));
            ring(rect).move_to(long).line_to(middle).line_to(short)
        }
        (Mark::External, Direction::Rtl) => {
            let (head_x, head_y) = (w * EXTERNAL_HEAD, h * EXTERNAL_HEAD);
            stroke(&[(head_x, 0.0), (0.0, 0.0), (0.0, head_y)])
                .move_to(at((0.0, 0.0)))
                .line_to(at((w, h)))
        }
        (Mark::External, _) => {
            let (head_x, head_y) = (w * EXTERNAL_HEAD, h * EXTERNAL_HEAD);
            stroke(&[(w - head_x, 0.0), (w, 0.0), (w, head_y)])
                .move_to(at((w, 0.0)))
                .line_to(at((0.0, h)))
        }
        (Mark::PanelStart, Direction::Ltr) | (Mark::PanelEnd, Direction::Rtl) => {
            panelled(PANEL_RULE * w)
        }
        (Mark::PanelStart | Mark::PanelEnd, _) => panelled(w - PANEL_RULE * w),
        (Mark::Eye, _) => eye(rect),
        (Mark::EyeStruck, _) => eye(rect).move_to(at((0.0, 0.0))).line_to(at((w, h))),
        (Mark::Play, _) => stroke(&[(0.0, 0.0), (w, h / 2.0), (0.0, h)]).close(),
        (Mark::Pause, _) => {
            let [first, second] = PAUSE_STROKES.map(|x| x * w);
            stroke(&[(first, 0.0), (first, h)])
                .move_to(at((second, 0.0)))
                .line_to(at((second, h)))
        }
        (Mark::Retry, _) => {
            let head = w * RETRY_HEAD;
            let ring = Rect::new(head / 2.0, head / 2.0, w - head, h - head);
            let tip = at((w / 2.0, head / 2.0));
            arc(ring)
                .move_to(at((w / 2.0 + head / 2.0, 0.0)))
                .line_to(tip)
                .line_to(at((w / 2.0 + head / 2.0, head)))
        }
        (Mark::File, _) => page(),
        (Mark::Audio, _) => {
            let (x, y, head, stem, flag) = AUDIO_NOTE;
            let (head_w, head_h) = (head * w, head * h);
            let stem_x = x * w + head_w / 2.0;
            let note = Rect::new(x * w - head_w / 2.0, y * h - head_h / 2.0, head_w, head_h);
            ring_onto(page(), note)
                .move_to(at((stem_x, y * h)))
                .line_to(at((stem_x, stem * h)))
                .line_to(at((stem_x + flag * w, (stem + flag) * h)))
        }
        (Mark::Video, _) => {
            let (start, end, top, foot) = VIDEO_PLAY;
            page()
                .move_to(at((start * w, top * h)))
                .line_to(at((end * w, (top + foot) / 2.0 * h)))
                .line_to(at((start * w, foot * h)))
                .close()
        }
        (Mark::Archive, _) => {
            let (x, teeth, tooth, (top, pull)) = ARCHIVE_ZIPPER;
            let (x, tooth, pull) = (x * w, tooth * w, pull * w);
            let mut path = page();
            for (at_y, side) in teeth.into_iter().zip([-1.0, 1.0, -1.0]) {
                path = path
                    .move_to(at((x, at_y * h)))
                    .line_to(at((x + side * tooth, at_y * h)));
            }
            let top = top * h;
            path.move_to(at((x - pull / 2.0, top)))
                .line_to(at((x + pull / 2.0, top)))
                .line_to(at((x + pull / 2.0, top + pull)))
                .line_to(at((x - pull / 2.0, top + pull)))
                .close()
        }
        (Mark::Document, _) => {
            let (lines, inset) = DOCUMENT_LINES;
            let (start, end) = (
                (FILE_POINTS.0 + inset) * w,
                (1.0 - FILE_POINTS.0 - inset) * w,
            );
            let [first, second, last] = lines.map(|y| y * h);
            page()
                .move_to(at((start, first)))
                .line_to(at((end, first)))
                .move_to(at((start, second)))
                .line_to(at((end, second)))
                .move_to(at((start, last)))
                .line_to(at((start + (end - start) * 0.6, last)))
        }
        (Mark::Image, _) => {
            let (x, y, side) = IMAGE_SUN;
            let sun = Rect::new(
                x * w - side * w / 2.0,
                y * h - side * h / 2.0,
                side * w,
                side * h,
            );
            let hill = IMAGE_HILL.map(|(x, y)| (x * w, y * h));
            let mut path = stroke(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)])
                .close()
                .move_to(at(hill[0]));
            for point in &hill[1..] {
                path = path.line_to(at(*point));
            }
            ring_onto(path, sun)
        }
        (Mark::Info, _) => {
            let [top, foot, dot] = INFO_POINTS.map(|y| y * h);
            ring(rect)
                .move_to(at((w / 2.0, top)))
                .line_to(at((w / 2.0, foot)))
                .move_to(at((w / 2.0, dot)))
                .line_to(at((w / 2.0, dot + DOT * h)))
        }
        (Mark::Success, _) => {
            let (near, far) = SIGN_INSET;
            let inside = |(x, y): (f32, f32)| {
                at((w * (near + x * (far - near)), h * (near + y * (far - near))))
            };
            let [start, elbow, end] = CHECK_POINTS.map(inside);
            ring(rect).move_to(start).line_to(elbow).line_to(end)
        }
        (Mark::Warning, _) => {
            let (point, base) = (WARNING_SPAN.0 * h, WARNING_SPAN.1 * h);
            let [top, foot, dot] = WARNING_POINTS.map(|y| y * h);
            stroke(&[(w / 2.0, point), (w, base), (0.0, base)])
                .close()
                .move_to(at((w / 2.0, top)))
                .line_to(at((w / 2.0, foot)))
                .move_to(at((w / 2.0, dot)))
                .line_to(at((w / 2.0, dot + DOT * h)))
        }
        (Mark::Danger, _) => {
            let (near, far) = (SIGN_INSET.0 * w, SIGN_INSET.1 * w);
            ring(rect)
                .move_to(at((near, near)))
                .line_to(at((far, far)))
                .move_to(at((far, near)))
                .line_to(at((near, far)))
        }
    }
}

/// A circle inscribed in `rect`, from four cubic curves.
fn ring(rect: Rect) -> PathData {
    ring_onto(PathData::new(), rect)
}

/// `path` with the circle inscribed in `rect` added to it, from four cubic curves.
fn ring_onto(path: PathData, rect: Rect) -> PathData {
    let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
    let (kx, ky) = (rx * CIRCLE_HANDLE, ry * CIRCLE_HANDLE);
    let at = |x: f32, y: f32| Point::new(rect.x + x, rect.y + y);
    path.move_to(at(rx * 2.0, ry))
        .cubic_to(
            at(rx * 2.0, ry + ky),
            at(rx + kx, ry * 2.0),
            at(rx, ry * 2.0),
        )
        .cubic_to(at(rx - kx, ry * 2.0), at(0.0, ry + ky), at(0.0, ry))
        .cubic_to(at(0.0, ry - ky), at(rx - kx, 0.0), at(rx, 0.0))
        .cubic_to(at(rx + kx, 0.0), at(rx * 2.0, ry - ky), at(rx * 2.0, ry))
        .close()
}

/// An eye across the middle of `rect`: two lids meeting at its ends, and a round pupil between them.
fn eye(rect: Rect) -> PathData {
    let (w, h) = (rect.width, rect.height);
    let (pull, pupil) = (EYE_POINTS.0 * h, EYE_POINTS.1 * w);
    let at = |x: f32, y: f32| Point::new(x, y);
    let middle = h / 2.0;
    let lids = PathData::new()
        .move_to(at(0.0, middle))
        .quad_to(at(w / 2.0, middle - 2.0 * pull), at(w, middle))
        .quad_to(at(w / 2.0, middle + 2.0 * pull), at(0.0, middle))
        .close();
    ring_onto(
        lids,
        Rect::new((w - pupil) / 2.0, middle - pupil / 2.0, pupil, pupil),
    )
}

/// Three quarters of the circle inscribed in `rect`: from its top clockwise round to its left side.
fn arc(rect: Rect) -> PathData {
    let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
    let (kx, ky) = (rx * CIRCLE_HANDLE, ry * CIRCLE_HANDLE);
    let at = |x: f32, y: f32| Point::new(rect.x + x, rect.y + y);
    PathData::new()
        .move_to(at(rx, 0.0))
        .cubic_to(at(rx + kx, 0.0), at(rx * 2.0, ry - ky), at(rx * 2.0, ry))
        .cubic_to(
            at(rx * 2.0, ry + ky),
            at(rx + kx, ry * 2.0),
            at(rx, ry * 2.0),
        )
        .cubic_to(at(rx - kx, ry * 2.0), at(0.0, ry + ky), at(0.0, ry))
}

fn mapped_artwork(shape: Mark) -> Option<Arc<SvgData>> {
    MarkTokens::current().icon(shape).and_then(icon_artwork)
}

#[cfg(feature = "icons")]
fn icon_artwork(icon: &IconName) -> Option<Arc<SvgData>> {
    telar_icons::artwork(icon)
}

#[cfg(not(feature = "icons"))]
fn icon_artwork(_icon: &IconName) -> Option<Arc<SvgData>> {
    None
}

/// The icon a theme maps `shape` to, drawn in `square` and padded inside it as an icon set pads its artwork, as the mark's square holds its strokes.
fn icon_drawing(
    shape: Mark,
    artwork: &SvgData,
    square: Rect,
    ink: Color,
    direction: Direction,
) -> RenderNode {
    let commands = artwork.commands_for(
        square.width,
        square.height,
        Some(ink),
        telar::ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let placed = RenderNode::translate(
        square.x,
        square.y,
        [RenderNode::group(
            commands.iter().cloned().map(RenderNode::Primitive),
        )],
    );
    match shape.follows_the_line() && direction == Direction::Rtl {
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
    }
}

/// One mark in a leaf of its own, drawn or as the theme's icon for it on each paint, so a theme that maps it, or stops, redraws it where it stands.
struct MarkLeaf {
    leaf: LayoutLeaf,
    strokes: Strokes,
    shape: Box<dyn Fn() -> Mark>,
    ink: Box<dyn Fn(&TextStyle) -> Paint>,
}

impl Component for MarkLeaf {
    fn view(&self) -> RenderNode {
        let rect = self.leaf.rect.get();
        // The geometry is in its own coordinates, so a collapsed box would paint over whatever made room for it.
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return RenderNode::Empty;
        }
        let local = Rect::new(0.0, 0.0, rect.width, rect.height);
        let shape = (self.shape)();
        let ink = (self.ink)(&use_inherited_text_style(self.leaf.node));
        let direction = use_direction_at(self.leaf.node);
        let drawing = match mapped_artwork(shape) {
            Some(artwork) => icon_drawing(
                shape,
                &artwork,
                self.strokes.artwork(shape, local),
                ink.solid_color(),
                direction,
            ),
            None => {
                let stroke = Stroke::new(ink, shape.stroke_width());
                let stroke = match shape.is_round() {
                    true => stroke.with_cap(LineCap::Round).with_join(LineJoin::Round),
                    false => stroke,
                };
                let strokes = self.strokes.rect(shape, local);
                RenderNode::translate(
                    strokes.x,
                    strokes.y,
                    [RenderNode::path(
                        Arc::new(mark_path(
                            shape,
                            Rect::new(0.0, 0.0, strokes.width, strokes.height),
                            direction,
                        )),
                        PathStyle::default().with_stroke(stroke),
                    )],
                )
            }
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

/// A mark drawn rather than spelled, since a face cannot be relied on to carry a caret, a tick or a cross at the size and weight of the label beside it, or the icon the theme in force draws it as ([`MarkTokens`]). Strokes are sized from the icon size at `size`, at the share of it the words it stands `beside` take. `ink` picks its color from the text the tree above it declared, so it follows a region that declared its own. Hidden from readers: the control it sits in has the name.
pub fn drawn_mark(
    size: ControlSize,
    beside: MarkBeside,
    shape: impl Fn() -> Mark + Clone + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    mark_at(move || beside.icon_size(size), shape, ink)
}

/// A [`drawn_mark`] sized from the icon size `icon` reads, followed as it changes: for a mark standing in running text, whose size is the text's.
pub(crate) fn mark_at(
    icon: impl Fn() -> f32 + 'static,
    shape: impl Fn() -> Mark + Clone + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let icon: Rc<dyn Fn() -> f32> = Rc::new(icon);
    let drawn = MarkLeaf {
        leaf: LayoutLeaf::register(mark_box(icon()))?,
        strokes: Strokes::AtIcon(icon.clone()),
        shape: Box::new(shape.clone()),
        ink: Box::new(ink),
    }
    .a11y_hidden();
    style_follows(drawn.layout_node(), move || mark_box(icon()));
    Ok(box_item(drawn))
}

/// A mark whose strokes fill the box it is laid out in, which its caller sizes, at its shape's proportions: a check inset in a checkbox by the control's own step rather than drawn at a mark's share of an icon.
pub(crate) fn filling_mark(
    shape: impl Fn() -> Mark + 'static,
    ink: impl Fn(&TextStyle) -> Paint + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let drawn = MarkLeaf {
        leaf: LayoutLeaf::register(LayoutStyle::new().shrink(0.0))?,
        strokes: Strokes::Filling,
        shape: Box::new(shape),
        ink: Box::new(ink),
    }
    .a11y_hidden();
    Ok(box_item(drawn))
}

#[cfg(test)]
#[path = "marks.test.rs"]
mod tests;
