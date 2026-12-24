//! The workshop's layout: the top bar over the sidebar, and the canvas area beside it — the canvas or the docs page, as the view says — with the panels along one of its edges, each pane resized by a splitter.
//!
//! The shell owns where each region sits, how big it is and what it is announced as, and how that changes with the window's width (see [`Arrangement`](crate::arrangement::Arrangement)): a narrow window shows the sidebar in a drawer and the panels below the canvas. What a region shows is its own module's.
//!
//! The workspace — the canvas area and the panels, each a region of it — is the main landmark, and it holds both splitters: the one between it and the sidebar too, so a reader finds nothing between the landmarks.
//!
//! Each region is an area: a framed surface over the backdrop, set a gap apart from its neighbors and from the window's edges. The gap between two areas is the splitter that resizes them.

use std::rc::Rc;

use telar::ControlSize;
use telar::{
    Accessible, Axis, Children, Clip, ClippedItem, Color, Container, Key, LayoutError, LayoutItem,
    LayoutStyle, Movable, Reactive, ReactiveList, RectStyle, Role, ShapeStyle, SizeDimension,
    StyledContainer, SurfaceAmendment, box_item, effect, use_theme_tokens,
};
use telar_components::{
    DrawerProps, PaneLimit, PaneSize, SizedPane, SplitPaneProps, SplitRegion, drawer, metrics,
    split_pane, window_edges,
};
use telar_devtools::{use_workbench_tokens, workbench_card, workbench_fill};

use crate::keymap::Keymap;
use crate::state::{
    PANEL_MAX_FRACTION, PANEL_MIN_SIZE, PanelPosition, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH,
    ViewMode, WorkshopState,
};
use crate::strings::{self, PANELS, PREVIEWS, RESIZE_PANELS, RESIZE_SIDEBAR, WORKSPACE};
use crate::top_bar::Frame;
use crate::view_switch::view_key;
use crate::{canvas, docs, matrix, panels, sidebar, top_bar};

pub(crate) fn shell(
    state: &WorkshopState,
    project_name: Option<String>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    shell_in(state, project_name, Frame::CURRENT)
}

/// The workshop in a window framed as `frame` says: one the workshop frames itself has its borders to resize it by, over everything else.
pub(crate) fn shell_in(
    state: &WorkshopState,
    project_name: Option<String>,
    frame: Frame,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let keymap = Keymap::new(state);
    let mut regions = vec![
        top_bar::top_bar(state, &keymap, project_name, frame)?,
        body(state)?,
    ];
    regions.extend(keymap.overlays()?);
    if frame == Frame::Own {
        regions.push(window_edges()?);
    }
    let root = StyledContainer::new(
        LayoutStyle::column()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        |_| RectStyle::default().with_fill(use_workbench_tokens().backdrop),
        regions,
    )?
    .on_any_key({
        let keymap = keymap.clone();
        move |key: &Key| keymap.on_key(key)
    })
    .shortcut_keys(move || keymap.shortcut_keys());
    Ok(box_item(root))
}

/// Everything under the top bar, as the window's width arranges it: the sidebar as a pane beside the workspace, or in a drawer over it.
///
/// The regions are built once, here, and every arrangement only places them: crossing a breakpoint or moving the panels to another edge rebuilds the splits around them, and the canvas keeps its mounted preview, its play and everything shown in it.
fn body(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let arrangement = state.arrangement();
    let drawer_open = state.sidebar_drawer();
    effect(move || {
        if !arrangement.get().sidebar_in_drawer() {
            drawer_open.set_if_changed(false);
        }
    });
    let regions = Regions::new(state)?;
    let building = state.clone();
    let gap = metrics::gap_sm(ControlSize::Regular);
    let body = ReactiveList::with_style(
        workbench_fill().padding_horizontal(gap).padding_bottom(gap),
        move || vec![arrangement.get().sidebar_in_drawer()],
        |in_drawer: &bool| *in_drawer,
        move |in_drawer| match in_drawer {
            false => beside_sidebar(&building, &regions),
            true => under_drawer(&building, &regions),
        },
    )?;
    Ok(box_item(body))
}

/// What an arrangement places, each built once and moved into whichever arrangement is current.
#[derive(Clone)]
struct Regions {
    sidebar: Movable,
    canvas: Movable,
    panels: Movable,
}

impl Regions {
    fn new(state: &WorkshopState) -> Result<Self, LayoutError> {
        Ok(Self {
            sidebar: Movable::new(|| sidebar::sidebar(state))?,
            canvas: Movable::new(|| canvas_pane(state))?,
            panels: Movable::new(|| panels_pane(state))?,
        })
    }
}

fn place(region: &Movable) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(region.outlet(workbench_fill())?))
}

/// The sidebar and the workspace beside it, split at the sidebar's width.
fn beside_sidebar(
    state: &WorkshopState,
    regions: &Regions,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (building, regions) = (state.clone(), regions.clone());
    split_pane(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(state.sidebar_width().into()))
            .min(PaneLimit::Px(SIDEBAR_MIN_WIDTH))
            .max(PaneLimit::Px(SIDEBAR_MAX_WIDTH))
            .collapsed(state.sidebar_collapsed())
            .divider(false)
            .radius(Reactive::of(|| use_theme_tokens().radius_control()))
            .label(Reactive::of(|| strings::text(RESIZE_SIDEBAR)))
            .region(SplitRegion::new(Role::Main, strings::reactive(WORKSPACE)))
            .first(Children::one({
                let regions = regions.clone();
                move || sidebar_pane(&regions)
            }))
            .second(Children::one(move || workspace(&building, &regions)))
            .build(),
    )
}

