//! Accessibility checks over what a canvas drew and what a reader is told about it.
//!
//! [`check`] reads a [`Frame`] beside the accessibility snapshot of the same moment and reports what would stop someone using the canvas with a screen reader, a keyboard, low vision or an imprecise pointer; [`check_focus`] reads the canvas around one of its stops as the keyboard reaches it and as it was without the keyboard. Each finding names its [`Rule`] and carries the rule's [`Severity`]; a preview that knowingly breaks a rule says so with its `a11y_ignore`, and [`Report::ignoring`] drops those.

use geometry_core::Bands;
use renderer_core::{FillRule, LayerMask, PathData};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use ui_core::accessibility::{Artwork, FrameReading};
use ui_core::focus::{self, TabStop};
use ui_core::least_target;

use crate::backend::{for_each_with_matrix, transform_clip_rect};
use crate::{
    AccessNode, Color, ContrastLevel, ContrastUse, Direction, DrawCommand, LayoutGrid, MIN_TARGET,
    NodeId, Paint, Point, Rect, Role, Size, Span, Transform,
};

use super::{Frame, structure};

const OPAQUE: f32 = 0.999;
const EPSILON: f32 = 0.5;
/// How far outside a ring the color around it is read, so the ring's own antialiased edge is not mistaken for it.
const AROUND: f32 = 1.0;

/// How much a finding matters, what it is about and the finding itself: shared with the platform layer, so a finding made where an application's registries live reaches an overlay drawn somewhere else.
pub use platform_core::{
    AccessRule as Rule, AccessSeverity as Severity, AccessViolation as Violation,
};

/// Everything [`check`] found, in the order of [`Rule::ALL`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Every finding, in the order of [`Rule::ALL`].
    pub violations: Vec<Violation>,
}

impl Report {
    /// The report without the findings of `rules`: what a preview's `a11y_ignore` asks for.
    pub fn ignoring(mut self, rules: &[Rule]) -> Self {
        self.violations
            .retain(|violation| !rules.contains(&violation.rule));
        self
    }

    /// This report and `other` as one, still in the order of [`Rule::ALL`].
    pub fn and(mut self, other: Report) -> Self {
        self.violations.extend(other.violations);
        self.violations
            .sort_by_key(|violation| Rule::ALL.iter().position(|rule| *rule == violation.rule));
        self
    }

    /// Whether nothing was found.
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }

    /// The highest severity found, or `None` for a clean report.
    pub fn worst(&self) -> Option<Severity> {
        self.violations
            .iter()
            .map(|violation| violation.severity)
            .max()
    }

    /// The violations of `rule`.
    pub fn of(&self, rule: Rule) -> impl Iterator<Item = &Violation> {
        self.violations
            .iter()
            .filter(move |violation| violation.rule == rule)
    }

    /// The findings of `severity` or worse.
    pub fn at_least(&self, severity: Severity) -> impl Iterator<Item = &Violation> {
        self.violations
            .iter()
            .filter(move |violation| violation.severity >= severity)
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, violation) in self.violations.iter().enumerate() {
            if index > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{violation}")?;
        }
        Ok(())
    }
}

/// Checks `frame` against `snapshot`, the [`accessibility::surface_snapshot`](ui_core::accessibility::surface_snapshot) of the same commands. A surface nested in the frame is left to [`audit`](super::audit), which checks it in its own world.
///
/// What takes focus, in what order, and what a reader skips are the surface's live state, which commands drawn on a raster target do not carry. A frame [captured](Frame::capture) from a canvas keeps them in its [`access`](Frame::access), so it can be checked whenever; one made from commands alone is read against the surface entered now, so call it with the frame's surface entered and before anything in it changes.
///
/// - **Unnamed controls and pictures:** a control whose name is empty, and a picture (a bitmap or vector art outside every control) that is neither named nor hidden from readers.
/// - **Unnamed widgets:** a list box, a tree, a grid, a tab list, a radio group, a dialog, a progress bar or a column header whose name is empty.
/// - **Symbol-only names:** a control activated by pressing it whose name has no letter or number in it, such as "×" or "⋯".
/// - **Missing states:** a box to tick, a radio or a switch that does not say whether it is on, a slider or a splitter that does not say where it stands, and a combobox that does not say whether its list is showing or, while it is, which list that is.
/// - **Structure:** something standing in a set that [is not made of it](Role::is_made_of), a rule between the items of a list among them, and an item, a row or a cell [standing in no set](Role::stands_in) of its own.
/// - **Heading order:** a heading more than one level deeper than the one read before it. The first may be of any level.
/// - **Landmarks:** a region a reader jumps to with the role and the name of one before it, a second main region, and a main region, a banner, a closing or a complementary one inside another region, a complementary one inside the main one aside.
/// - **Contrast:** each run of text against the nearest opaque fill behind its center, a filled path included where its shape covers that point, with the translucent fills between them composited over it, below [`BODY_TEXT_CONTRAST`](geometry_core::BODY_TEXT_CONTRAST), or [`LARGE_TEXT_CONTRAST`](geometry_core::LARGE_TEXT_CONTRAST) for large text. A text made of several runs is judged by each, in its own ink on its own ground. Text over a picture or a gradient, and text in a disabled control, is not judged.
/// - **Boundary contrast:** an enabled field, box to tick, switch, slider or select none of whose fills and edges stands the [`ContrastUse::ControlBoundary`] minimum from what it is drawn on, so nothing shows where it is. A control that draws nothing inside its own box is judged by the innermost box drawn around it, as a field by its frame. One drawn over a picture or a gradient is not judged, nor, as with text, one a scroll or a clip keeps out of view; one partly in view is judged by the part that shows.
/// - **Target size:** an enabled control smaller than [`MIN_TARGET`] on a side whose 24 px circle, centered on it, reaches another target or another small target's circle, measured where a reader is told it stands: where the pointer reaches it, its drawn box and the part of its grown area it wins against the controls of its own layer, as far along each axis through its center as the pointer keeps finding it. Two small controls crowded together are each told only their own side of what lies between them, and a control a layer draws over is covered, not crowded.
/// - **Hidden focusables:** a Tab stop a reader is not told about, or one collapsed to no size.
/// - **Focus order:** a Tab stop, in the order Tab walks them, that reads before the previous one — on an earlier line and not in a later column, or earlier on the same line — in the direction of the innermost box holding both.
/// - **Missing language:** text that neither the canvas nor anything around it gives a language.
pub fn check(frame: &Frame, snapshot: &[AccessNode]) -> Report {
    check_over(frame, snapshot, &|_, _| frame.background)
}

