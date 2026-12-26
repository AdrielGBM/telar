//! What a finger works a selection with: a handle at each end of it, dragged to stretch it, and a bar over it that copies it or selects all of its block.
//!
//! They stand over a selection a finger made ([`crate::text_selection`]) for as long as it is held. The bar takes no keyboard, so the selection and the focus stay where they are, and a reader finds its two buttons after the block. A document shows the browser's own instead.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use geometry_core::{BorderRadius, Insets, Rect, Transform};
use i18n_core::{Catalog, Entry, Message, locale_tag, translate_with_override};
use layout_core::{AlignItems, JustifyContent, LayoutError, LayoutStyle, NodeId};
use platform_core::{Event, PointerButton};
use reactive_core::{
    Reactive, RwSignal, effect, on_cleanup, owner_is_alive, signal, untrack, with_owner,
};
use renderer_core::{Border, RectStyle, ShapeStyle, TextStyle};
use theme_core::{ControlSize, use_theme_tokens};
use ui_tree::{Component, EventResult, RenderNode, Segment};

use crate::dismiss::DismissRegistration;
use crate::disposal::OwnedBuild;
use crate::drag::{Held, HeldStroke, hold_stroke};
use crate::edge_scroll::{EdgeScroll, Holding};
use crate::focus::ReachedBy;
use crate::inherit::Inherited;
use crate::input_region::{InputHandle, MIN_TARGET, control_height, visible_rect};
use crate::layout_item::{LayoutItem, box_item, mount_item_segment};
use crate::overlay::{Anchored, Overlay, Side};
use crate::styled_container::StyledContainer;
use crate::text::Text;
use crate::text_selection::{self, Edge, EdgeLine, Handled, Selected, Spot};

reactive_core::surface_local! {
    /// Per surface: each holds a selection of its own.
    slot STANDING: Standing = Standing::default();
    access with_standing, with_standing_ref;
    context SelectionHandlesContext;
}

struct Standing(RwSignal<Option<Rc<Mounted>>>);

impl Default for Standing {
    fn default() -> Self {
        Self(signal(None))
    }
}

/// The handles and the bar over the block they were built for.
struct Mounted {
    block: NodeId,
    ends: RwSignal<(Spot, Spot)>,
    segment: Rc<Segment>,
    _build: OwnedBuild,
}

/// Lets go of what stands, for a tree being replaced wholesale.
pub(crate) fn reset() {
    with_standing(|s| *s = Standing::default());
}

/// What the root of a surface draws over all it holds.
pub(crate) fn drawn() -> RenderNode {
    match with_standing_ref(|s| s.0).get() {
        Some(mounted) => RenderNode::over_everything([mounted.segment.boundary()]),
        None => RenderNode::Empty,
    }
}

/// Stands the handles and the bar over what `handled` says is selected, or takes them away with `None`.
pub(crate) fn follow(handled: Option<Handled>) {
    let standing = with_standing_ref(|s| s.0);
    let before = standing.peek();
    let handled = handled.filter(|handled| owner_is_alive(handled.owner));
    match (before, handled) {
        (None, None) => {}
        (Some(mounted), Some(handled)) if mounted.block == handled.block => {
            mounted.ends.set_if_changed(handled.ends);
        }
        (_, handled) => {
            standing.set(None);
            if let Some(mounted) = handled.and_then(mount) {
                standing.set(Some(Rc::new(mounted)));
            }
        }
    }
}

fn mount(handled: Handled) -> Option<Mounted> {
    let Handled { block, owner, ends } = handled;
    let (built, build) = with_owner(Some(owner), || {
        OwnedBuild::run(|| {
            untrack(|| {
                let ends = signal(ends);
                let tools = Tools::new(block, ends)?;
                // The block may leave with its owner before the selection is known to have gone.
                on_cleanup(move || {
                    let standing = with_standing_ref(|s| s.0);
                    if standing.is_alive()
                        && standing
                            .peek()
                            .is_some_and(|mounted| mounted.block == block)
                    {
                        standing.set(None);
                    }
                });
                let item: Box<dyn LayoutItem> = Box::new(tools);
                let segment = mount_item_segment(Rc::new(RefCell::new(item)));
                Ok::<_, LayoutError>((ends, segment))
            })
        })
    });
    let (ends, segment) = built.ok()?;
    Some(Mounted {
        block,
        ends,
        segment,
        _build: build,
    })
}

/// Where the handles and the bar stand now.
#[derive(Clone, Copy, Default, PartialEq)]
struct Places {
    start: Option<EdgeLine>,
    end: Option<EdgeLine>,
    /// What of the selection is in view, its handles included, which the bar is set beside.
    covered: Option<Rect>,
}

impl Places {
    /// Where the ends of a selection in `block` are, read reactively.
    fn read(block: NodeId, (start, end): (Spot, Spot)) -> Self {
        let start = text_selection::use_edge_line(start, Edge::Start);
        let end = text_selection::use_edge_line(end, Edge::End);
        let covered = start.zip(end).and_then(|(start, end)| {
            let rows = between(block, start, end);
            crate::scroll_viewports_of(block)
                .iter()
                .filter_map(|viewport| visible_rect(viewport.area()))
                .try_fold(rows, |rows, view| rows.intersect(view))
        });
        Self {
            start,
            end,
            covered,
        }
    }

