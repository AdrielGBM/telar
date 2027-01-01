//! [`SurfaceCanvas`]: a tree with a [`Surface`] of its own, driven by whatever holds it rather than by a runner.
//!
//! Its overlays, dismiss stack, focus, size, safe area and breakpoints are its own, and so are the writing direction, locale, theme mode, high contrast, attention and connection wherever it is given one, so it can sit inside another tree — as a [`NestedCanvas`] a [`SurfaceFrame`](crate::SurfaceFrame) shows — or inside an application's texture, or stand as a window-sized layer over an app, without either side reaching into the other.

use std::cell::{Cell, Ref};
use std::ops::Deref;
use std::rc::Rc;

use geometry_core::{Insets, Rect, Size, Transform};
use i18n_core::{Direction, LocaleTag};
use layout_core::{AvailableSpace, LayoutError, LayoutStyle, NodeId, SizeDimension};
use lifecycle_core::{AppAttention, Connection};
use platform_core::{
    AccessNode, ConsumedKeys, Event, FocusBoundary, ImeTarget, SurfaceConventions, UriSchemes,
    WindowCommand,
};
use reactive_core::{RwSignal, in_surface_world, root_scope, signal, untrack};
use renderer_core::{BorderRadius, DrawCommand};
use ui_tree::{Component, ComponentList, EventResult, RenderNode, SegmentNodeInfo};

use crate::context::{compute_layout, mark_dirty, new_container};
use crate::focus_mode::FocusMode;
use crate::layout_item::LayoutItem;
use crate::surface_context::Surface;
use crate::surface_links::LinkFollowing;

/// A tree with a surface of its own. See the module documentation.
///
/// Everything it does happens with its surface entered, so the tree reads its own size, overlays and focus whichever surface the caller had active.
pub struct SurfaceCanvas {
    tree: ComponentList,
    root: NodeId,
    focus: FocusMode,
    size: RwSignal<Size>,
    safe_area: RwSignal<Insets>,
    scale: RwSignal<f32>,
    placement: Cell<Transform>,
    // Declared last so it drops last: the tree and its content release their state while this surface's worlds still exist.
    surface: Rc<Surface>,
}

/// The environment a [`SurfaceCanvas`] is built in: each value it names is the surface's own, as the canvas's setters give it, and each `None` follows the thread's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceEnv {
    /// A mode the application registered.
    pub mode: Option<theme_core::ModeId>,
    /// The locale the surface is localized in.
    pub locale: Option<LocaleTag>,
    /// The writing direction the surface lays out in.
    pub direction: Option<Direction>,
    /// `Some(true)` for more contrast, `Some(false)` for the regular palette, whatever the application and the system say.
    pub high_contrast: Option<bool>,
    /// Whether anybody is looking at the surface, whoever looks at the application.
    pub attention: Option<AppAttention>,
    /// Whether the surface has a network, whatever the system has.
    pub connection: Option<Connection>,
    /// How far in from each edge the system keeps the surface for itself, as a device's notch and home indicator do. Zero keeps nothing.
    pub safe_area: Insets,
    /// What the platform the canvas is shown on says about its surface: the grid it lays out on, the keyboard its shortcuts are matched for, its wheel and what Tab past an end of a standalone canvas's focus order does. A [`NestedCanvas`] always releases focus past either end, whatever its conventions say.
    pub conventions: SurfaceConventions,
    /// The schemes an external link on the canvas goes to: the defaults alone unless named, so a canvas showing the app's own tree is handed [`surface_uri_schemes`](crate::surface_uri_schemes) of the surface it is drawn in.
    pub uri_schemes: UriSchemes,
    /// Where a link followed on the canvas goes: out of it, as an app's links go, unless named. A canvas that shows something on its own, as a preview's does, names [`LinkFollowing::Caught`] so nothing followed there leaves it; a canvas never takes this from the surface it is drawn in.
    pub links: LinkFollowing,
}

impl SurfaceEnv {
    fn around() -> Self {
        Self {
            conventions: crate::surface_conventions(),
            ..Self::default()
        }
    }