/// [`check`] for a surface drawn inside another's frame: `behind` is the color showing under a point of the surface, in its own coordinates, wherever the surface paints nothing opaque itself.
pub(crate) fn check_over(
    frame: &Frame,
    snapshot: &[AccessNode],
    behind: &dyn Fn(f32, f32) -> Option<Color>,
) -> Report {
    let live;
    let (reading, tab_order) = match frame.access.as_deref() {
        Some(access) => (&access.reading, access.tab_order.as_slice()),
        None => {
            live = (FrameReading::of(&frame.commands), focus::tab_order());
            (&live.0, live.1.as_slice())
        }
    };
    let walk = Walk::of(frame);
    let mut violations = Vec::new();
    unnamed_controls(snapshot, &mut violations);
    unnamed_widgets(snapshot, &mut violations);
    symbol_only_names(snapshot, &mut violations);
    unnamed_pictures(reading, &walk, &mut violations);
    structure::check(snapshot, &mut violations);
    contrast(snapshot, &walk, behind, &mut violations);
    boundary_contrast(snapshot, reading, &walk, behind, &mut violations);
    target_sizes(snapshot, frame.grid, &mut violations);
    let stops = tab_stops(tab_order, snapshot, &walk);
    hidden_focusables(&stops, &mut violations);
    focus_order(frame.direction, &stops, &walk, reading, &mut violations);
    missing_lang(frame, snapshot, &mut violations);
    Report { violations }
}

/// What a reader is told about a control, with the box the frames draw it as.
#[derive(Clone, Debug)]
pub struct DrawnNode {
    /// The control as a reader is told about it.
    pub node: AccessNode,
    /// The box the frames draw it as.
    pub drawn_as: NodeId,
}

/// A Tab stop as the keyboard reaches it: what a reader is told about it then, the item its cursor rests on, and the canvas around it with the keyboard on it and with the keyboard gone, at the same scroll.
#[derive(Clone, Debug)]
pub struct FocusedStop {
    /// The stop as a reader is told about it while it holds focus.
    pub stop: DrawnNode,
    /// The item among its own that the stop's cursor rests on while it holds focus, as a menu's or a tree's does; `None` for a stop that keeps no cursor, or that points into a list beside it, as a field over its suggestions does, wearing the ring itself.
    pub cursor: Option<DrawnNode>,
    /// The canvas while the stop holds focus.
    pub focused: Frame,
    /// The canvas with nothing focused, scrolled as it is while the stop holds focus.
    pub unfocused: Frame,
}

impl FocusedStop {
    /// What has to show where the keyboard is: the item the cursor rests on, or the stop itself.
    fn marked(&self) -> &DrawnNode {
        self.cursor.as_ref().unwrap_or(&self.stop)
    }
}

/// How far around a stop's box its frames are read: room for a ring drawn outside the box and the color just outside the ring.
const AROUND_STOP: f32 = 48.0;

/// Checks that `stop` shows where the keyboard is.
///
/// What the keyboard reaching a stop changes inside its box is its focus indicator. A ring is judged as the keyboard's ring is drawn, in two bands so that one of them always shows: the better band has to stand the [`ContrastUse::ControlBoundary`] minimum from what it touches, the stop's fill inside it and what is just outside it. On a [`grid`](Frame::grid) of cells a line is a glyph within a cell and touches only that cell's own color, on both sides. An indicator drawn as a change of fill alone has to stand as far from what was there before. A stop whose box looks the same focused or not shows nothing at all.
///
/// A stop whose cursor rests on one of its items shows the keyboard on that item: what is judged is what focus changes there.
///
/// What is judged is the part of the stop's box that the focused frame shows, as a clip leaves it. A stop that stays scrolled or clipped out of view with the keyboard on it shows nothing at all.
///
/// Only the part of the two frames around the stop is read, so checking every stop of a long canvas costs each stop its own neighborhood rather than the whole canvas.
pub fn check_focus(stop: &FocusedStop) -> Report {
    let marked = stop.marked();
    let mut region = grow(marked.node.rect, AROUND_STOP);
    loop {
        let read = FocusRead {
            before: Walk::around(&stop.unfocused, region),
            after: Walk::around(&stop.focused, region),
        };
        let Some(area) = read.after.shown(marked.drawn_as, marked.node.rect) else {
            return Report {
                violations: vec![out_of_view(stop)],
            };
        };
        match read.indicator(stop, area) {
            Judged::Reached(violation) => {
                return Report {
                    violations: violation.into_iter().collect(),
                };
            }
            Judged::Wider(ring) => region = grow(ring, AROUND_STOP),
        }
    }
}

fn out_of_view(stop: &FocusedStop) -> Violation {
    let message = match &stop.cursor {
        Some(item) => format!(
            "{}, which the cursor of {} rests on, stays out of view, so nothing shows where the keyboard is",
            describe(&item.node),
            describe(&stop.stop.node)
        ),
        None => format!(
            "{} stays out of view with the keyboard on it, so nothing shows where focus is",
            describe(&stop.stop.node)
        ),
    };
    Violation::new(Rule::FocusIndicator, message, Some(stop.marked().node.rect))
}

/// The two frames of a stop, read around it.
struct FocusRead {
    before: Walk,
    after: Walk,
}

/// What reading a stop's neighborhood found: a verdict, or a ring reaching past what was read, to be read again around it.
enum Judged {
    Reached(Option<Violation>),
    Wider(Rect),
}