    fn of(&self, edge: Edge) -> Option<EdgeLine> {
        match edge {
            Edge::Start => self.start,
            Edge::End => self.end,
        }
    }
}

/// The rows from `start` to `end`, with the handles under the last: as wide as what is selected where that is one row, and as the block where it is several.
fn between(block: NodeId, start: EdgeLine, end: EdgeLine) -> Rect {
    let (top, foot) = (start.top.1, end.foot.1);
    let is_one_row = (start.top.1 - end.top.1).abs() < 1.0;
    let (left, right) = match visible_rect(block).filter(|_| !is_one_row) {
        Some(block) => (block.x, block.x + block.width),
        None => (start.top.0.min(end.top.0), start.top.0.max(end.top.0)),
    };
    Rect::new(left, top, right - left, foot + MIN_TARGET - top)
}

/// A handle being dragged.
struct Drag {
    before: Selected,
    _scroll: Rc<EdgeScroll>,
    _held: HeldStroke,
}

/// What the handles and the bar share.
#[derive(Clone)]
struct Shared {
    ends: RwSignal<(Spot, Spot)>,
    places: RwSignal<Places>,
    drag: Rc<RefCell<Option<Drag>>>,
    /// Whether a handle is being dragged, while which the bar is out of the way.
    dragging: RwSignal<bool>,
}

impl Shared {
    /// Takes the selection by its `edge`, from the pointer that pressed its handle until it lets go or the stroke is canceled, which puts the selection back.
    fn take(&self, edge: Edge) {
        let Some(pointer) = crate::pointer::pointer_position() else {
            return;
        };
        let Some(line) = self.places.peek().of(edge) else {
            return;
        };
        let Some(before) = text_selection::take_edge(edge) else {
            return;
        };
        // Held where it was taken, so the finger covers the handle and not the letter it moves over.
        let middle = (
            (line.top.0 + line.foot.0) / 2.0,
            (line.top.1 + line.foot.1) / 2.0,
        );
        let grip = (middle.0 - pointer.0, middle.1 - pointer.1);
        let finger = Rc::new(Cell::new(pointer));
        let stretch = {
            let finger = Rc::clone(&finger);
            move || {
                let (x, y) = finger.get();
                text_selection::stretch_to((x + grip.0, y + grip.1));
            }
        };
        let scroll = EdgeScroll::new(
            Holding::AndPast,
            || text_selection::moving_in().into_iter().collect(),
            stretch.clone(),
        );
        let (heard, scrolled) = (self.clone(), Rc::clone(&scroll));
        let held = hold_stroke(PointerButton::Primary, move |held| match held {
            Held::Moved(at) => {
                finger.set(at);
                stretch();
                scrolled.follow(at);
            }
            Held::Released(_) => drop(heard.let_go()),
            Held::Canceled => {
                if let Some(drag) = heard.let_go() {
                    text_selection::put_back(drag.before);
                }
            }
        });
        *self.drag.borrow_mut() = Some(Drag {
            before,
            _scroll: scroll,
            _held: held,
        });
        self.dragging.set(true);
    }

    fn let_go(&self) -> Option<Drag> {
        self.dragging.set(false);
        self.drag.borrow_mut().take()
    }
}

/// The layer the handles and the bar are drawn in, declared in the block they stand over: it reads the theme and the language of that place, and goes where a dialog around it keeps a reader.
struct Tools {
    layer: Overlay,
    _site: InputHandle,
    _dismiss: DismissRegistration,
}

impl Tools {
    fn new(block: NodeId, ends: RwSignal<(Spot, Spot)>) -> Result<Self, LayoutError> {
        let shared = Shared {
            ends,
            places: signal(Places::default()),
            drag: Rc::default(),
            dragging: signal(false),
        };
        let places = shared.places;
        effect(move || {
            let read = Places::read(block, shared.ends.get());
            places.set_if_changed(read);
        });
        let layer = Overlay::click_through(LayoutStyle::new(), || {
            Ok(vec![
                handle(Edge::Start, &shared)?,
                handle(Edge::End, &shared)?,
                bar(&shared)?,
            ])
        })?;
        let site = crate::context::declare_at(layer.layout_node(), block)?;
        Ok(Self {
            layer,
            _site: site,
            _dismiss: DismissRegistration::hint_within(block, |_| text_selection::clear()),
        })
    }
}

impl LayoutItem for Tools {
    fn layout_node(&self) -> NodeId {
        self.layer.layout_node()
    }
}

impl Component for Tools {
    fn view(&self) -> RenderNode {
        self.layer.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.layer.on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        "SelectionHandles"
    }
}

