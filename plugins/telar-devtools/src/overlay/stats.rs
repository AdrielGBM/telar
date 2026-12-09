//! The FPS badge in the corner, and the panel it opens: the frame rate, the frame time, how many components are mounted, which renderer is drawing, and the chords.

use std::rc::Rc;

use telar::Tone;
use telar::{
    Accessible, AlignItems, Container, LayoutError, LayoutItem, LayoutStyle, NodeId, Reactive,
    RectStyle, Role, RwSignal, ShapeStyle, SizeDimension, StyledContainer, Text, box_item,
    children, signal, use_theme_tokens,
};
use telar_components::{KbdProps, TagProps, kbd, tag};

use super::place::Place;
use super::{Model, mounted_while};
use crate::strings::{
    self, DEV, DEVTOOLS, FPS, FRAME_TIME, NODES, RENDERER, RENDERER_STARTING, SHOW_INSPECTOR,
    SHOW_PANEL, SWITCH_RENDERER, TOGGLE_PANEL,
};
use crate::workbench::{
    WORKBENCH_GRID, use_workbench_tokens, workbench_card, workbench_mono, workbench_muted,
};
use crate::{SHOW_INSPECTOR_CHORD, SHOW_PANEL_CHORD, SWITCH_RENDERER_CHORD};

const PANEL_WIDTH: f32 = 248.0;
const FPS_SIZE: f32 = 20.0;

/// In a corner of the app's window while the inspector is closed; with it open the stats live in the room the drawer leaves ([`beside_drawer`]), so neither covers the other.
pub(super) fn corner(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    placed(model, move || !model.inspector_open.get())
}

/// The stats in a corner of the area right of the inspector drawer, where they stand beside the drawer rather than over it.
pub(super) fn beside_drawer(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    placed(model, move || model.inspector_open.get())
}

/// The stats over the whole of the box they are declared in, while `shown` says so, standing in the corner of it [`Place`] puts them in.
fn placed(
    model: Model,
    shown: impl Fn() -> bool + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let room = signal(None);
    let room_box = mounted_while(LayoutStyle::new().absolute_fill(), shown, move || {
        cluster(model, room)
    })?;
    room.set(Some(room_box.layout_node()));
    Ok(room_box)
}

/// The badge, the panel it opens and the build's indicator, the badge nearest the corner they stand in and the others stacked away from it.
fn cluster(
    model: Model,
    room: RwSignal<Option<NodeId>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let badge_node = signal(None);
    let place = Place::new(model, room, badge_node);
    let badge = fps_badge(model, &place)?;
    badge_node.set(Some(badge.layout_node()));
    let stacked = |top: bool| {
        let shown = Rc::clone(&place);
        let aligned = Rc::clone(&place);
        mounted_while(
            LayoutStyle::column(),
            move || shown.stand().corner.top() == top,
            move || stack(model, top, Rc::clone(&aligned)),
        )
    };
    let status = Container::new(LayoutStyle::new().absolute_fill(), Vec::new())?
        .input_transparent()
        .role(Role::Status)
        .announces({
            let place = Rc::clone(&place);
            move || place.said()
        });
    let cluster = StyledContainer::new(
        LayoutStyle::column(),
        |_| RectStyle::default(),
        vec![stacked(false)?, badge, stacked(true)?, box_item(status)],
    )?
    .styled_by({
        let place = Rc::clone(&place);
        move || place.style()
    })
    .with_transform(move |_| place.shift());
    Ok(box_item(cluster))
}

/// The build's indicator and the panel, the panel nearest the badge: above it in a corner at the bottom, and below it in one at the top.
fn stack(model: Model, top: bool, place: Rc<Place>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let panel = mounted_while(
        LayoutStyle::new(),
        move || model.panel_open.get(),
        move || panel(model),
    )?;
    let mut items = vec![super::build::indicator(model)?, panel];
    if top {
        items.reverse();
    }
    let spaced = move || {
        let style = LayoutStyle::column().gap(WORKBENCH_GRID / 2.0);
        let style = match top {
            true => style.padding_top(WORKBENCH_GRID / 2.0),
            false => style.padding_bottom(WORKBENCH_GRID / 2.0),
        };
        match place.stand().corner.left() {
            true => style.align_items(AlignItems::FLEX_START),
            false => style.align_items(AlignItems::FLEX_END),
        }
    };
    let stack = Container::new(LayoutStyle::column(), items)?.styled_by(spaced);
    Ok(box_item(stack))
}

