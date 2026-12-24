//! End-to-end headless check for the `overlay` modal fix: builds a red background covered by a blue overlay scrim, renders the real widget tree, and confirms (1) the overlay draws on top (compose still hoists it), and (2) a tap at the center reaches the scrim and is blocked from the background behind it (priority pointer routing). Runs in CI without an env var; pass `TELAR_VISUAL_OUT` to also dump a PNG.

#[path = "test_common.rs"]
mod common;

use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use platform_headless::HeadlessWindow;
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, RectStyle, RenderBackend, ShapeStyle};
use telar_renderer_software::{SoftwareRenderer, SoftwareRendererConfig};
use ui_core::{LayoutItem, Overlay, StyledContainer, compute_layout, reset_layout_runtime};
use ui_tree::ComponentList;

fn filled(rgb: (u8, u8, u8), flag: RwSignal<bool>) -> StyledContainer {
    let fill = Color::from_rgb_u8(rgb.0, rgb.1, rgb.2);
    StyledContainer::new(
        LayoutStyle::new().width(200.0).height(200.0),
        move |_r| RectStyle::default().with_fill(fill),
        vec![],
    )
    .unwrap()
    .on_press(move |_| flag.set(true))
}

fn press(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}
fn release(x: f64, y: f64) -> Event {
    Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

#[test]
fn overlay_draws_on_top_and_captures_the_tap() {
    let (w, h) = (200u32, 200u32);
    reset_layout_runtime();
    ui_core::set_surface_size(geometry_core::Size::new(w as f32, h as f32));

    let bg_clicked = signal(false);
    let overlay_clicked = signal(false);

    let background = filled((200, 60, 60), bg_clicked); // red
    let scrim = filled((60, 60, 200), overlay_clicked); // blue
    let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(scrim)])).unwrap();

    let root = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(200.0),
        |_r| RectStyle::default(),
        vec![Box::new(background), Box::new(overlay)],
    )
    .unwrap();
    let root_node = root.layout_node();
    compute_layout(
        root_node,
        AvailableSpace::Definite(w as f32),
        AvailableSpace::Definite(h as f32),
    )
    .unwrap();

    ui_core::relayout_if_dirty();

    let mut tree = ComponentList::new(root);

    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        w,
        h,
        SoftwareRendererConfig::default(),
    );
    renderer.begin_frame(w, h, 1.0, 0).unwrap();
    renderer
        .render_frame(&tree.commands(), Some(Color::BLACK))
        .unwrap();
    let rgba = renderer.read_rgba().expect("pixmap exists after a frame");
    common::save_png_if_requested("TELAR_VISUAL_OUT", w, h, rgba);

    let center = (((h / 2) * w + w / 2) * 4) as usize;
    let (r, _g, b) = (rgba[center], rgba[center + 1], rgba[center + 2]);
    assert!(
        b > 150 && r < 120,
        "overlay scrim must be drawn on top of the background (got r={r} b={b})"
    );

    // Mirrors the runner: the overlay registry first, then the tree only if nothing consumed it.
    let mut route = |event: &Event| {
        if ui_tree::dispatch_overlays(event) == ui_tree::EventResult::Ignored {
            tree.on_event(event);
        }
    };
    route(&press(100.0, 100.0));
    route(&release(100.0, 100.0));
    assert!(
        overlay_clicked.get(),
        "the tap must reach the overlay scrim"
    );
    assert!(
        !bg_clicked.get(),
        "the overlay must block the tap from the background behind it"
    );
}