impl FocusRead {
    fn indicator(&self, stop: &FocusedStop, area: Rect) -> Judged {
        let (before, walk) = (&self.before, &self.after);
        let background = stop.focused.background.or(stop.unfocused.background);
        let seen: HashSet<ShapeKey> = before.shapes.iter().map(Shape::key).collect();
        let changed: Vec<&Shape> = walk
            .shapes
            .iter()
            .filter(|shape| shape.rect.overlaps(area))
            .filter(|shape| !seen.contains(&shape.key()))
            .collect();
        let needed = ContrastUse::ControlBoundary.minimum(ContrastLevel::Standard);
        let violation = |message: String| {
            Judged::Reached(Some(Violation::new(
                Rule::FocusIndicator,
                message,
                Some(area),
            )))
        };
        if changed.is_empty() {
            return violation(match &stop.cursor {
                Some(item) => format!(
                    "nothing marks {}, which the cursor of {} rests on",
                    describe(&item.node),
                    describe(&stop.stop.node)
                ),
                None => format!(
                    "{} looks the same with the keyboard on it: nothing shows where focus is",
                    describe(&stop.stop.node)
                ),
            });
        }
        let bands: Vec<(&Shape, Color)> = changed
            .iter()
            .filter_map(|shape| match shape.edge_ink() {
                Some(Ink::Solid(color)) => Some((*shape, color)),
                _ => None,
            })
            .collect();
        if bands.is_empty() {
            let best = changed
                .iter()
                .filter(|shape| matches!(shape.fill, Some(Ink::Solid(_))))
                .filter_map(|shape| {
                    let (x, y) = center(shape.rect);
                    let now = walk.backdrop(x, y, shape.upto, background)?;
                    let was = before.backdrop(x, y, before.fills.len(), background)?;
                    Some(now.contrast_ratio(was))
                })
                .fold(None, |best: Option<f32>, ratio| {
                    Some(best.map_or(ratio, |best| best.max(ratio)))
                });
            let Some(best) = best else {
                return Judged::Reached(None);
            };
            return Judged::Reached((best + 0.005 < needed).then(|| {
                Violation::new(
                    Rule::FocusIndicator,
                    format!(
                        "{} shows focus only by a change of fill {best:.2}:1 from what was there; it needs {needed}:1",
                        describe(&stop.stop.node)
                    ),
                    Some(area),
                )
            }));
        }
        let ring = bands
            .iter()
            .map(|(shape, _)| shape.rect)
            .reduce(Rect::union)
            .unwrap_or(area);
        if walk
            .region
            .is_some_and(|region| !within(grow(ring, AROUND + EPSILON), region))
        {
            return Judged::Wider(ring);
        }
        let under = bands
            .iter()
            .map(|(shape, _)| shape.under)
            .min()
            .unwrap_or(0);
        let upto = bands.iter().map(|(shape, _)| shape.upto).max().unwrap_or(0);
        let grid = stop.focused.grid;
        let touched: Vec<(&str, Option<Color>)> = if grid.is_unit() {
            let (x, y) = center(area);
            let inside = walk.backdrop(x, y, upto, background);
            let outside = edge_middles(grow(ring, AROUND))
                .map(|(x, y)| walk.backdrop(x, y, under, background));
            std::iter::once(("its fill", inside))
                .chain(outside.map(|color| ("what is around it", color)))
                .collect()
        } else {
            let (half_x, half_y) = (grid.x() / 2.0, grid.y() / 2.0);
            edge_middles(inside_edge(ring, [half_y, half_x, half_y, half_x]))
                .map(|(x, y)| {
                    (
                        "the cells it is drawn in",
                        walk.backdrop(x, y, upto, background),
                    )
                })
                .into()
        };
        let better_band = |against: Color| {
            bands
                .iter()
                .map(|(_, band)| band.over(against).contrast_ratio(against))
                .fold(0.0f32, f32::max)
        };
        let short = touched
            .into_iter()
            .filter_map(|(what, against)| against.map(|against| (what, better_band(against))))
            .filter(|(_, ratio)| ratio + 0.005 < needed)
            .min_by(|(_, a), (_, b)| a.total_cmp(b));
        let Some((what, ratio)) = short else {
            return Judged::Reached(None);
        };
        violation(format!(
            "the ring {} wears with the keyboard on it is {ratio:.2}:1 against {what} at best; it needs {needed}:1",
            describe(&stop.stop.node)
        ))
    }
}

/// The middle of each of the four edges of `rect`.
fn edge_middles(rect: Rect) -> [(f32, f32); 4] {
    let (x, y) = center(rect);
    [
        (rect.x, y),
        (rect.x + rect.width, y),
        (x, rect.y),
        (x, rect.y + rect.height),
    ]
}

/// `rect` grown by `by` on every side.
fn grow(rect: Rect, by: f32) -> Rect {
    Rect::new(
        rect.x - by,
        rect.y - by,
        rect.width + 2.0 * by,
        rect.height + 2.0 * by,
    )
}

fn inside_edge(rect: Rect, [top, right, bottom, left]: [f32; 4]) -> Rect {
    Rect::new(
        rect.x + left,
        rect.y + top,
        rect.width - left - right,
        rect.height - top - bottom,
    )
}

fn unnamed_controls(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    for node in snapshot {
        // A cell with nothing in it is read as blank, under the column and the row it is in.
        let may_be_blank = node.role == Role::GridCell;
        if node.id.is_some()
            && node.role.is_control()
            && !may_be_blank
            && node.name.trim().is_empty()
        {
            out.push(Violation::new(
                Rule::UnnamedControl,
                format!(
                    "a {} has no name, so a reader announces only its role",
                    node.role.as_str()
                ),
                Some(node.rect),
            ));
        }
    }
}

fn unnamed_widgets(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    for node in snapshot {
        if needs_name(&node.role) && node.name.trim().is_empty() {
            out.push(Violation::new(
                Rule::UnnamedWidget,
                format!(
                    "a {} has no name, so a reader cannot tell it from another: name it with `a11y_label`",
                    node.role.as_str()
                ),
                Some(node.rect),
            ));
        }
    }
}

/// What a reader moves into or is told about as a whole, and tells from another of its kind only by its name.
fn needs_name(role: &Role) -> bool {
    matches!(
        role,
        Role::ListBox
            | Role::Tree
            | Role::Grid
            | Role::TreeGrid
            | Role::Table
            | Role::TabList
            | Role::RadioGroup
            | Role::NamedGroup
            | Role::Dialog
            | Role::AlertDialog
            | Role::ProgressBar
            | Role::Meter
            | Role::ColumnHeader
            | Role::RowHeader
    )
}

fn symbol_only_names(snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    for node in snapshot {
        let name = node.name.trim();
        if node.id.is_some()
            && activates(&node.role)
            && !name.is_empty()
            && !has_word_character(name)
        {
            out.push(Violation::new(
                Rule::SymbolOnlyName,
                format!(
                    "{} is named only by symbols, which a reader spells out or skips: give it a name in words",
                    describe(node)
                ),
                Some(node.rect),
            ));
        }
    }
}

fn activates(role: &Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Link(_)
            | Role::CheckBox
            | Role::Radio
            | Role::Switch
            | Role::Tab
            | Role::MenuItem
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::Option
            | Role::Disclosure
            | Role::TreeItem
    )
}

fn has_word_character(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric)
}

/// One finding per box: the pieces of one picture drawn in the same box are the one picture.
fn unnamed_pictures(reading: &FrameReading, walk: &Walk, out: &mut Vec<Violation>) {
    let artwork: HashMap<usize, &Artwork> = reading
        .artwork()
        .iter()
        .map(|art| (art.index, art))
        .collect();
    let mut seen = HashSet::new();
    for art in &walk.art {
        let Some(read) = artwork.get(&art.index) else {
            continue;
        };
        if read.in_control || !seen.insert(read.node) || read.skipped || read.name.is_some() {
            continue;
        }
        out.push(Violation::new(
            Rule::UnnamedPicture,
            "a picture has no name: give it one, or hide it from readers if it only decorates",
            Some(art.rect),
        ));
    }
}