    fn apply(&self) {
        crate::set_surface_conventions(self.conventions);
        crate::set_surface_uri_schemes(self.uri_schemes.clone());
        crate::surface_links::set_surface_links(self.links.clone());
        theme_core::set_surface_mode(self.mode.as_ref());
        i18n_core::set_surface_locale(self.locale.as_ref());
        layout_reactive::set_surface_direction(self.direction);
        preferences_core::set_surface_high_contrast(self.high_contrast);
        lifecycle_core::set_surface_app_attention(self.attention);
        lifecycle_core::set_surface_connection(self.connection);
    }
}

/// The content plus the box it fills, so "this surface is 390×844" holds whatever the content's own style says: a percent-sized parent turns the surface size into a definite box the content stretches into, as a window root does for a windowed tree.
struct SurfaceRoot {
    content: Box<dyn LayoutItem>,
}

impl Component for SurfaceRoot {
    fn view(&self) -> RenderNode {
        self.content.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.content.on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        "SurfaceRoot"
    }
}

/// A tree with what is drawn over a selection a finger made on its surface.
struct UnderHandles<C>(C);

impl<C: Component> Component for UnderHandles<C> {
    fn view(&self) -> RenderNode {
        RenderNode::group([self.0.view(), crate::selection_handles::drawn()])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.0.on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        self.0.debug_name()
    }
}

impl SurfaceCanvas {
    /// Builds `build`'s content on a new surface of `size` logical units, filling it. The canvas holds a keyboard of its own, as a window's does: Tab with nothing focused moves to the first focusable, or Shift+Tab to the last, unless the tree takes the key itself, and Tab past the last focusable follows the [`FocusBoundary`](platform_core::FocusBoundary) of its conventions. For a canvas drawn inside another tree's focus order, build a [`NestedCanvas`] instead.
    ///
    /// `build` runs with the surface entered and under a root scope of its own, so what it creates lives exactly as long as this canvas and reads no context from the scope it was called in. Nothing is laid out until [`resize`](Self::resize) or [`lay_out`](Self::lay_out).
    ///
    /// In every canvas a primary press that reaches the tree on nothing focusable clears focus, so a field clicked away from does not keep the caret.
    pub fn new(
        size: Size,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::new_in(size, &SurfaceEnv::default(), build)
    }

    /// [`new`](Self::new) on a surface already in `env`: what `build` reads of the mode, locale, direction, high contrast and safe area — once, or reactively — is `env`'s from the first build on. Setting them afterwards re-runs only the reactive readers, so a canvas shown in an environment of its own is built in it.
    pub fn new_in(
        size: Size,
        env: &SurfaceEnv,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::built(size, env, FocusMode::Standalone, filled(build))
    }