/// The handle at `edge`: a drop hanging from the foot of the row, on the side away from what is selected so it hides none of it, or on the other where the surface ends there.
fn handle(edge: Edge, shared: &Shared) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let places = shared.places;
    let line = move || places.get().of(edge).filter(|line| line.in_view);
    let taken = shared.clone();
    let size = |shown| {
        LayoutStyle::new()
            .absolute()
            .inset_top(0.0)
            .inset_start(0.0)
            .width(MIN_TARGET)
            .height(MIN_TARGET)
            .shown(shown)
    };
    let hangs_right = move |line: EdgeLine| match line.closes {
        true => line.foot.0 + MIN_TARGET <= crate::context::use_surface_size().width,
        false => line.foot.0 < MIN_TARGET,
    };
    let drop = StyledContainer::new(
        size(false),
        move |rect| {
            let round = rect.width / 2.0;
            let mut radius = BorderRadius::all(round);
            match line().is_some_and(hangs_right) {
                true => radius.top_left = 0.0,
                false => radius.top_right = 0.0,
            }
            RectStyle::default()
                .with_fill(use_theme_tokens().primary())
                .with_radius(radius)
        },
        vec![],
    )?
    .styled_by(move || size(line().is_some()))
    .transform(move |laid| {
        let line = line()?;
        let left = match hangs_right(line) {
            true => line.foot.0,
            false => line.foot.0 - laid.width,
        };
        Some(Transform::translate(left - laid.x, line.foot.1 - laid.y))
    })
    .hit_outset(Reactive::of(|| Insets::all(use_theme_tokens().spacing())))
    .on_press_start(move || taken.take(edge));
    Ok(box_item(drop))
}

/// The bar beside what is selected, over it where there is room.
fn bar(shared: &Shared) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (places, dragging) = (shared.places, shared.dragging);
    let covered = move || places.get().covered.filter(|_| !dragging.get());
    let row = move || {
        LayoutStyle::new()
            .flex_row()
            .pad(use_theme_tokens().border_width())
            .shown(covered().is_some())
    };
    let copy = action(COPY, || {
        text_selection::copy();
        text_selection::clear();
    })?;
    let all = action(SELECT_ALL, || {
        text_selection::select_all();
    })?;
    let bar = StyledContainer::new(
        row(),
        |_| {
            let tokens = use_theme_tokens();
            RectStyle::default()
                .with_fill(tokens.surface())
                .with_border(Border::uniform(tokens.border(), tokens.border_width()))
                .with_radius(BorderRadius::all(tokens.radius_surface()))
        },
        vec![copy, all],
    )?
    .styled_by(row)
    .anchored(move || {
        Anchored::new(covered(), Side::Above)
            .align(geometry_core::Align::Center)
            .gap(use_theme_tokens().spacing_sm())
    })?;
    Ok(box_item(crate::Selectable::selectable(bar, || false)))
}

fn action(key: &'static str, act: impl Fn() + 'static) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let label = Text::declaring(
        move || words(key),
        LayoutStyle::new(),
        |around| {
            let tokens = use_theme_tokens();
            TextStyle {
                direction: around.direction,
                ..Inherited::from_tokens(&*tokens).text_style()
            }
            .with_color(tokens.ink())
        },
    )?;
    let style = || {
        LayoutStyle::new()
            .flex_row()
            .align(AlignItems::CENTER)
            .justify(JustifyContent::CENTER)
            .min_height(control_height(ControlSize::Large))
            .pad_x(use_theme_tokens().spacing_lg())
    };
    let wash = |fill: fn(&dyn theme_core::ThemeTokens) -> renderer_core::Color| {
        move |_: Rect| {
            let tokens = use_theme_tokens();
            RectStyle::default()
                .with_fill(fill(&*tokens))
                .with_radius(BorderRadius::all(tokens.radius_item()))
        }
    };
    let button = StyledContainer::new(style(), |_| RectStyle::default(), vec![box_item(label)])?
        .styled_by(style)
        .hover_style(wash(|tokens| tokens.highlight_low()))
        .active_style(wash(|tokens| tokens.highlight_high()))
        .presented(crate::focus::Role::Button, ReachedBy::from(|| {}))
        .on_press(move |_| act());
    Ok(box_item(button))
}

/// What the application's catalog says these words under: `[telar] copy = "…"`.
const NAMESPACE: &str = "telar";
const COPY: &str = "copy";
const SELECT_ALL: &str = "select_all";

static CATALOG: Catalog = Catalog {
    locales: &[locale_tag!("ar"), locale_tag!("en"), locale_tag!("es")],
    default_locale: locale_tag!("en"),
    entries: &[
        Entry {
            key: COPY,
            messages: &[
                (locale_tag!("ar"), Message::Plain("نسخ")),
                (locale_tag!("en"), Message::Plain("Copy")),
                (locale_tag!("es"), Message::Plain("Copiar")),
            ],
        },
        Entry {
            key: SELECT_ALL,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تحديد الكل")),
                (locale_tag!("en"), Message::Plain("Select all")),
                (locale_tag!("es"), Message::Plain("Seleccionar todo")),
            ],
        },
    ],
};

fn words(key: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[])
}

#[cfg(test)]
#[path = "selection_handles.test.rs"]
mod tests;