fn contrast(
    snapshot: &[AccessNode],
    walk: &Walk,
    behind: &dyn Fn(f32, f32) -> Option<Color>,
    out: &mut Vec<Violation>,
) {
    let disabled: Vec<Rect> = snapshot
        .iter()
        .filter(|node| node.id.is_some() && !node.enabled)
        .map(|node| node.rect)
        .collect();
    let disabled_bands = Bands::new(disabled.iter().copied());
    for run in &walk.text {
        let Some(ink) = run.color else { continue };
        let (x, y) = center(run.rect);
        if disabled_bands
            .at(y)
            .into_iter()
            .any(|i| disabled[i].contains(x, y))
        {
            continue;
        }
        let painted = || walk.behind_run(run, (x, y), behind(x, y));
        let backdrop = match run.ground {
            Some(ground) if ground.a >= OPAQUE => Some(ground),
            Some(ground) => painted().map(|under| ground.over(under)),
            None => painted(),
        };
        let Some(backdrop) = backdrop else { continue };
        let ink = ink.over(backdrop);
        let ratio = ink.contrast_ratio(backdrop);
        let large = run.size >= 24.0 || (run.size >= 18.66 && run.weight >= 700);
        let needed = if large {
            geometry_core::LARGE_TEXT_CONTRAST
        } else {
            geometry_core::BODY_TEXT_CONTRAST
        };
        if ratio + 0.005 < needed {
            out.push(Violation::new(
                Rule::Contrast,
                format!(
                    "{:?} is {ratio:.2}:1 against its background; text this size needs {needed}:1",
                    run.text.trim()
                ),
                Some(run.rect),
            ));
        }
    }
}

/// A control a person finds by its edges rather than by words it draws: a button or a link says what it is in its label, a field drawn with no edge is an empty stretch of page.
fn found_by_edges(role: &Role) -> bool {
    matches!(
        role,
        Role::TextInput
            | Role::MultilineTextInput
            | Role::ComboBox
            | Role::EditableComboBox
            | Role::SpinButton
            | Role::CheckBox
            | Role::Radio
            | Role::Switch
            | Role::Slider
    )
}

fn boundary_contrast(
    snapshot: &[AccessNode],
    reading: &FrameReading,
    walk: &Walk,
    behind: &dyn Fn(f32, f32) -> Option<Color>,
    out: &mut Vec<Violation>,
) {
    let needed = ContrastUse::ControlBoundary.minimum(ContrastLevel::Standard);
    for node in snapshot {
        if !node.enabled || !found_by_edges(&node.role) {
            continue;
        }
        let Some(shown) = node
            .id
            .filter(|id| id.surface.is_none())
            .and_then(|id| reading.box_of(id.id))
            .and_then(|drawn_as| walk.shown(drawn_as, node.rect))
        else {
            continue;
        };
        let mut best = 0.0f32;
        let mut unknown = false;
        for shape in edges_of(walk, shown) {
            let (x, y) = center(shape.rect);
            let Some(under) = walk.backdrop(x, y, shape.under, behind(x, y)) else {
                unknown |= walk.obscured(x, y, shape.under);
                continue;
            };
            for ink in [shape.fill, shape.edge_ink()].into_iter().flatten() {
                match ink {
                    Ink::Solid(color) => best = best.max(color.over(under).contrast_ratio(under)),
                    Ink::Unknown => unknown = true,
                }
            }
        }
        if best + 0.005 < needed && !unknown {
            out.push(Violation::new(
                Rule::BoundaryContrast,
                format!(
                    "{} stands {best:.2}:1 from what it is drawn on at best, so nothing shows where it is; its edge or fill needs {needed}:1",
                    describe(node)
                ),
                Some(node.rect),
            ));
        }
    }
}

/// What draws the edges of a control at `rect`: the shapes inside it, or, where it draws none of its own, the innermost frame around it, as a field's is drawn round the line it types into, with every band that frame is drawn in: a focus ring is two, one inside the other.
fn edges_of(walk: &Walk, rect: Rect) -> Vec<&Shape> {
    let inside: Vec<&Shape> = walk
        .shape_bands
        .crossing(rect.y - EPSILON, rect.y + rect.height + EPSILON)
        .into_iter()
        .map(|i| &walk.shapes[i])
        .filter(|shape| within(shape.rect, rect))
        .collect();
    if !inside.is_empty() {
        return inside;
    }
    let mut around: Vec<&Shape> = walk
        .shape_bands
        .crossing(rect.y, rect.y + rect.height)
        .into_iter()
        .map(|i| &walk.shapes[i])
        .filter(|shape| within(rect, shape.rect))
        .collect();
    around.sort_by(|a, b| area(a.rect).total_cmp(&area(b.rect)));
    let bands = around
        .windows(2)
        .take_while(|pair| is_next_band(pair[1], pair[0].rect))
        .count();
    around.truncate(bands + 1);
    around
}

/// Whether the edge of `outer` ends where `inner` begins, on every side.
fn is_next_band(outer: &Shape, inner: Rect) -> bool {
    outer
        .edge
        .is_some_and(|edge| within(inside_edge(outer.rect, edge.widths), inner))
}

fn area(rect: Rect) -> f32 {
    rect.width * rect.height
}

/// A target is found a step of its surface at a time, so on a grid of cells what is measured down is rows: each length there counts as if the least target were as tall as [`MIN_TARGET`].
fn target_sizes(snapshot: &[AccessNode], grid: LayoutGrid, out: &mut Vec<Violation>) {
    let least = least_target(grid);
    let (across, down) = (MIN_TARGET / least.width, MIN_TARGET / least.height);
    let counted = |rect: Rect| {
        Rect::new(
            rect.x * across,
            rect.y * down,
            rect.width * across,
            rect.height * down,
        )
    };
    let targets: Vec<&AccessNode> = snapshot
        .iter()
        .filter(|node| node.id.is_some() && node.enabled && node.role.is_control())
        .collect();
    let small =
        |rect: Rect| rect.width + EPSILON < MIN_TARGET || rect.height + EPSILON < MIN_TARGET;
    let radius = MIN_TARGET / 2.0;
    let rects: Vec<Rect> = targets.iter().map(|target| counted(target.rect)).collect();
    let bands = Bands::new(rects.iter().copied());
    for (index, target) in targets.iter().enumerate() {
        if !small(rects[index]) {
            continue;
        }
        let (x, y) = center(rects[index]);
        let crowded = bands
            .crossing(y - MIN_TARGET - EPSILON, y + MIN_TARGET + EPSILON)
            .into_iter()
            .filter(|other| *other != index)
            .map(|other| rects[other])
            .any(|other| {
                let (ox, oy) = center(other);
                distance_to_rect(x, y, other) + EPSILON < radius
                    || (small(other) && (x - ox).hypot(y - oy) + EPSILON < MIN_TARGET)
            });
        if crowded {
            out.push(Violation::new(
                Rule::TargetSize,
                format!(
                    "{} is {:.0}×{:.0}, smaller than {:.0}×{:.0} with another target within reach",
                    describe(target),
                    target.rect.width,
                    target.rect.height,
                    least.width,
                    least.height
                ),
                Some(target.rect),
            ));
        }
    }
}