    /// [`new`](Self::new) for content that is a root already: `build` returns the component the tree mounts and the layout node sized to the surface.
    pub fn with_root<C: Component + 'static>(
        size: Size,
        build: impl FnOnce() -> Result<(C, NodeId), LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::with_root_in(size, &SurfaceEnv::default(), build)
    }

    /// [`with_root`](Self::with_root) on a surface already in `env`, as [`new_in`](Self::new_in) is.
    pub fn with_root_in<C: Component + 'static>(
        size: Size,
        env: &SurfaceEnv,
        build: impl FnOnce() -> Result<(C, NodeId), LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::built(size, env, FocusMode::Standalone, build)
    }

    fn built<C: Component + 'static>(
        size: Size,
        env: &SurfaceEnv,
        focus: FocusMode,
        build: impl FnOnce() -> Result<(C, NodeId), LayoutError>,
    ) -> Result<Self, LayoutError> {
        // Its frame is drawn by the renderer of the surface it is built in, so its text is measured the way that renderer draws it; one drawn by a renderer of its own opens that renderer's in `build`.
        let measurer = crate::text_metrics::surface_text_metrics();
        let surface = Surface::new();
        let (tree, root, signals) = surface.with_entered(|| {
            if let Some(measurer) = measurer {
                crate::text_metrics::init_surface_text_metrics(measurer);
            }
            let signals =
                in_surface_world(|| (signal(size), signal(env.safe_area), signal(1.0f32)));
            crate::set_surface_size(size);
            crate::set_safe_area_insets(env.safe_area);
            env.apply();
            if focus == FocusMode::Nested {
                crate::focus::set_boundary(FocusBoundary::Release);
            }
            let _scope = root_scope();
            reactive_core::batch(|| {
                let (component, root) = build()?;
                Ok::<_, LayoutError>((ComponentList::new(UnderHandles(component)), root, signals))
            })
        })?;
        let (size, safe_area, scale) = signals;
        Ok(Self {
            tree,
            root,
            focus,
            size,
            safe_area,
            scale,
            placement: Cell::new(Transform::IDENTITY),
            surface,
        })
    }

    /// The surface the tree lives on.
    pub fn surface(&self) -> &Rc<Surface> {
        &self.surface
    }

    /// Runs `f` with this canvas's world — its layout tree, overlays, focus — active: what building a widget for this tree, reading one of its rects or opening one of its overlays from outside has to happen inside.
    pub fn with_entered<R>(&self, f: impl FnOnce() -> R) -> R {
        self.surface.with_entered(f)
    }

    /// The surface's logical size. Reactive.
    pub fn size(&self) -> Size {
        self.size.get()
    }

    /// Lays the tree out at `size` logical units, its overlays and fixed layers with it, which every `use_surface_size` inside then reads, and tells the content its box changed with the [`Event::WindowResized`] a windowed tree hears.
    pub fn resize(&self, size: Size) {
        self.lay_out(size);
        // Content that lays itself out on resize — a scroll viewport, a shell that repositions its panels — learns its new box the way a windowed tree does, because that is the idiom it was written to.
        let resized = Event::WindowResized {
            width: size.width.round().max(0.0) as u32,
            height: size.height.round().max(0.0) as u32,
        };
        untrack(|| self.dispatch_tree(&resized));
    }

    /// [`resize`](Self::resize) without telling the content: for a driver whose content learns its box some other way.
    pub fn lay_out(&self, size: Size) {
        if self.size.peek() != size {
            self.size.set(size);
        }
        self.laying_out(|| {
            crate::set_surface_size(size);
            let _ = mark_dirty(self.root);
            let _ = compute_layout(
                self.root,
                AvailableSpace::Definite(size.width),
                AvailableSpace::Definite(size.height),
            );
            crate::relayout_if_dirty();
        })
    }

    /// Lays out again what the tree's own reactive changes dirtied since the last pass, at the size it has — the per-frame step a runner takes for a windowed tree.
    pub fn relayout_if_dirty(&self) {
        self.laying_out(|| {
            crate::relayout_if_dirty();
        })
    }

    /// Runs a layout pass of the surface for whoever drives it, who follows nothing the content reads on the way: an effect sizing the canvas would size it again as that content scrolls.
    fn laying_out(&self, pass: impl FnOnce()) {
        untrack(|| self.with_entered(pass))
    }

    /// How far in from each edge the system keeps the surface for itself, as `use_safe_area_insets` reads it inside. Reactive.
    pub fn safe_area(&self) -> Insets {
        self.safe_area.get()
    }

    /// Sets how far in from each edge the system keeps the surface for itself; reactive.
    pub fn set_safe_area(&self, insets: Insets) {
        if self.safe_area.peek() != insets {
            self.safe_area.set(insets);
        }
        self.with_entered(|| {
            crate::set_safe_area_insets(insets);
        })
    }

    /// The writing direction the surface lays out in, where it has one of its own; `None` where it follows [`set_direction`](crate::set_direction). Reactive.
    pub fn direction(&self) -> Option<Direction> {
        self.with_entered(layout_reactive::use_surface_direction)
    }

    /// Lays the surface out in `direction` whatever the thread's is, or with `None` in the thread's again. Only this surface lays out anew, on its next pass.
    pub fn set_direction(&self, direction: Option<Direction>) {
        self.with_entered(|| {
            layout_reactive::set_surface_direction(direction);
        })
    }

    /// The locale the surface's text is translated into, where it has one of its own; `None` where it follows [`set_locale`](i18n_core::set_locale). Reactive.
    pub fn locale(&self) -> Option<LocaleTag> {
        self.with_entered(i18n_core::use_surface_locale)
    }

    /// Translates the surface's text into `locale` whatever the thread's is, or with `None` into the thread's again. Re-renders only the text inside that reads it.
    pub fn set_locale(&self, locale: Option<&LocaleTag>) {
        self.with_entered(|| {
            i18n_core::set_surface_locale(locale);
        })
    }

    /// The theme mode the surface is shown in, where it has one of its own; `None` where it follows [`set_mode`](theme_core::set_mode). Reactive.
    pub fn mode(&self) -> Option<theme_core::ModeId> {
        self.with_entered(theme_core::use_surface_mode)
    }

    /// Shows the surface in mode `id` whatever the thread's is, or with `None` in the thread's again. Its mode-following tokens resolve as that mode, and where the mode was registered with [`register_mode_theme`](theme_core::register_mode_theme), whatever inside has no theme provided resolves that theme. Re-runs only the readers inside; the application's theme stays installed as it is.
    pub fn set_mode(&self, id: Option<&theme_core::ModeId>) {
        self.with_entered(|| {
            theme_core::set_surface_mode(id);
        })
    }

    /// Whether the surface is shown with more contrast, where it makes that choice itself; `None` where it follows [`set_high_contrast_override`](preferences_core::set_high_contrast_override) and the system. Reactive.
    pub fn high_contrast(&self) -> Option<bool> {
        self.with_entered(preferences_core::use_surface_high_contrast)
    }

    /// Shows the surface with more contrast (`Some(true)`) or without (`Some(false)`) whatever the application and the system say, or with `None` as they say again. Re-runs only the readers of `use_high_contrast` inside.
    pub fn set_high_contrast(&self, high: Option<bool>) {
        self.with_entered(|| {
            preferences_core::set_surface_high_contrast(high);
        })
    }

    /// Shows the surface as an application in `attention`, whoever looks at the one it is drawn in, or with `None` as that one again. Going back to [`AppAttention::Focused`] is a return, as an application's is.
    pub fn set_app_attention(&self, attention: Option<AppAttention>) {
        self.with_entered(|| {
            lifecycle_core::set_surface_app_attention(attention);
        })
    }

    /// Gives the surface a `connection` of its own whatever the system says, or with `None` the application's again: a canvas offline beside a window that is not.
    pub fn set_connection(&self, connection: Option<Connection>) {
        self.with_entered(|| {
            lifecycle_core::set_surface_connection(connection);
        })
    }

    /// How many units of the tree around it one logical unit of this surface covers when a [`SurfaceFrame`](crate::SurfaceFrame) draws it: a zoom, independent of the surface's own size. Reactive.
    pub fn scale(&self) -> f32 {
        self.scale.get()
    }

    /// Sets the ratio of device pixels to logical pixels; a value below the smallest positive float is raised to it.
    pub fn set_scale(&self, scale: f32) {
        let scale = scale.max(f32::MIN_POSITIVE);
        if self.scale.peek() != scale {
            self.scale.set(scale);
        }
    }

    pub(crate) fn scale_now(&self) -> f32 {
        self.scale.peek()
    }

    pub(crate) fn size_now(&self) -> Size {
        self.size.peek()
    }

    /// Where the surface is shown: maps a point in its logical space to a point in the space its events arrive in.
    pub fn placement(&self) -> Transform {
        self.placement.get()
    }

    /// Sets [`placement`](Self::placement). Whoever draws the surface knows this and nobody else does: without it, pointers arrive in the outer space and hit-testing drifts from the picture by exactly the offset and zoom it is shown at.
    pub fn set_placement(&self, placement: Transform) {
        self.placement.set(placement);
    }

    /// Routes an event that arrived in the outer space: pointers are mapped back through the [`placement`](Self::placement), the surface's overlays see it first, and the tree only if none of them took it — but for a hover, the pointer's or a drag's, which reaches the tree [`covered`](crate::covered).
    pub fn dispatch(&self, event: &Event) -> EventResult {
        let mapped = crate::transform_pointer(event, self.placement.get());
        self.dispatch_own(mapped.as_ref().unwrap_or(event))
    }

    /// [`dispatch`](Self::dispatch) for an event already in the surface's own coordinates, wherever the surface is shown: what drives a canvas from inside, as a scripted play does.
    pub fn dispatch_own(&self, event: &Event) -> EventResult {
        crate::pointer::placed_by(event, || {
            if self.dispatch_overlays(event) == EventResult::Handled {
                if event.leaving().is_some() {
                    crate::covered(|| self.dispatch_tree(event));
                }
                return EventResult::Handled;
            }
            self.dispatch_tree(event)
        })
    }

    /// Offers an event already in the surface's own coordinates to its overlay layer alone: a live drag, then the dismiss stack, then the overlays by priority. In its own batch, so an overlay handler's writes flush after the walk.
    pub fn dispatch_overlays(&self, event: &Event) -> EventResult {
        self.with_entered(|| reactive_core::batch(|| crate::dispatch_overlays(event)))
    }

    /// Hands an event already in the surface's own coordinates to the tree, past the overlay layer, under the focus rules the canvas was built with.
    pub fn dispatch_tree(&self, event: &Event) -> EventResult {
        self.with_entered(|| {
            self.focus
                .dispatch(event, |event| self.tree.dispatch(event))
        })
    }

    /// The tree's current frame in the surface's own coordinates, its overlays drawn last.
    pub fn frame_commands(&self) -> Ref<'_, Vec<DrawCommand>> {
        self.tree.commands()
    }

    /// Whether the frame changed since [`frame_commands`](Self::frame_commands) last composed it.
    pub fn is_dirty(&self) -> bool {
        self.tree.is_dirty()
    }

    /// Bumped whenever the frame is composed anew; two equal reads mean the same frame.
    pub fn generation(&self) -> u64 {
        self.tree.generation()
    }

    /// The tree as a child of another tree's `view()`: drawn as this surface's whole frame, overlays included, where the parent puts it, inside its [`marker`](Self::marker). Place it with [`composite_surface`].
    pub fn boundary(&self) -> RenderNode {
        RenderNode::group([
            RenderNode::Primitive(self.marker()),
            self.tree.boundary(),
            RenderNode::Primitive(DrawCommand::PopSurface),
        ])
    }

    /// What marks this surface's frame inside another tree's ([`DrawCommand::PushSurface`]): its key, so whoever reads the parent's frame — a screen reader, the inspector, a document — reads the boxes inside as this surface's and not the parent's, and where the links followed on it go. Its frame is drawn between this and a [`DrawCommand::PopSurface`].
    pub fn marker(&self) -> DrawCommand {
        DrawCommand::PushSurface {
            surface: renderer_core::SurfaceKey(self.surface.handle().raw()),
            links: self.with_entered(|| crate::surface_links::surface_links().marked()),
        }
    }

    /// Hands this surface a box event a surface reported for a box nested in it, or a screen reader's action on one of its controls ([`Event::InSurface`]): its own, in its own world, or one for a surface nested deeper, through its overlays and its tree, as the window routes it, to the frame that draws that one. Anything else is ignored.
    pub fn dispatch_in_surface(&self, event: &Event) -> EventResult {
        let Event::InSurface {
            surface,
            event: inner,
        } = event
        else {
            return EventResult::Ignored;
        };
        if *surface != renderer_core::SurfaceKey(self.surface.handle().raw()) {
            return self.dispatch_own(event);
        }
        self.dispatch_box_event(inner)
    }

    /// Hands this surface a box event its window reported for one of its own boxes, or a screen reader's action on one of its controls, as [`dispatch_in_surface`](Self::dispatch_in_surface) does once it has found the surface they are for; anything else goes to its tree.
    pub fn dispatch_box_event(&self, event: &Event) -> EventResult {
        self.with_entered(|| {
            let followed = follow_box_event(event, |event| {
                self.dispatch_own(event);
            });
            match followed {
                Some(true) => EventResult::Handled,
                Some(false) => EventResult::Ignored,
                None => self
                    .focus
                    .dispatch(event, |event| self.tree.dispatch(event)),
            }
        })
    }

    /// The mounted components in pre-order, as the inspector lists them, each with its box model read in this surface's world.
    pub fn walk(&self, out: &mut Vec<SegmentNodeInfo>) {
        self.with_entered(|| {
            self.tree.walk_tree(out);
        })
    }

    /// What a screen reader is told about this surface, in its own coordinates. See [`accessibility::snapshot`](crate::accessibility::snapshot).
    pub fn access_snapshot(&self) -> Vec<AccessNode> {
        let commands = self.frame_commands();
        self.with_entered(|| crate::accessibility::snapshot(&commands))
    }

    /// Carries out a screen reader's `action` on the control `id` names in [`access_snapshot`](Self::access_snapshot). See [`accessibility::perform_action`](crate::accessibility::perform_action).
    pub fn perform_access_action(
        &self,
        id: platform_core::AccessId,
        action: platform_core::AccessAction,
    ) {
        self.with_entered(|| {
            crate::accessibility::perform_action(id, action, |event| {
                self.dispatch_own(event);
            })
        })
    }

    /// Where the field that holds this surface's keyboard has its caret, in its own coordinates. See [`peek_ime_target`](crate::peek_ime_target).
    pub fn ime_target(&self) -> Option<ImeTarget> {
        self.with_entered(crate::peek_ime_target)
    }

    /// Clears focus inside, as the stop around losing it does.
    pub fn blur(&self) {
        self.with_entered(crate::focus::clear);
    }

    /// Whether anything inside holds focus. Reactive, like [`focus::current`](crate::focus::current).
    pub fn holds_focus(&self) -> bool {
        self.with_entered(|| crate::focus::current().is_some())
    }

    /// [`focus::text_entry_focused`](crate::focus::text_entry_focused) inside, which the tree around asks while its stop for the canvas holds focus. A sequence of chords being pressed inside takes the next key as a text entry would, so it counts as one.
    pub fn text_entry_focused(&self) -> bool {
        self.with_entered(|| {
            crate::pending_keys::is_pending() || crate::focus::text_entry_focused()
        })
    }

    /// [`focus::focused_consumed_keys`](crate::focus::focused_consumed_keys) inside, which the tree around asks while its stop for the canvas holds focus, with what a text entry keeps while a sequence of chords is being pressed inside.
    pub fn consumed_keys(&self) -> ConsumedKeys {
        self.with_entered(|| {
            let focused = crate::focus::focused_consumed_keys();
            match crate::pending_keys::is_pending() {
                true => focused | crate::focus::text_edits(platform_core::keyboard_convention()),
                false => focused,
            }
        })
    }

    /// [`command_keys`](crate::peek_command_keys) inside, which the tree around counts while its stop for the canvas holds focus.
    pub fn command_keys(&self) -> ConsumedKeys {
        self.with_entered(crate::peek_command_keys)
    }

    /// What its overlays and layers, and those of the surfaces nested in it, draw over its page, in its own coordinates. See [`overlaid_boxes`](crate::overlaid_boxes).
    pub fn overlaid_boxes(&self) -> Vec<Rect> {
        let commands = self.frame_commands();
        self.with_entered(|| crate::overlaid_boxes(&commands))
    }

    /// Drains what the tree asked of the window — a pointer shape, a title bar's drag. The surface has no window of its own, so whoever holds it decides which of these reach the real one.
    pub fn take_window_commands(&self) -> Vec<WindowCommand> {
        self.with_entered(platform_core::take_window_commands)
    }
}

