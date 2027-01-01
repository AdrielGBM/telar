//! [`Joined`]: controls laid edge to edge as one shape by the box that holds them ([`StyledContainer::joins`](crate::StyledContainer::joins)), which squares the corners of each one's principal surface ([`StyledContainer::principal_surface`](crate::StyledContainer::principal_surface)) where it meets a neighbor and overlaps their frames, with no control knowing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use geometry_core::BorderRadius;
use layout_core::NodeId;
use layout_reactive::{use_children, use_display_none, use_parent};
use platform_core::{Axis, Toggled};
use reactive_core::{Memo, RwSignal, effect, memo};
use renderer_core::RectStyle;
use services_core::{AsMembership, Provided};

use crate::border::logical_border_radius;
use crate::focus::{self, FocusId};
use crate::focus_ring::FocusRing;
use crate::input_region::least_target;

/// The way a box that joins the controls it holds lays them, edge to edge: what the box takes with [`StyledContainer::joins`](crate::StyledContainer::joins), and what the boxes it holds may read as a membership (`children … member_of:joined`), as a rule written among them runs across the way they do.
///
/// Each control the box holds is joined by its principal surface, the box it marks with [`StyledContainer::principal_surface`](crate::StyledContainer::principal_surface) (`surface:` in a view), wherever that stands inside it, so text drawn like a control is a box marked so. On each side a control meets a neighbor both corners are square, and the two frames there overlap by the narrower one's width, so one line stands between them; the control hovered, holding focus, under a cursor or turned on is drawn over its neighbors, so its whole frame and its focus ring show. Beside what a neighbor may cover each control keeps [`least_target`] of its own, growing where it is smaller. A control at either end keeps the corners of that end, a hidden one gives its place up, and a joined box inside another takes the outer box's joined sides too. In a horizontal box the start side follows the writing direction, so in right-to-left text it is the right one; in a vertical box it is the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joined {
    axis: Axis,
}

impl Provided for Joined {
    type Kind = AsMembership;
}

impl Joined {
    /// Controls joined along `axis`: side by side from the inline start, or one under the other.
    pub fn new(axis: Axis) -> Self {
        Self { axis }
    }

    /// The way the controls run.
    pub fn axis(self) -> Axis {
        self.axis
    }
}

reactive_core::surface_local! {
    slot JOINED: Registry = Registry::default();
    access with_registry, with_registry_ref;
    context JoinedBoxesContext;
}

#[derive(Default)]
struct Registry {
    groups: HashMap<NodeId, Group>,
    surfaces: HashMap<NodeId, Surface>,
    next_token: u64,
}

impl Registry {
    fn token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }
}

/// Node ids are recycled by a fresh layout runtime, so what was registered under one must go with the tree it named.
pub(crate) fn reset() {
    with_registry(|registry| {
        registry.groups.clear();
        registry.surfaces.clear();
    });
}

#[derive(Clone)]
struct Group {
    token: u64,
    axis: Axis,
    members: Memo<Vec<Member>>,
}

/// One box a joined box holds and draws now, with the principal surfaces it is joined by.
#[derive(Clone, PartialEq)]
struct Member {
    child: NodeId,
    surfaces: Vec<NodeId>,
}

#[derive(Clone)]
struct Surface {
    token: u64,
    frame: Rc<dyn Fn() -> [f32; 4]>,
    raised: Rc<dyn Fn() -> bool>,
}

/// What a box registered with this module, which its drop withdraws.
#[derive(Clone, Copy)]
pub(crate) enum Registration {
    Group(NodeId, u64),
    Surface(NodeId, u64),
}

impl Registration {
    pub(crate) fn withdraw(self) {
        with_registry(|registry| match self {
            Registration::Group(node, token) => {
                if registry.groups.get(&node).is_some_and(|g| g.token == token) {
                    registry.groups.remove(&node);
                }
            }
            Registration::Surface(node, token) => {
                if registry
                    .surfaces
                    .get(&node)
                    .is_some_and(|s| s.token == token)
                {
                    registry.surfaces.remove(&node);
                }
            }
        });
    }
}

/// What a principal surface says of itself that the box holding it reads: its focus id and the cursor it draws, which the box may be told before or after it is marked.
#[derive(Default)]
pub(crate) struct SurfaceProbe {
    id: Cell<Option<FocusId>>,
    cursor: RefCell<Option<Rc<dyn Fn() -> Option<FocusRing>>>>,
}