fn sidebar_pane(regions: &Regions) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let pane = area(
        || use_workbench_tokens().sidebar_background,
        place(&regions.sidebar)?,
    )?
    .role(Role::Navigation)
    .a11y_label(|| strings::text(PREVIEWS));
    Ok(box_item(pane))
}

/// The workspace across the whole window with the panels below the canvas, wherever they were put: beside a canvas this narrow they would leave it no room. The sidebar opens over it, in a drawer as wide as the sidebar's pane.
fn under_drawer(
    state: &WorkshopState,
    regions: &Regions,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let width = state
        .sidebar_width()
        .peek()
        .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
    let sidebar = regions.sidebar.clone();
    let drawer = drawer(
        DrawerProps::props()
            .open(state.sidebar_drawer())
            .extent(width)
            .title(Reactive::of(|| strings::text(PREVIEWS)))
            .style(Rc::new(|paint: RectStyle, _: telar::Rect| {
                paint.with_fill(use_workbench_tokens().sidebar_background)
            }) as SurfaceAmendment)
            .children(Children::one(move || place(&sidebar)))
            .build(),
    )?;
    let workspace = Container::new(
        workbench_fill(),
        vec![split_workspace(state, regions, PanelPosition::Bottom)?],
    )?
    .role(Role::Main)
    .a11y_label(|| strings::text(WORKSPACE));
    let column = Container::new(workbench_fill(), vec![box_item(workspace), drawer])?;
    Ok(box_item(column))
}

/// The canvas and the panels, stacked when the panels sit below and side by side when they sit to the right, with the panels keeping their size as the window changes.
fn workspace(state: &WorkshopState, regions: &Regions) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let position = state.panel_position();
    let building = state.clone();
    let regions = regions.clone();
    let workspace = ReactiveList::with_style(
        workbench_fill(),
        move || vec![position.get()],
        |position: &PanelPosition| *position,
        move |position| split_workspace(&building, &regions, position),
    )?;
    Ok(box_item(workspace))
}

fn split_workspace(
    state: &WorkshopState,
    regions: &Regions,
    position: PanelPosition,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (orientation, folded_to) = match position {
        PanelPosition::Bottom => (
            Axis::Vertical,
            panels::HEADER_HEIGHT + 2.0 * use_theme_tokens().border_width(),
        ),
        PanelPosition::Right => (Axis::Horizontal, 0.0),
    };
    let regions = regions.clone();
    split_pane(
        SplitPaneProps::props()
            .orientation(orientation)
            .sized(SizedPane::Second)
            .pane_size(PaneSize::Px(state.panel_size().into()))
            .min(PaneLimit::Px(PANEL_MIN_SIZE))
            .max(PaneLimit::Fraction(PANEL_MAX_FRACTION))
            .collapsed(state.panel_collapsed())
            .collapsed_size(folded_to)
            .divider(false)
            .radius(Reactive::of(|| use_theme_tokens().radius_control()))
            .label(Reactive::of(|| strings::text(RESIZE_PANELS)))
            .first(Children::one({
                let regions = regions.clone();
                move || place(&regions.canvas)
            }))
            .second(Children::one(move || place(&regions.panels)))
            .build(),
    )
}

/// The canvas area: the selected preview on its canvas, its matrix, or its component's docs page, as the view says.
fn canvas_pane(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let view = state.view();
    let building = state.clone();
    let shown = ReactiveList::with_style(
        workbench_fill(),
        move || vec![view.get()],
        |view: &ViewMode| *view,
        move |view| match view {
            ViewMode::Canvas => canvas::canvas(&building),
            ViewMode::Matrix => matrix::matrix(&building),
            ViewMode::Docs => docs::docs(&building),
        },
    )?;
    let pane = area(
        move || {
            let tokens = use_workbench_tokens();
            match view.get() {
                ViewMode::Docs => tokens.panel_background,
                _ => tokens.canvas_backdrop,
            }
        },
        box_item(shown),
    )?
    .role(Role::Section)
    .a11y_label(move || strings::text(view_key(view.get())));
    Ok(box_item(pane))
}

fn panels_pane(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let pane = area(
        || use_workbench_tokens().panel_background,
        panels::panels(state)?,
    )?
    .role(Role::Section)
    .a11y_label(|| strings::text(PANELS));
    Ok(box_item(pane))
}

fn area(
    fill: impl Fn() -> Color + 'static,
    content: Box<dyn LayoutItem>,
) -> Result<StyledContainer, LayoutError> {
    let content = ClippedItem::following(content, || {
        let tokens = use_theme_tokens();
        let line = tokens.border_width();
        Clip::both()
            .rounded(tokens.radius_control() - line)
            .inset(line)
    });
    StyledContainer::new(
        workbench_fill(),
        move |_| workbench_card().with_fill(fill()),
        vec![box_item(content)],
    )
}

#[cfg(test)]
#[path = "shell.test.rs"]
mod tests;