/// A [`SurfaceCanvas`] drawn as one focus stop of a tree around it — what a [`SurfaceFrame`](crate::SurfaceFrame) shows, or a guest a host draws — whose keyboard the tree around carries in with [`arrive`](Self::arrive) and out with [`tab`](Self::tab).
///
/// Tab with nothing focused is the tree around's to move, Tab past the last focusable, or Shift+Tab past the first, leaves nothing focused here whatever the platform's boundary is, and a modal up inside still holds Tab within itself. Everything else it does is the canvas's, which it derefs to.
pub struct NestedCanvas(SurfaceCanvas);

impl NestedCanvas {
    /// [`SurfaceCanvas::new`] for a canvas drawn inside another tree's focus order, on the conventions of the active surface, whose frame its content becomes part of.
    pub fn new(
        size: Size,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::new_in(size, &SurfaceEnv::around(), build)
    }

    /// [`SurfaceCanvas::new_in`] for a canvas drawn inside another tree's focus order.
    pub fn new_in(
        size: Size,
        env: &SurfaceEnv,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        SurfaceCanvas::built(size, env, FocusMode::Nested, filled(build)).map(Self)
    }

    /// [`SurfaceCanvas::with_root`] for a canvas drawn inside another tree's focus order, on the conventions of the active surface as [`new`](Self::new) is.
    pub fn with_root<C: Component + 'static>(
        size: Size,
        build: impl FnOnce() -> Result<(C, NodeId), LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::with_root_in(size, &SurfaceEnv::around(), build)
    }

    /// [`SurfaceCanvas::with_root_in`] for a canvas drawn inside another tree's focus order.
    pub fn with_root_in<C: Component + 'static>(
        size: Size,
        env: &SurfaceEnv,
        build: impl FnOnce() -> Result<(C, NodeId), LayoutError>,
    ) -> Result<Self, LayoutError> {
        SurfaceCanvas::built(size, env, FocusMode::Nested, build).map(Self)
    }

    /// Focus arriving from the stop around, by the keyboard: to the first focusable, or the last when `backwards`, unless one holds it already. Answers whether one holds it now.
    pub fn arrive(&self, backwards: bool) -> bool {
        self.with_entered(|| crate::focus::arrive(backwards))
    }

    /// Runs `drive`, which acts on the canvas as a person would though no person did, and leaves the keyboard of the active surface, the one the canvas is drawn in, where it was: on the control that held it, or nowhere. A control `drive` left focused inside goes on showing it, while a reader hears of the one that holds the keyboard alone, and is where the keyboard lands as it next comes into the canvas.
    pub fn drive_from_outside<R>(&self, drive: impl FnOnce() -> R) -> R {
        let before = crate::focus::remember();
        let result = drive();
        if crate::focus::remember() != before {
            self.with_entered(crate::focus::only_show);
            if let Some(before) = before {
                before.restore();
            }
            if crate::focus::remember() != before {
                crate::focus::clear();
            }
        }
        result
    }

    /// Tab, or Shift+Tab, `key`, while the stop around holds the keys: offered to the surface first, then moving among its focusables. Answers whether it stepped past the last, or the first, which leaves nothing focused here.
    pub fn tab(&self, key: &Event) -> bool {
        self.with_entered(|| crate::focus::tab(key, |key| self.dispatch(key)))
    }
}