/// A control Tab stops at, with what a reader is told about it when it is told anything.
struct Stop<'a> {
    node: NodeId,
    role: Role,
    /// Where the frame places its box.
    placed: Option<Rect>,
    read: Option<&'a AccessNode>,
}

/// The stops `tab_order` names that stand for a box; a focus id that belongs to no widget has nothing to show or tell.
fn tab_stops<'a>(tab_order: &[TabStop], snapshot: &'a [AccessNode], walk: &Walk) -> Vec<Stop<'a>> {
    let read: HashMap<platform_core::AccessId, &AccessNode> = snapshot
        .iter()
        .filter_map(|node| node.id.map(|id| (id, node)))
        .collect();
    tab_order
        .iter()
        .filter_map(|stop| {
            let node = stop.node?;
            Some(Stop {
                node,
                role: stop.role.clone(),
                placed: walk.boxes.get(&node).copied(),
                read: read.get(&platform_core::AccessId::own(stop.id)).copied(),
            })
        })
        .collect()
}

fn hidden_focusables(stops: &[Stop<'_>], out: &mut Vec<Violation>) {
    for stop in stops {
        let message = match stop.read {
            None => format!(
                "a {} takes focus, but a reader is never told it is there",
                stop.role.as_str()
            ),
            Some(node) if node.rect.width < 1.0 || node.rect.height < 1.0 => format!(
                "{} takes focus, but is collapsed to no size",
                describe(node)
            ),
            Some(_) => continue,
        };
        let rect = stop.read.map(|node| node.rect).or(stop.placed);
        out.push(Violation::new(Rule::HiddenFocusable, message, rect));
    }
}

/// Each step Tab takes is judged in the direction of the innermost box holding both its stops, the way a row laid out in that box places them.
fn focus_order(
    surface: Direction,
    stops: &[Stop<'_>],
    walk: &Walk,
    reading: &FrameReading,
    out: &mut Vec<Violation>,
) {
    let order: Vec<(NodeId, &AccessNode)> = stops
        .iter()
        .filter_map(|stop| Some((stop.node, stop.read?)))
        .collect();
    let read: HashMap<NodeId, &AccessNode> = order.iter().copied().collect();
    for pair in order.windows(2) {
        let [(from_node, from), (to_node, to)] = pair else {
            continue;
        };
        let direction = walk
            .holding_both(*from_node, *to_node)
            .and_then(|holder| reading.get(holder)?.direction)
            .unwrap_or(surface);
        let (left, entered) = walk.judged(*from_node, *to_node);
        if left == entered {
            continue;
        }
        let (Some(left_read), Some(entered_read)) = (read.get(&left), read.get(&entered)) else {
            continue;
        };
        let (left_at, entered_at) =
            walk.focused_at((left, left_read.rect), (entered, entered_read.rect));
        if reads_before(entered_at, left_at, direction) {
            out.push(Violation::new(
                Rule::FocusOrder,
                format!(
                    "Tab moves from {} to {}, which reads before it",
                    describe(from),
                    describe(to)
                ),
                Some(to.rect),
            ));
        }
    }
}

/// Whether `next` comes before `previous` in reading order: on an earlier line without being in a later column, or earlier along the same line.
fn reads_before(next: Rect, previous: Rect, direction: Direction) -> bool {
    let rtl = direction == Direction::Rtl;
    let (next_start, next_end) = (next.x, next.x + next.width);
    let (previous_start, previous_end) = (previous.x, previous.x + previous.width);
    let later_column = if rtl {
        next_end <= previous_start + EPSILON
    } else {
        next_start + EPSILON >= previous_end
    };
    let earlier_on_line = if rtl {
        next_start + EPSILON >= previous_end
    } else {
        next_end <= previous_start + EPSILON
    };
    let above = next.y + next.height <= previous.y + EPSILON;
    let overlap = (next.y + next.height).min(previous.y + previous.height) - next.y.max(previous.y);
    let same_line = overlap >= next.height.min(previous.height) / 2.0;
    (above && !later_column) || (same_line && earlier_on_line)
}

fn missing_lang(frame: &Frame, snapshot: &[AccessNode], out: &mut Vec<Violation>) {
    if frame.lang.is_some() {
        return;
    }
    let unlabeled = snapshot
        .iter()
        .any(|node| !node.name.trim().is_empty() && node.lang.is_none());
    if unlabeled {
        out.push(Violation::new(
            Rule::MissingLang,
            "the canvas names no language, so a reader guesses how to pronounce its text",
            None,
        ));
    }
}

/// What a frame paints, read for the color it shows under a surface drawn inside it.
pub(crate) struct Painted(Walk);

impl Painted {
    pub(crate) fn of(frame: &Frame) -> Self {
        Self(Walk::of(frame))
    }

    /// The color the frame shows at (`x`, `y`), with `background` under everything it paints.
    pub(crate) fn at(&self, x: f32, y: f32, background: Option<Color>) -> Option<Color> {
        self.0.backdrop(x, y, self.0.fills.len(), background)
    }
}

/// The frame as the checks read it: what is painted where, the shapes that paint it, which text sits on what, the pictures, and where each box is placed.
struct Walk {
    /// The part of the frame read, everything painted outside it left out; `None` for the whole frame.
    region: Option<Rect>,
    fills: Vec<Fill>,
    /// The fills by the bands of the frame they cross, for finding what is painted under a point.
    fill_bands: Bands,
    shapes: Vec<Shape>,
    shape_bands: Bands,
    text: Vec<Run>,
    /// Everything painted that can be part of a picture, where it shows: which of it is, the reading of the frame says.
    art: Vec<Art>,
    boxes: HashMap<NodeId, Rect>,
    /// The clip in force where the frame draws each box, for a box whose layer shows at all: the part of the canvas it can be seen in.
    views: HashMap<NodeId, Rect>,
    /// The areas that clip each box, outermost first.
    areas: HashMap<NodeId, Rc<[Area]>>,
    /// The box the frame first draws each box in, and for what a control discloses over the page, that control; a box drawn in none is left out.
    holders: HashMap<NodeId, NodeId>,
    /// The control each box a disclosed overlay's content hangs from belongs to, which Tab walks it right after.
    disclosed: HashMap<NodeId, NodeId>,
}

enum Fill {
    Solid {
        rect: Rect,
        color: Color,
    },
    /// A path filled in one color, which paints only the points its shape covers within `rect`, its placed bounds.
    Path {
        rect: Rect,
        color: Color,
        data: Arc<PathData>,
        rule: FillRule,
        /// From the frame's coordinates back to the path's own.
        inverse: Transform,
    },
    /// Paint whose color under a point the frame does not say: a picture, a gradient.
    Unknown {
        rect: Rect,
    },
}

impl Fill {
    fn rect(&self) -> Rect {
        match self {
            Fill::Solid { rect, .. } | Fill::Path { rect, .. } | Fill::Unknown { rect } => *rect,
        }
    }

    /// What the fill paints at (`x`, `y`), or `None` where it paints nothing.
    fn at(&self, x: f32, y: f32) -> Option<Ink> {
        match self {
            Fill::Solid { rect, color } => rect.contains(x, y).then_some(Ink::Solid(*color)),
            Fill::Path {
                rect,
                color,
                data,
                rule,
                inverse,
            } => (rect.contains(x, y) && data.contains(inverse.apply(Point::new(x, y)), *rule))
                .then_some(Ink::Solid(*color)),
            Fill::Unknown { rect } => rect.contains(x, y).then_some(Ink::Unknown),
        }
    }
}

/// The paint of a shape's fill or edge: one color, or one that varies across it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ink {
    Solid(Color),
    Unknown,
}

impl Ink {
    fn of(paint: &Paint, opacity: f32) -> Option<Self> {
        match paint {
            Paint::Solid(color) if color.a * opacity > 0.0 => {
                Some(Ink::Solid(color.with_alpha(color.a * opacity)))
            }
            Paint::Solid(_) => None,
            Paint::Gradient(_) => Some(Ink::Unknown),
        }
    }
}

/// A box or a path as painted: what tells a control from what it is drawn on, and what a focus ring is drawn with.
struct Shape {
    rect: Rect,
    fill: Option<Ink>,
    edge: Option<Edge>,
    /// How many fills were painted before it.
    under: usize,
    /// How many fills were painted once its own was.
    upto: usize,
}

/// A box's border or a path's stroke: its paint, and how thick it is on each side.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    ink: Ink,
    widths: [f32; 4],
}

