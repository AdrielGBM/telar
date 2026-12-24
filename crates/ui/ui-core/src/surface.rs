//! [`SurfaceScaffold`]: a surface's own chrome — its scrim, its dismissal, and the content it frames.

use std::rc::Rc;
use std::time::Duration;

use geometry_core::{Rect, Transform};
use layout_core::{
    AlignItems, AvailableSpace, JustifyContent, LayoutError, LayoutStyle, NodeId, SizeDimension,
};
use motion_core::{Animated, Easing, tween};
use platform_core::{Event, Key, NamedKey, PointerButton};
use reactive_core::ReadSignal;
use renderer_core::{Color, RectStyle};
use theme_core::use_theme_tokens;
use ui_tree::{Component, EventResult, RenderNode};

use crate::Handler;
use crate::context::{compute_layout, layout_signal, mark_dirty, new_container};
use crate::input_region::{Answering, InputHandle, Placement};
use crate::layout_item::LayoutItem;

/// What a [`SurfaceScaffold`] lays over the content behind its panel: a fill rather than an opacity layer, so the panel above it stays fully opaque.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scrim {
    /// The theme's `overlay`, read each time the scaffold paints, so a theme or mode switch reaches a surface that is already open.
    Theme,
    /// A color of the caller's own.
    Color(Color),
}

impl Scrim {
    /// The fill the scrim paints.
    pub fn color(self) -> Color {
        match self {
            Self::Theme => use_theme_tokens().overlay(),
            Self::Color(color) => color,
        }
    }
}

/// Which side of the viewport a [`SurfaceScaffold`] pins its panel to, and the direction it slides in from.
///
/// [`Center`](ScaffoldPlace::Center) is not an edge: it means the panel is centered on both axes and arrives by fading rather than sliding, which is what a launcher or a command menu wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaffoldPlace {
    /// The panel is pinned to the top edge and slides down from it.
    Top,
    /// The panel is pinned to the bottom edge and slides up from it.
    Bottom,
    /// The panel is pinned to the left edge and slides in from it.
    Left,
    /// The panel is pinned to the right edge and slides in from it.
    Right,
    /// The panel is centered on both axes and fades in.
    Center,
}

/// How far a surface slides in from its edge.
const SLIDE_DISTANCE: f32 = 24.0;

#[derive(Clone, Copy)]
pub(crate) enum EnterMotion {
    Slide(ScaffoldPlace),
    Fade,
}

/// The transform matrix and opacity for an enter animation at `progress` (0 = just opened, 1 = settled). A slide starts `SLIDE_DISTANCE` off its edge and eases to rest; both forms fade in.
pub(crate) fn enter_transform(motion: EnterMotion, progress: f32) -> (Transform, f32) {
    let p = progress.clamp(0.0, 1.0);
    let opacity = p;
    match motion {
        EnterMotion::Fade => (Transform::IDENTITY, opacity),
        EnterMotion::Slide(anchor) => (slide_matrix(anchor, SLIDE_DISTANCE * (1.0 - p)), opacity),
    }
}

/// A translation `distance` px off `edge`, toward the outside of the viewport.
pub(crate) fn slide_matrix(edge: ScaffoldPlace, distance: f32) -> Transform {
    let (dx, dy) = match edge {
        ScaffoldPlace::Top => (0.0, -distance),
        ScaffoldPlace::Bottom => (0.0, distance),
        ScaffoldPlace::Left => (-distance, 0.0),
        ScaffoldPlace::Right => (distance, 0.0),
        ScaffoldPlace::Center => (0.0, 0.0),
    };
    Transform::translate(dx, dy)
}

pub(crate) fn apply_enter(node: RenderNode, matrix: Transform, opacity: f32) -> RenderNode {
    let faded = if opacity < 1.0 {
        RenderNode::layer(opacity, [node])
    } else {
        node
    };
    if matrix == Transform::IDENTITY {
        faded
    } else {
        RenderNode::transform_with(matrix, [faded])
    }
}