impl Deref for NestedCanvas {
    type Target = SurfaceCanvas;

    fn deref(&self) -> &SurfaceCanvas {
        &self.0
    }
}

fn filled(
    build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
) -> impl FnOnce() -> Result<(SurfaceRoot, NodeId), LayoutError> {
    || {
        let content = build()?;
        let root = new_container(
            LayoutStyle::new()
                .width(SizeDimension::Percent(1.0))
                .height(SizeDimension::Percent(1.0)),
            &[content.layout_node()],
        )?;
        Ok((SurfaceRoot { content }, root))
    }
}

/// Follows a box event the window reported for a box of the surface entered now, or carries out a screen reader's action on one of its controls, handing what has to travel through its tree to `dispatch`: `None` for any other event, otherwise whether it was taken.
pub fn follow_box_event(event: &Event, dispatch: impl FnOnce(&Event)) -> Option<bool> {
    Some(match event {
        Event::BoxFocused { box_id } => crate::focus::follow_box(*box_id),
        Event::BoxActivated {
            box_id,
            followed_by,
            by,
        } => crate::activate_box(*box_id, *followed_by, *by),
        Event::RunActivated {
            box_id,
            run,
            followed_by,
        } => crate::activate_run(*box_id, *run, *followed_by),
        Event::RunFocused { box_id, run } => crate::focus::follow_run(*box_id, *run),
        Event::FocusLeftBoxes => {
            let held = crate::focus::current().is_some();
            crate::focus::clear();
            held
        }
        Event::DocumentSelected { selection } => crate::text_selection::follow_document(*selection),
        Event::Copy => crate::text_selection::copy(),
        Event::AccessAction { id, action } => {
            crate::accessibility::perform_action(*id, action.clone(), dispatch);
            true
        }
        _ => return None,
    })
}

