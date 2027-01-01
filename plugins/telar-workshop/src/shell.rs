//! The workshop's layout: the top bar over the sidebar, and the canvas area beside it — the canvas or the docs page, as the view says — with the panels along one of its edges, each pane resized by a splitter.
//!
//! The shell owns where each region sits, how big it is and what it is announced as, and how that changes with the window's width: a narrow window shows the [`sidebar`] in a drawer and the panels below the canvas. What a region shows is its own module's.
//!
//! The workspace — the canvas area and the panels, each a region of it — is the main landmark and holds the splitter between the two; the sidebar's is inside the sidebar's own, so a reader finds nothing between the landmarks.
//!
//! Each region is an area: a framed surface over the backdrop, set a gap apart from its neighbors and from the window's edges.

use std::rc::Rc;

use telar::{
    Accessible, Axis, Children, Clip, ClippedItem, Color, CommandScope, Container, ControlSize,
    LayoutError, LayoutItem, LayoutStyle, Movable, Reactive, RectStyle, Region, Role, ShapeStyle,
    SizeDimension, StyledContainer, box_item, commands, style_follows, use_theme_tokens,
};
use telar_components::{
    PaneLimit, PaneSize, SidebarProps, SizedPane, SplitPaneProps, WindowEdgesProps, metrics,
    split_pane, window_edges,
};
use telar_devtools::{use_workbench_tokens, workbench_card, workbench_fill};

use crate::canvas::canvas_area::{CanvasAreaProps, canvas_area};
use crate::docs::docs_view::{DocsViewProps, docs_view};
use crate::keymap::help::{HelpProps, help};
use crate::keymap::workshop_commands::{WorkshopCommandsProps, workshop_commands};
use crate::keymap::{Action, Keymap};
use crate::matrix::matrix_view::{MatrixViewProps, matrix_view};
use crate::panels;
use crate::panels::panel_tabs::{PanelTabsProps, panel_tabs};
use crate::sidebar::Panel;
use crate::sidebar::preview_list::{PreviewListProps, preview_list};
use crate::sidebar::preview_search::{PreviewSearchProps, preview_search};
use crate::state::{PANEL_MAX_FRACTION, PANEL_MIN_SIZE, PanelPosition, ViewMode, WorkshopState};
use crate::strings::{self, PANELS, PREVIEWS, RESIZE_PANELS, RESIZE_SIDEBAR, WORKSPACE};
use crate::top_bar::Frame;
use crate::top_bar::workshop_bar::{WorkshopBarProps, workshop_bar};
use crate::view_switch::view_key;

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
        workshop_bar(
            WorkshopBarProps::props()
                .state(state.clone())
                .project_name(project_name)
                .frame(frame)
                .build(),
        )?,
        body(state)?,
    ];
    regions.push(workshop_commands(
        WorkshopCommandsProps::props()
            .state(state.clone())
            .open(keymap.commands)
            .build(),
    )?);
    regions.push(help(HelpProps::props().open(keymap.shortcuts).build())?);
    if frame == Frame::Own {
        regions.push(window_edges(WindowEdgesProps::props().build())?);
    }
    let root = StyledContainer::new(
        LayoutStyle::column()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        |_| RectStyle::default().with_fill(use_workbench_tokens().backdrop),
        regions,
    )?
    .commands({
        let running = keymap.clone();
        commands(CommandScope::Surface, move |action: Action| {
            running.run(action)
        })
    });
    Ok(box_item(root))
}

/// Everything under the top bar: the sidebar beside the workspace, or in a drawer over it.
///
/// The canvas and the panels are built once, here, and every arrangement only places them: crossing the sidebar's breakpoint or moving the panels to another edge rebuilds the split between them, and the canvas keeps its mounted preview, its play and everything shown in it.
fn body(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let regions = Regions::new(state)?;
    let panel = Rc::new(Panel::new(state));
    panel.reveal_matches();
    let searched = Rc::clone(&panel);
    let building = state.clone();
    let gap = metrics::gap_sm(ControlSize::Regular);
    let sidebar = telar_components::sidebar(
        SidebarProps::props()
            .label(strings::reactive(PREVIEWS))
            .context(state.sidebar())
            .open(state.sidebar_open())
            .panel_width(state.sidebar_width())
            .shortcut(None)
            .rail_label(strings::reactive(RESIZE_SIDEBAR))
            .page_label(strings::reactive(WORKSPACE))
            .style(|_: RectStyle, _: telar::Rect| {
                workbench_card().with_fill(use_workbench_tokens().sidebar_background)
            })
            .header(Children::one(move || {
                preview_search(PreviewSearchProps::props().panel(searched.clone()).build())
            }))
            .children(Children::one(move || {
                preview_list(PreviewListProps::props().panel(panel.clone()).build())
            }))
            .page(Children::one(move || workspace(&building, &regions, gap)))
            .build(),
    )?;
    let body = Container::new(workbench_fill().pad_x(gap).pad_bottom(gap), vec![sidebar])?;
    Ok(box_item(body))
}

/// What an arrangement places, each built once and moved into whichever arrangement is current.
#[derive(Clone, Copy)]
struct Regions {
    canvas: Movable,
    panels: Movable,
}

impl Regions {
    fn new(state: &WorkshopState) -> Result<Self, LayoutError> {
        Ok(Self {
            canvas: Movable::new(|| canvas_pane(state))?,
            panels: Movable::new(|| panels_pane(state))?,
        })
    }
}

fn place(region: Movable) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(region.outlet(workbench_fill())?))
}

/// The canvas and the panels, `gap` off the sidebar while it stands beside them: stacked when the panels sit below and side by side when they sit to the right, with the panels keeping their size as the window changes. In a window too narrow for the sidebar the panels sit below wherever they were put: beside a canvas that narrow they would leave it no room.
fn workspace(
    state: &WorkshopState,
    regions: &Regions,
    gap: f32,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (sidebar, position) = (state.sidebar(), state.panel_position());
    let building = state.clone();
    let regions = *regions;
    let workspace = Region::new(
        workbench_fill(),
        move || match sidebar.in_drawer() {
            true => PanelPosition::Bottom,
            false => position.get(),
        },
        move |position| split_workspace(&building, &regions, position),
    )?;
    let beside = Container::new(workbench_fill(), vec![box_item(workspace)])?;
    style_follows(beside.layout_node(), move || {
        let stands = sidebar.is_open() && !sidebar.in_drawer();
        workbench_fill().pad_start(if stands { gap } else { 0.0 })
    });
    Ok(box_item(beside))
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
    let regions = *regions;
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
            .first(Children::one(move || place(regions.canvas)))
            .second(Children::one(move || place(regions.panels)))
            .build(),
    )
}

/// The canvas area: the selected preview on its canvas, its matrix, or its component's docs page, as the view says.
fn canvas_pane(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let view = state.view();
    let building = state.clone();
    let shown = Region::new(
        workbench_fill(),
        move || view.get(),
        move |view| match view {
            ViewMode::Canvas => {
                canvas_area(CanvasAreaProps::props().state(building.clone()).build())
            }
            ViewMode::Matrix => {
                matrix_view(MatrixViewProps::props().state(building.clone()).build())
            }
            ViewMode::Docs => docs_view(DocsViewProps::props().state(building.clone()).build()),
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
        panel_tabs(PanelTabsProps::props().state(state.clone()).build())?,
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