/// What a shape looks like, to tell by hashing whether a frame drew it already: its rect, its fill and its edge, bit for bit.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ShapeKey {
    rect: [u32; 4],
    fill: [u32; 5],
    edge: [u32; 9],
}

fn bits(value: f32) -> u32 {
    // Adding zero makes a negative zero positive, so the two zeros that compare equal hash alike.
    (value + 0.0).to_bits()
}

fn ink_bits(ink: Option<Ink>) -> [u32; 5] {
    match ink {
        None => [0; 5],
        Some(Ink::Unknown) => [1, 0, 0, 0, 0],
        Some(Ink::Solid(color)) => [
            2,
            bits(color.r),
            bits(color.g),
            bits(color.b),
            bits(color.a),
        ],
    }
}

impl Shape {
    fn key(&self) -> ShapeKey {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        let mut edge = [0; 9];
        if let Some(Edge { ink, widths }) = self.edge {
            edge[..5].copy_from_slice(&ink_bits(Some(ink)));
            for (at, width) in edge[5..].iter_mut().zip(widths) {
                *at = bits(width);
            }
        }
        ShapeKey {
            rect: [bits(x), bits(y), bits(width), bits(height)],
            fill: ink_bits(self.fill),
            edge,
        }
    }

    fn edge_ink(&self) -> Option<Ink> {
        self.edge.map(|edge| edge.ink)
    }
}

struct Run {
    text: String,
    rect: Rect,
    /// `None` for ink that is not one color.
    color: Option<Color>,
    size: f32,
    weight: u16,
    /// The ground its own span draws under it, over everything painted before.
    ground: Option<Color>,
    /// Whether it is all of its text, drawn in one look.
    is_whole: bool,
    /// How many fills were painted before its text.
    over: usize,
}

impl Run {
    /// Whether `other`, of the same text, is drawn in the same ink, at the same size and on the same ground.
    fn looks_like(&self, other: &Run) -> bool {
        (self.color, self.size, self.weight, self.ground)
            == (other.color, other.size, other.weight, other.ground)
    }
}

struct Art {
    index: usize,
    rect: Rect,
}

/// A box that shows only what stands in it, a scroll area or a rounded card.
#[derive(Clone, Copy)]
struct Area {
    /// The command that opens it, which tells two areas standing at one place apart.
    at: usize,
    rect: Rect,
}

#[derive(Clone, Copy)]
struct Layer {
    opacity: f32,
    hidden: bool,
}

impl Walk {
    fn of(frame: &Frame) -> Self {
        Self::reading(frame, None)
    }

    /// The part of `frame` that paints inside `region`.
    fn around(frame: &Frame, region: Rect) -> Self {
        Self::reading(frame, Some(region))
    }