/// Places a surface's content in an outer tree: drawn through `placement` and clipped to where its `size` lands, so nothing it draws — its own overlays included — spills over what is around it.
pub fn composite_surface(
    placement: Transform,
    size: Size,
    content: impl IntoIterator<Item = RenderNode>,
) -> RenderNode {
    RenderNode::clip(
        placed_bounds(placement, size),
        BorderRadius::zero(),
        [RenderNode::transform_with(placement, content)],
    )
}

fn placed_bounds(placement: Transform, size: Size) -> Rect {
    if placement.b == 0.0 && placement.c == 0.0 {
        let (width, height) = (placement.a * size.width, placement.d * size.height);
        return Rect::new(
            placement.e + width.min(0.0),
            placement.f + height.min(0.0),
            width.abs(),
            height.abs(),
        );
    }
    let corners = [
        (0.0, 0.0),
        (size.width, 0.0),
        (0.0, size.height),
        (size.width, size.height),
    ]
    .map(|(x, y)| placement.apply(geometry_core::Point::new(x, y)));
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for corner in corners {
        min_x = min_x.min(corner.x);
        min_y = min_y.min(corner.y);
        max_x = max_x.max(corner.x);
        max_y = max_y.max(corner.y);
    }
    Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

#[cfg(test)]
#[path = "surface_canvas.test.rs"]
mod tests;