impl SurfaceProbe {
    pub(crate) fn set_id(&self, id: Option<FocusId>) {
        self.id.set(id);
    }

    pub(crate) fn set_cursor(&self, cursor: Option<Rc<dyn Fn() -> Option<FocusRing>>>) {
        *self.cursor.borrow_mut() = cursor;
    }

    fn turned_on(&self) -> bool {
        self.id
            .get()
            .and_then(focus::toggled_state)
            .is_some_and(|toggle| toggle == Toggled::On)
    }

    fn under_cursor(&self) -> bool {
        self.cursor
            .borrow()
            .as_ref()
            .is_some_and(|ring| ring().is_some())
    }
}

fn group_at(node: NodeId) -> Option<Group> {
    with_registry_ref(|registry| registry.groups.get(&node).cloned())
}

fn is_surface(node: NodeId) -> bool {
    with_registry_ref(|registry| registry.surfaces.contains_key(&node))
}

fn surface_at(node: NodeId) -> Option<Surface> {
    with_registry_ref(|registry| registry.surfaces.get(&node).cloned())
}

/// The outermost principal surfaces at or below `node` that are drawn, read reactively.
fn surfaces_within(node: NodeId) -> Vec<NodeId> {
    if is_surface(node) {
        return vec![node];
    }
    use_children(node)
        .into_iter()
        .filter(|&child| !use_display_none(child))
        .flat_map(surfaces_within)
        .collect()
}

/// The narrower of a surface's two frames on the sides it meets its neighbors along `axis`.
fn frame_along(widths: [f32; 4], axis: Axis) -> f32 {
    let [top, right, bottom, left] = widths;
    match axis {
        Axis::Horizontal => right.min(left),
        Axis::Vertical => top.min(bottom),
    }
}

impl Group {
    /// Whether a member is drawn before `child` and whether one is drawn after it, `None` while `child` is not drawn in the group.
    fn sides(&self, child: NodeId) -> Option<(bool, bool)> {
        let members = self.members.get();
        let at = members.iter().position(|member| member.child == child)?;
        Some((at > 0, at + 1 < members.len()))
    }
}

/// The frame a member joins its neighbors along `axis` by: the narrowest of its surfaces', none for a member with no surface, such as a rule.
fn frame_of(member: &Member, axis: Axis) -> f32 {
    member
        .surfaces
        .iter()
        .filter_map(|&node| Some((node, surface_at(node)?)))
        .map(|(node, surface)| laid_frame(node, frame_along((surface.frame)(), axis), axis))
        .reduce(f32::min)
        .unwrap_or(0.0)
}

/// The room layout keeps along `axis` for a frame of `node` drawn `width` thick: a whole step of the surface it is drawn on, and none above or below a box it is framed only at the sides of.
fn laid_frame(node: NodeId, width: f32, axis: Axis) -> f32 {
    let grid = crate::layout_grid();
    match axis {
        Axis::Horizontal => grid.snap_size_x(width),
        Axis::Vertical => match crate::context::frames_rows(node) {
            (true, true) => grid.snap_size_y(width),
            _ => 0.0,
        },
    }
}

fn raised(member: &Member) -> bool {
    member
        .surfaces
        .iter()
        .filter_map(|&node| surface_at(node))
        .any(|surface| (surface.raised)())
}

/// Which sides of a box the joined boxes around it join.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Joins {
    inline_start: bool,
    inline_end: bool,
    block_start: bool,
    block_end: bool,
}

impl Joins {
    fn add(&mut self, axis: Axis, (start, end): (bool, bool)) {
        match axis {
            Axis::Horizontal => {
                self.inline_start |= start;
                self.inline_end |= end;
            }
            Axis::Vertical => {
                self.block_start |= start;
                self.block_end |= end;
            }
        }
    }

    pub(crate) fn any(self) -> bool {
        self.inline_start || self.inline_end || self.block_start || self.block_end
    }

    /// `style` with both corners square on every joined side.
    pub(crate) fn shape(self, mut style: RectStyle) -> RectStyle {
        if !self.any() {
            return style;
        }
        let BorderRadius {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        } = style.radius;
        let square = |joined: bool| joined.then_some(0.0);
        let mut radius = logical_border_radius(
            top_left,
            top_right,
            bottom_right,
            bottom_left,
            square(self.inline_start),
            square(self.inline_end),
        );
        if self.block_start {
            (radius.top_left, radius.top_right) = (0.0, 0.0);
        }
        if self.block_end {
            (radius.bottom_left, radius.bottom_right) = (0.0, 0.0);
        }
        style.radius = radius;
        style
    }
}