fn fps_badge(model: Model, place: &Rc<Place>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let tag = tag(TagProps::props()
        .label(Reactive::of(|| strings::text(DEV)))
        .tone(Tone::Success)
        .build())?;
    let fps = Text::declaring(
        move || fps_label(model),
        LayoutStyle::new(),
        |text| workbench_mono(text).with_font_weight(600),
    )?;
    let pill = StyledContainer::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(WORKBENCH_GRID * 0.75)
            .padding_vertical(WORKBENCH_GRID / 2.0)
            .padding_horizontal(WORKBENCH_GRID * 0.75),
        |_| {
            let tokens = use_workbench_tokens();
            workbench_card().with_fill(tokens.panel_background)
        },
        vec![tag, box_item(fps)],
    )?
    .hover_style(|_| workbench_card().with_fill(use_theme_tokens().surface_alt()))
    .input_opaque()
    .stop(Role::Button)
    .toggled(move || model.panel_open.get())
    .a11y_label(|| strings::text(TOGGLE_PANEL))
    .described({
        let place = Rc::clone(place);
        move || Some(place.description())
    })
    .on_press(move || model.panel_open.toggle())
    .drag_threshold(telar::DRAG_THRESHOLD)
    .on_drag({
        let place = Rc::clone(place);
        move |_x, _y| place.drag()
    })
    .on_drag_end({
        let place = Rc::clone(place);
        move |_x, _y| place.let_go()
    })
    .consumes_keys(Place::kept_keys)
    .on_key({
        let place = Rc::clone(place);
        move |key: &telar::Key| place.key(key)
    });
    Ok(box_item(pill))
}

fn fps_label(model: Model) -> String {
    strings::text_with(FPS, &model.reading.get().fps.to_string())
}

fn panel(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let title = Text::declaring(
        || strings::text(DEVTOOLS),
        LayoutStyle::new(),
        |text| text.with_font_weight(600),
    )?;
    let fps = Text::declaring(
        move || fps_label(model),
        LayoutStyle::new(),
        |text| {
            text.with_font_size(FPS_SIZE)
                .with_font_weight(600)
                .with_color(use_theme_tokens().success())
        },
    )?;
    let timing = Text::declaring(
        move || {
            let millis = format!("{:.1}", model.reading.get().frame_millis);
            let nodes = model.inspection.nodes.with(|nodes| nodes.len()).to_string();
            format!(
                "{} · {}",
                strings::text_with(FRAME_TIME, &millis),
                strings::text_with(NODES, &nodes)
            )
        },
        LayoutStyle::new(),
        workbench_muted,
    )?;
    let renderer = row(children![
        Text::declaring(
            || strings::text(RENDERER),
            LayoutStyle::new(),
            workbench_muted,
        )?,
        Text::declaring(
            move || {
                model
                    .renderer
                    .get()
                    .unwrap_or_else(|| strings::text(RENDERER_STARTING))
            },
            LayoutStyle::new(),
            workbench_mono,
        )?
    ])?;
    let items = vec![
        box_item(title),
        box_item(fps),
        box_item(timing),
        renderer,
        divider()?,
        chord(SWITCH_RENDERER_CHORD, SWITCH_RENDERER)?,
        chord(SHOW_INSPECTOR_CHORD, SHOW_INSPECTOR)?,
        chord(SHOW_PANEL_CHORD, SHOW_PANEL)?,
    ];
    let panel = StyledContainer::new(
        LayoutStyle::column()
            .width(PANEL_WIDTH)
            .max_width(SizeDimension::Percent(1.0))
            .gap(WORKBENCH_GRID)
            .padding_all(WORKBENCH_GRID * 1.5),
        |_| workbench_card().with_fill(use_workbench_tokens().panel_background),
        items,
    )?
    .input_opaque()
    .role(Role::Section)
    .a11y_label(|| strings::text(DEVTOOLS));
    Ok(box_item(panel))
}

fn chord(keys: &'static str, action: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    row(vec![
        kbd(KbdProps::props().chord(keys).build())?,
        box_item(Text::declaring(
            move || strings::text(action),
            LayoutStyle::new(),
            workbench_muted,
        )?),
    ])
}

fn row(items: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let row = Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(WORKBENCH_GRID),
        items,
    )?;
    Ok(box_item(row))
}

fn divider() -> Result<Box<dyn LayoutItem>, LayoutError> {
    let line = StyledContainer::new(
        LayoutStyle::new().height(1.0).flex_shrink(0.0),
        |_| RectStyle::default().with_fill(use_workbench_tokens().border_subtle),
        Vec::new(),
    )?;
    Ok(box_item(line))
}