/// The one progress value a surface's arrival and departure share: 0 is off its edge and transparent, 1 is settled. Opening runs it to 1; [`leave`](Self::leave) runs it back to 0, so the exit is the entrance reversed rather than a second animation that has to be kept in step with the first.
///
/// A backend that can hold a closing surface on screen for [`duration`](Self::duration) is what makes the exit half visible; one that cannot simply never calls `leave`, and the surface disappears as it always did.
#[derive(Clone)]
pub struct SurfaceTransition {
    progress: Animated<f32>,
    duration: Duration,
}

impl SurfaceTransition {
    /// A transition already on its way in. Constructed away from its goal and retargeted at once, never *at* it: an `Animated` born settled registers with no ticker, so nothing would schedule the frames that carry it in.
    pub fn enter() -> Self {
        let duration = reactive_core::untrack(|| use_theme_tokens().motion_medium());
        let progress = Animated::new(0.0, tween(duration, Easing::EaseOut));
        progress.retarget(1.0);
        Self { progress, duration }
    }

    /// Sends the surface back the way it came. The caller is responsible for keeping it on screen for [`duration`](Self::duration) — otherwise this animates a surface that has already been torn down.
    pub fn leave(&self) {
        self.progress.retarget(0.0);
    }

    /// How long either half takes, and therefore how long a closing surface has to stay mapped.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    pub(crate) fn get(&self) -> f32 {
        self.progress.get()
    }
}

/// A full-viewport scaffold that positions a panel against a screen edge, optionally dims the area behind it, and dismisses on a press outside the panel. It is the reusable body of a drawer/modal: a shell mounts it as the root of a full-screen layer-shell surface, and a windowed app can mount it in-tree in an overlay — both get the same positioning and dismiss behavior.
///
/// Like other full-surface roots it (re)computes its own layout on `WindowResized`; the runner synthesizes an initial one on resume, so the scaffold is laid out before its first frame.
pub struct SurfaceScaffold {
    root: NodeId,
    panel_rect: Option<ReadSignal<Rect>>,
    root_rect: Option<ReadSignal<Rect>>,
    content: Box<dyn LayoutItem>,
    scrim: Option<Scrim>,
    dismiss: Option<Handler>,
    edge: ScaffoldPlace,
    transition: Option<SurfaceTransition>,
    input: InputHandle,
}

impl SurfaceScaffold {
    /// `margin` is `(top, right, bottom, left)` and becomes padding on all four sides, so the panel floats off every viewport edge rather than only the one it is pinned to. `scrim` paints behind the panel when set (see [`Scrim`]); `dismiss` fires on a press outside it, and `None` means outside presses fall through.
    pub fn new(
        edge: ScaffoldPlace,
        align: AlignItems,
        margin: (i32, i32, i32, i32),
        scrim: Option<Scrim>,
        dismiss: Option<Handler>,
        content: Box<dyn LayoutItem>,
    ) -> Result<Self, LayoutError> {
        let panel_node = content.layout_node();
        let (mt, mr, mb, ml) = margin;
        let base = LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0))
            .padding_top(mt as f32)
            .padding_right(mr as f32)
            .padding_bottom(mb as f32)
            .padding_left(ml as f32);
        let style = match edge {
            ScaffoldPlace::Top => base
                .flex_column()
                .justify_content(JustifyContent::START)
                .align_items(align),
            ScaffoldPlace::Bottom => base
                .flex_column()
                .justify_content(JustifyContent::END)
                .align_items(align),
            ScaffoldPlace::Left => base
                .flex_row()
                .justify_content(JustifyContent::START)
                .align_items(align),
            ScaffoldPlace::Right => base
                .flex_row()
                .justify_content(JustifyContent::END)
                .align_items(align),
            ScaffoldPlace::Center => base
                .flex_column()
                .justify_content(JustifyContent::CENTER)
                .align_items(AlignItems::CENTER),
        };
        let root = new_container(style, &[panel_node])?;
        let panel_rect = layout_signal(panel_node);
        let root_rect = layout_signal(root);
        let mut input = InputHandle::new();
        if let (Some(_), Some(rect)) = (&dismiss, root_rect) {
            input.answer(root, rect, Answering::Watches);
        }
        Ok(Self {
            root,
            panel_rect,
            root_rect,
            content,
            scrim,
            dismiss,
            edge,
            transition: None,
            input,
        })
    }

    /// Plays the standard enter animation when the surface is shown.
    pub fn animate_in(self) -> Self {
        self.animate(SurfaceTransition::enter())
    }

    /// Drives the scaffold from a transition the *caller* owns, so it can also send the surface back out — see [`SurfaceTransition::leave`].
    pub fn animate(mut self, transition: SurfaceTransition) -> Self {
        let (edge, moving) = (self.edge, transition.clone());
        self.input.place(
            self.content.layout_node(),
            Placement::Transform(Rc::new(move || {
                Some(enter_transform(EnterMotion::Slide(edge), moving.get()).0)
                    .filter(|matrix| *matrix != Transform::IDENTITY)
            })),
        );
        self.transition = Some(transition);
        self
    }

    fn panel_matrix(&self) -> Transform {
        self.transition
            .as_ref()
            .map_or(Transform::IDENTITY, |transition| {
                enter_transform(EnterMotion::Slide(self.edge), transition.get()).0
            })
    }
}

