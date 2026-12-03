//! The inspector drawer: the shared inspection panels over the whole window, the components with their box model or what a reader is told, beside the part of the app it leaves showing.

use telar::{
    Accessible, AlignItems, Border, Children, Container, LayoutError, LayoutItem, LayoutStyle,
    Reactive, RectStyle, Role, ShapeStyle, StyledContainer, Text, box_item,
};
use telar::{Tone, Variant};
use telar_components::{
    ButtonProps, PaneLimit, PaneSize, SplitPaneProps, TabProps, TabsProps, TabsVariant, button,
    split_pane, tab, tabs,
};

use super::{DrawerTab, Model, build, mounted_while, stats};
use crate::panels::{accessibility_panel, inspection_toggles, inspector_panel};
use crate::strings::{self, ACCESSIBILITY, CLOSE, COMPONENTS, INSPECTOR, NODES, RESIZE_INSPECTOR};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens, workbench_fill, workbench_muted};

const DRAWER_MIN_WIDTH: f32 = 220.0;
const DRAWER_MAX_FRACTION: f32 = 0.6;

pub(super) fn drawer(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    mounted_while(
        LayoutStyle::new().absolute_fill().flex_row(),
        move || model.inspector_open.get(),
        move || {
            split_pane(
                SplitPaneProps::props()
                    .size(PaneSize::Px(model.drawer_width.into()))
                    .min(PaneLimit::Px(DRAWER_MIN_WIDTH))
                    .max(PaneLimit::Fraction(DRAWER_MAX_FRACTION))
                    .collapsible(false)
                    .label(Reactive::of(|| strings::text(RESIZE_INSPECTOR)))
                    .first(Children::one(move || pane(model)))
                    .second(Children::one(move || uncovered(model)))
                    .build(),
            )
        },
    )
}

/// Where the drawer leaves the app showing, with a failure's panel centered in it and the stats at its bottom. It claims no pointer itself, so a press there is the app's.
fn uncovered(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Container::new(
        LayoutStyle::column()
            .flex_grow(1.0)
            .padding_all(WORKBENCH_GRID),
        vec![
            build::beside_drawer(model)?,
            spacer()?,
            stats::beside_drawer(model)?,
        ],
    )?))
}

fn pane(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let pane = StyledContainer::new(
        workbench_fill(),
        |_| {
            let tokens = use_workbench_tokens();
            RectStyle::default()
                .with_fill(tokens.panel_background)
                .with_border(Border::uniform(tokens.border_subtle, 1.0))
        },
        vec![header(model)?, sections(model)?],
    )?
    .input_opaque()
    .role(Role::Complementary)
    .a11y_label(|| strings::text(INSPECTOR));
    Ok(box_item(pane))
}

fn header(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let title = Text::declaring(
        || strings::text(INSPECTOR),
        LayoutStyle::new(),
        |text| text.with_font_weight(600),
    )?;
    let inspection = model.inspection;
    let count = Text::declaring(
        move || strings::text_with(NODES, &inspection.nodes().len().to_string()),
        LayoutStyle::new().flex_grow(1.0),
        workbench_muted,
    )?;
    let close = button(
        ButtonProps::props()
            .label(Reactive::of(|| strings::text(CLOSE)))
            .variant(Variant::Ghost)
            .tone(Tone::Ink)
            .on_press(move || model.inspector_open.set(false))
            .build(),
    )?;
    let header = Container::new(
        LayoutStyle::row()
            .flex_shrink(0.0)
            .align_items(AlignItems::CENTER)
            .gap(WORKBENCH_GRID)
            .padding_horizontal(WORKBENCH_GRID * 1.5)
            .padding_vertical(WORKBENCH_GRID / 2.0),
        vec![box_item(title), box_item(count), close],
    )?;
    Ok(box_item(header))
}

/// The inspector's two sections, each a tab holding its panel.
fn sections(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let sections = tabs(
        TabsProps::props()
            .value(model.drawer_tab)
            .label(Reactive::of(|| strings::text(INSPECTOR)))
            .variant(TabsVariant::Line)
            .children(Children::new(move || {
                Ok(vec![
                    tab(TabProps::props()
                        .value(DrawerTab::Components)
                        .label(Reactive::of(|| strings::text(COMPONENTS)))
                        .children(Children::one(move || components(model)))
                        .build())?,
                    tab(TabProps::props()
                        .value(DrawerTab::Accessibility)
                        .label(Reactive::of(|| strings::text(ACCESSIBILITY)))
                        .children(Children::one(move || accessibility_panel(model.inspection)))
                        .build())?,
                ])
            }))
            .build(),
    )?;
    telar::place_item(sections.layout_node(), |style| {
        style.flex_grow(1.0).min_width(0.0).min_height(0.0)
    });
    Ok(sections)
}

fn components(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let inspection = model.inspection;
    let toggles = Container::new(
        LayoutStyle::row()
            .flex_shrink(0.0)
            .padding_horizontal(WORKBENCH_GRID * 1.5)
            .padding_vertical(WORKBENCH_GRID / 2.0),
        vec![inspection_toggles(inspection)?],
    )?;
    Ok(box_item(Container::new(
        workbench_fill(),
        vec![box_item(toggles), inspector_panel(inspection)?],
    )?))
}

fn spacer() -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_grow(1.0),
        Vec::new(),
    )?))
}