/// The sides of `node` the joined boxes around it join, read reactively.
///
/// Only a principal surface is joined, by the nearest joined box it stands inside through boxes that are no principal surface themselves, so a control inside another control's surface is never joined. A joined box held by another takes the outer one's joined sides too.
pub(crate) fn joins_of(node: NodeId) -> Joins {
    let mut joins = Joins::default();
    if with_registry_ref(|registry| registry.groups.is_empty()) || !is_surface(node) {
        return joins;
    }
    let mut child = node;
    while let Some(parent) = use_parent(child) {
        match group_at(parent) {
            Some(group) => {
                if let Some(sides) = group.sides(child) {
                    joins.add(group.axis, sides);
                }
            }
            None if is_surface(parent) => break,
            None => {}
        }
        child = parent;
    }
    joins
}

/// Whether `node`, a joined principal surface, is to be drawn over its neighbors now.
pub(crate) fn is_raised(node: NodeId) -> bool {
    surface_at(node).is_some_and(|surface| (surface.raised)())
}

/// What the joined box `node` holds that is drawn over the rest now, read reactively: `None` for a box that joins nothing.
pub(crate) fn raised_children(node: NodeId) -> Option<Vec<NodeId>> {
    let group = group_at(node)?;
    Some(
        group
            .members
            .get()
            .iter()
            .filter(|member| raised(member))
            .map(|member| member.child)
            .collect(),
    )
}

/// Makes `node` a box that joins what it holds along `joined`'s axis, keeping the frames of its neighbors overlapped, and each control long enough to [point at](MIN_TARGET) beside what a neighbor drawn over it covers, as they come, go and change, for as long as the owner it is made under lives.
pub(crate) fn register_group(node: NodeId, joined: Joined) -> Registration {
    let members = memo(move || {
        use_children(node)
            .into_iter()
            .filter(|&child| !use_display_none(child))
            .map(|child| Member {
                child,
                surfaces: surfaces_within(child),
            })
            .collect::<Vec<_>>()
    });
    let token = with_registry(|registry| {
        let token = registry.token();
        registry.groups.insert(
            node,
            Group {
                token,
                axis: joined.axis,
                members,
            },
        );
        token
    });
    effect(move || {
        let members = members.get();
        let frames: Vec<f32> = members
            .iter()
            .map(|member| frame_of(member, joined.axis))
            .collect();
        let is_row = joined.axis == Axis::Horizontal;
        let least = least_target(crate::layout_grid());
        let least = match is_row {
            true => least.width,
            false => least.height,
        };
        let overlap = |before: Option<usize>| {
            before
                .and_then(|before| Some(frames[before].min(*frames.get(before + 1)?)))
                .unwrap_or(0.0)
        };
        for (at, member) in members.iter().enumerate() {
            let (leading, trailing) = (overlap(at.checked_sub(1)), overlap(Some(at)));
            crate::context::set_leading_margin(member.child, -leading);
            if !member.surfaces.is_empty() {
                crate::context::set_least_extent(member.child, is_row, least + leading + trailing);
            }
        }
    });
    Registration::Group(node, token)
}

/// Makes `node` a principal surface, whose frame `frame` reads in its resting paint and which `raised` says is drawn over its neighbors now.
pub(crate) fn register_surface(
    node: NodeId,
    frame: impl Fn() -> [f32; 4] + 'static,
    raised: impl Fn() -> bool + 'static,
) -> Registration {
    let token = with_registry(|registry| {
        let token = registry.token();
        registry.surfaces.insert(
            node,
            Surface {
                token,
                frame: Rc::new(frame),
                raised: Rc::new(raised),
            },
        );
        token
    });
    Registration::Surface(node, token)
}

/// Whether the principal surface `node` is drawn over its neighbors now: while `hovered` reads true, while it holds focus, and while what `probe` knows of it says it is turned on or under a cursor.
pub(crate) fn raised_by(
    node: NodeId,
    hovered: RwSignal<bool>,
    probe: Rc<SurfaceProbe>,
) -> impl Fn() -> bool + 'static {
    move || {
        hovered.get()
            || focus::holds_focus_within(node)
            || probe.turned_on()
            || probe.under_cursor()
    }
}

#[cfg(test)]
#[path = "joined.test.rs"]
mod tests;