impl LayoutItem for SurfaceScaffold {
    fn layout_node(&self) -> NodeId {
        self.root
    }
}

impl Component for SurfaceScaffold {
    fn view(&self) -> RenderNode {
        let content = self.content.view();
        let (matrix, opacity) = match &self.transition {
            Some(transition) => enter_transform(EnterMotion::Slide(self.edge), transition.get()),
            None => (Transform::IDENTITY, 1.0),
        };
        let panel = apply_enter(content, matrix, opacity);
        match (self.scrim, self.root_rect.as_ref()) {
            (Some(scrim), Some(rect)) => {
                let scrim = apply_enter(
                    RenderNode::rect(rect.get(), RectStyle::filled(scrim.color(), 0.0)),
                    Transform::IDENTITY,
                    opacity,
                );
                RenderNode::group([scrim, panel])
            }
            _ => panel,
        }
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let matrix = self.panel_matrix();
        let moved = (matrix != Transform::IDENTITY)
            .then(|| crate::pointer::transform_pointer(event, matrix))
            .flatten();
        let event = moved.as_ref().unwrap_or(event);
        match event {
            Event::WindowResized { width, height } => {
                mark_dirty(self.root).ok();
                compute_layout(
                    self.root,
                    AvailableSpace::Definite(*width as f32),
                    AvailableSpace::Definite(*height as f32),
                )
                .ok();
                EventResult::Handled
            }
            Event::PointerPressed {
                x,
                y,
                button: PointerButton::Primary,
                ..
            } => {
                let inside = self
                    .panel_rect
                    .as_ref()
                    .map(|r| r.get().contains(*x as f32, *y as f32))
                    .unwrap_or(false);
                match (inside, &self.dismiss) {
                    (false, Some(dismiss)) => {
                        dismiss.run();
                        EventResult::Handled
                    }
                    _ => self.content.on_event(event),
                }
            }
            // Escape is the keyboard's press-outside, so a surface answering one answers the other. The content gets first refusal, so a focused field hands the keyboard back on the first press and the surface closes on the second.
            Event::KeyPressed {
                key: Key::Named(NamedKey::Escape),
                ..
            } => match (self.content.on_event(event), &self.dismiss) {
                (EventResult::Ignored, Some(dismiss)) => {
                    dismiss.run();
                    EventResult::Handled
                }
                (result, _) => result,
            },
            _ => self.content.on_event(event),
        }
    }

    fn debug_name(&self) -> &'static str {
        "SurfaceScaffold"
    }
}

#[cfg(test)]
#[path = "surface.test.rs"]
mod tests;