    /// `node` and the boxes the frame draws it in, innermost first.
    fn lineage(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(node), |at| self.holders.get(at).copied())
    }

    /// The boxes a step of Tab from `from` to `to` is judged by: each one, but for one inside what a control discloses that the other is outside, that control, since Tab walks the disclosure right after it.
    fn judged(&self, from: NodeId, to: NodeId) -> (NodeId, NodeId) {
        let disclosures = |node: NodeId| -> Vec<NodeId> {
            self.lineage(node)
                .filter(|at| self.disclosed.contains_key(at))
                .collect()
        };
        let (around_from, around_to) = (disclosures(from), disclosures(to));
        let shared = around_from
            .iter()
            .rev()
            .zip(around_to.iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let standing = |node: NodeId, around: &[NodeId]| match around.len() > shared {
            true => self.disclosed[&around[around.len() - shared - 1]],
            false => node,
        };
        (standing(from, &around_from), standing(to, &around_to))
    }

    /// Where each of two boxes stands with the keyboard on it: one scrolled out of an area that shows it and not the other is brought to the nearest edge of that area.
    fn focused_at(&self, a: (NodeId, Rect), b: (NodeId, Rect)) -> (Rect, Rect) {
        let around = |node: NodeId| self.areas.get(&node).map_or(&[][..], |areas| &areas[..]);
        let (around_a, around_b) = (around(a.0), around(b.0));
        let shared = around_a
            .iter()
            .zip(around_b)
            .take_while(|(a, b)| a.at == b.at)
            .count();
        let brought = |rect: Rect, areas: &[Area]| match areas.get(shared) {
            Some(area) => Rect::new(
                rect.x
                    .min(area.rect.x + area.rect.width - rect.width)
                    .max(area.rect.x),
                rect.y
                    .min(area.rect.y + area.rect.height - rect.height)
                    .max(area.rect.y),
                rect.width,
                rect.height,
            ),
            None => rect,
        };
        (brought(a.1, around_a), brought(b.1, around_b))
    }

    /// The innermost box the frame draws both `a` and `b` in, either of them included; `None` where only the surface holds both.
    fn holding_both(&self, a: NodeId, b: NodeId) -> Option<NodeId> {
        let around_a: HashSet<NodeId> = self.lineage(a).collect();
        self.lineage(b).find(|at| around_a.contains(at))
    }

    fn reading(frame: &Frame, region: Option<Rect>) -> Self {
        let mut walk = Walk {
            region,
            fills: Vec::new(),
            fill_bands: Bands::default(),
            shapes: Vec::new(),
            shape_bands: Bands::default(),
            text: Vec::new(),
            art: Vec::new(),
            boxes: HashMap::new(),
            views: HashMap::new(),
            areas: HashMap::new(),
            holders: HashMap::new(),
            disclosed: HashMap::new(),
        };
        let mut held: Vec<NodeId> = Vec::new();
        let unbounded = Rect::new(
            -f32::MAX / 4.0,
            -f32::MAX / 4.0,
            f32::MAX / 2.0,
            f32::MAX / 2.0,
        );
        let mut clips = vec![unbounded];
        let mut areas: Vec<Rc<[Area]>> = vec![Rc::default()];
        let mut layers = vec![Layer {
            opacity: 1.0,
            hidden: false,
        }];
        let mut at = 0usize;
        let mut nested = 0usize;
        for_each_with_matrix(&frame.commands, |command, matrix| {
            let index = at;
            at += 1;
            // A surface nested in the frame is checked on its own, in its own world: see `super::audit`.
            match command {
                DrawCommand::PushSurface { .. } => {
                    nested += 1;
                    return;
                }
                DrawCommand::PopSurface => {
                    nested = nested.saturating_sub(1);
                    return;
                }
                _ if nested > 0 => return,
                _ => {}
            }
            let clip = *clips.last().unwrap_or(&unbounded);
            let layer = *layers.last().unwrap_or(&Layer {
                opacity: 1.0,
                hidden: false,
            });
            let shows = !layer.hidden && layer.opacity > 0.0;
            let placed = |rect: Rect| {
                transform_clip_rect(matrix, rect)
                    .intersect(clip)
                    .filter(|_| shows)
                    .filter(|placed| region.is_none_or(|region| placed.overlaps(region)))
            };
            match command {
                DrawCommand::PushElement { element } => {
                    let node = NodeId::from(element.id.0);
                    walk.boxes.entry(node).or_insert(element.rect);
                    if let Some(areas) = areas.last() {
                        walk.areas.entry(node).or_insert_with(|| Rc::clone(areas));
                    }
                    if shows {
                        walk.views.entry(node).or_insert(clip);
                    }
                    let owner = match element.fixed_at {
                        Some(renderer_core::FixedAt::After(owner)) => Some(NodeId::from(owner.0)),
                        _ => None,
                    };
                    if let Some(owner) = owner {
                        walk.disclosed.insert(node, owner);
                    }
                    if let Some(holder) = held.last().copied().or(owner) {
                        walk.holders.entry(node).or_insert(holder);
                    }
                    held.push(node);
                }
                DrawCommand::PopElement => {
                    held.pop();
                }
                DrawCommand::PushClip { rect, .. } => {
                    let area = Area {
                        at: index,
                        rect: transform_clip_rect(matrix, *rect),
                    };
                    let around = areas
                        .last()
                        .into_iter()
                        .flat_map(|areas| areas.iter().copied());
                    areas.push(around.chain([area]).collect());
                    let placed = area
                        .rect
                        .intersect(clip)
                        .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
                    clips.push(placed);
                }
                DrawCommand::PopClip => {
                    clips.pop();
                    areas.pop();
                }
                DrawCommand::PushLayer { opacity, mask, .. } => layers.push(Layer {
                    opacity: layer.opacity * opacity,
                    hidden: layer.hidden || *mask == LayerMask::Source,
                }),
                DrawCommand::PopLayer => {
                    layers.pop();
                }
                DrawCommand::Rect { rect, style } => {
                    let Some(rect) = placed(*rect) else { return };
                    let fill = style
                        .fill
                        .as_ref()
                        .and_then(|fill| Ink::of(fill, layer.opacity));
                    let edge = style
                        .border
                        .filter(|border| border.widths.iter().any(|width| *width > 0.0))
                        .and_then(|border| {
                            Some(Edge {
                                ink: Ink::of(&border.paint, layer.opacity)?,
                                widths: border.widths,
                            })
                        });
                    let under = walk.fills.len();
                    match fill {
                        Some(Ink::Solid(color)) => walk.fills.push(Fill::Solid { rect, color }),
                        Some(Ink::Unknown) => walk.fills.push(Fill::Unknown { rect }),
                        None => {}
                    }
                    if fill.is_some() || edge.is_some() {
                        walk.art.push(Art { index, rect });
                    }
                    walk.push_shape(rect, fill, edge, under);
                }
                DrawCommand::Line { p1, p2, style } => {
                    let reach = style.width / 2.0;
                    let span = Rect::new(
                        p1.x.min(p2.x) - reach,
                        p1.y.min(p2.y) - reach,
                        (p1.x - p2.x).abs() + style.width,
                        (p1.y - p2.y).abs() + style.width,
                    );
                    if let Some(rect) = placed(span) {
                        walk.art.push(Art { index, rect });
                    }
                }
                DrawCommand::Image { rect, .. } => {
                    if let Some(placed) = placed(*rect) {
                        walk.fills.push(Fill::Unknown { rect: placed });
                        walk.art.push(Art {
                            index,
                            rect: placed,
                        });
                    }
                }
                DrawCommand::Path { data, style } => {
                    let fill = style
                        .fill
                        .as_ref()
                        .and_then(|fill| Ink::of(fill, layer.opacity));
                    let edge = style.stroke.as_ref().and_then(|stroke| {
                        Some(Edge {
                            ink: Ink::of(&stroke.paint, layer.opacity)?,
                            widths: [stroke.width; 4],
                        })
                    });
                    let Some(rect) = data.bounds().and_then(placed) else {
                        return;
                    };
                    let under = walk.fills.len();
                    match (fill, matrix.invert()) {
                        (Some(Ink::Solid(color)), Some(inverse)) => walk.fills.push(Fill::Path {
                            rect,
                            color,
                            data: Arc::clone(data),
                            rule: style.fill_rule,
                            inverse,
                        }),
                        (Some(_), _) => walk.fills.push(Fill::Unknown { rect }),
                        (None, _) => {}
                    }
                    if fill.is_some() || edge.is_some() {
                        walk.art.push(Art { index, rect });
                    }
                    walk.push_shape(rect, fill, edge, under);
                }
                DrawCommand::Text {
                    text,
                    rect,
                    style,
                    spans,
                } => {
                    if text.trim().is_empty() {
                        return;
                    }
                    let Some(rect) = placed(*rect) else { return };
                    walk.art.push(Art { index, rect });
                    let spans = spans.as_deref().unwrap_or_default();
                    let mut runs: Vec<Run> = Vec::new();
                    for segment in renderer_core::span_segments(text, spans) {
                        let words = &text[segment.range];
                        if words.trim().is_empty() {
                            continue;
                        }
                        let span = segment.span.map(|(_, span)| span);
                        let style = match span {
                            Some(span) => Cow::Owned(span.over.over(style, Size::ZERO)),
                            None => Cow::Borrowed(&**style),
                        };
                        let color = match Ink::of(&style.color, layer.opacity) {
                            Some(Ink::Solid(color)) => Some(color),
                            Some(Ink::Unknown) => None,
                            None => continue,
                        };
                        let run = Run {
                            text: words.to_owned(),
                            rect,
                            color,
                            size: style.font_size * matrix.scale(),
                            weight: style.font_weight,
                            ground: span.and_then(|span| ground_of(span, layer.opacity)),
                            is_whole: spans.is_empty(),
                            over: walk.fills.len(),
                        };
                        match runs.iter_mut().find(|seen| seen.looks_like(&run)) {
                            Some(seen) => seen.text += words,
                            None => runs.push(run),
                        }
                    }
                    walk.text.extend(runs);
                }
                _ => {}
            }
        });
        walk.fill_bands = Bands::new(walk.fills.iter().map(Fill::rect));
        walk.shape_bands = Bands::new(walk.shapes.iter().map(|shape| shape.rect));
        walk
    }

    fn push_shape(&mut self, rect: Rect, fill: Option<Ink>, edge: Option<Edge>, under: usize) {
        if fill.is_some() || edge.is_some() {
            self.shapes.push(Shape {
                rect,
                fill,
                edge,
                under,
                upto: self.fills.len(),
            });
        }
    }

    /// The part of `rect`, where a reader is told the box `node` stands, that the frame shows. `None` for a box scrolled or clipped out of view, or not drawn at all.
    fn shown(&self, node: NodeId, rect: Rect) -> Option<Rect> {
        self.views.get(&node).and_then(|view| rect.intersect(*view))
    }

    /// Whether something whose color is unknown is painted at (`x`, `y`) under the first `under` fills, rather than nothing at all.
    fn obscured(&self, x: f32, y: f32, under: usize) -> bool {
        self.fills_under(y, under)
            .any(|fill| fill.at(x, y) == Some(Ink::Unknown))
    }

    /// The first `under` fills that may paint on the line at `y`, the last painted first.
    fn fills_under(&self, y: f32, under: usize) -> impl Iterator<Item = &Fill> {
        self.fill_bands
            .at(y)
            .into_iter()
            .rev()
            .filter(move |&i| i < under)
            .map(|i| &self.fills[i])
    }

    /// The color at (`x`, `y`) under the first `under` fills: the nearest opaque fill there, or `background` under everything, with the translucent fills between composited over it. `None` where something whose color is unknown is in the way, or nothing is.
    fn backdrop(&self, x: f32, y: f32, under: usize, background: Option<Color>) -> Option<Color> {
        Self::composited(self.fills_under(y, under), x, y, background)
    }

    /// The color `run` is drawn on at (`x`, `y`), its own ground left out. The frame does not say where in its text a run stands, so what covers only part of the text, as another run's ground or the band of a selection does, is not taken to be behind it.
    fn behind_run(
        &self,
        run: &Run,
        (x, y): (f32, f32),
        background: Option<Color>,
    ) -> Option<Color> {
        let fills = self.fills_under(y, run.over);
        let behind = fills.filter(|fill| run.is_whole || within(run.rect, fill.rect()));
        Self::composited(behind, x, y, background)
    }

    fn composited<'a>(
        fills: impl Iterator<Item = &'a Fill>,
        x: f32,
        y: f32,
        background: Option<Color>,
    ) -> Option<Color> {
        let mut between = Vec::new();
        let mut base = None;
        for fill in fills {
            match fill.at(x, y) {
                None => {}
                Some(Ink::Unknown) => return None,
                Some(Ink::Solid(color)) if color.a >= OPAQUE => {
                    base = Some(color);
                    break;
                }
                Some(Ink::Solid(color)) => between.push(color),
            }
        }
        let base = base.or(background.map(|color| color.with_alpha(1.0)))?;
        Some(
            between
                .into_iter()
                .rev()
                .fold(base, |under, top| top.over(under)),
        )
    }
}

/// The ground `span` draws under its words, on a layer of `opacity`.
fn ground_of(span: &Span, opacity: f32) -> Option<Color> {
    span.fill.map(|fill| fill.with_alpha(fill.a * opacity))
}

fn center(rect: Rect) -> (f32, f32) {
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// Whether `inner` lies inside `outer`, give or take half a pixel.
fn within(inner: Rect, outer: Rect) -> bool {
    inner.x + EPSILON >= outer.x
        && inner.y + EPSILON >= outer.y
        && inner.x + inner.width <= outer.x + outer.width + EPSILON
        && inner.y + inner.height <= outer.y + outer.height + EPSILON
}

fn distance_to_rect(x: f32, y: f32, rect: Rect) -> f32 {
    let dx = (rect.x - x).max(0.0).max(x - (rect.x + rect.width));
    let dy = (rect.y - y).max(0.0).max(y - (rect.y + rect.height));
    dx.hypot(dy)
}

pub(super) fn describe(node: &AccessNode) -> String {
    match node.name.trim() {
        "" => format!("an unnamed {}", node.role.as_str()),
        name => format!("{} {name:?}", node.role.as_str()),
    }
}

#[cfg(all(test, feature = "previews"))]
#[path = "a11y.test.rs"]
mod tests;
