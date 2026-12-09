//! Visual harness for the `Input` primitive: builds a focused text field (a bordered box wrapping an `Input`), lays it out, taps it to focus, and renders the flattened scene headless to `TELAR_VISUAL_OUT`. No-op without the env var (so it never gates CI). Run: TELAR_VISUAL_OUT=/tmp/input.png cargo test -p renderer-software --test input_visual -- --nocapture

#[path = "test_common.rs"]
mod common;

use layout_core::{AlignItems, AvailableSpace, JustifyContent, LayoutStyle};
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use platform_headless::HeadlessWindow;
use reactive_core::signal;
use renderer_core::{Border, BorderRadius, Color, RectStyle, RenderBackend, ShapeStyle, TextStyle};
use telar_renderer_software::{SoftwareRenderer, SoftwareRendererConfig};
use ui_core::{
    Container, Input, LayoutItem, Lines, Overlay, StyledContainer, Text, box_item, box_transform,
    compute_layout, new_container, reset_layout_runtime,
};
use ui_tree::ComponentList;

#[test]
#[ignore = "PNG-dump utility, not a regression test: run it explicitly with TELAR_VISUAL_OUT set"]
fn input_visual_png() {
    let out = std::env::var("TELAR_VISUAL_OUT").expect("set TELAR_VISUAL_OUT to the path to write");

    let (w, h) = (520u32, 160u32);
    let ink = Color::from_rgb_u8(230, 232, 240);
    reset_layout_runtime();
    common::open_text_metrics();

    let value = signal("Hello, rsx".to_string());
    let input = Input::new(
        value,
        Lines::One,
        LayoutStyle::new().width(260.0).height(22.0),
        move || TextStyle::new(16.0, ink),
    )
    .unwrap();
    let field = StyledContainer::new(
        LayoutStyle::new()
            .flex_column()
            .width(300.0)
            .height(46.0)
            .padding_all(12.0),
        |_r| {
            RectStyle::default()
                .with_fill(Color::from_rgb_u8(30, 33, 40))
                .with_border(Border::uniform(Color::from_rgb_u8(90, 130, 246), 1.5))
                .with_radius(BorderRadius::all(8.0))
        },
        vec![box_item(input)],
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(w as f32)
            .height(h as f32)
            .padding_all(40.0),
        &[field.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(w as f32),
        AvailableSpace::Definite(h as f32),
    )
    .unwrap();

    let mut list = ComponentList::new(RootHolder { field });
    let tap = |x: f64, y: f64, pressed: bool| {
        if pressed {
            Event::PointerPressed {
                x,
                y,
                button: PointerButton::Primary,
                source: PointerSource::Mouse,
                count: None,
            }
        } else {
            Event::PointerReleased {
                x,
                y,
                button: PointerButton::Primary,
                source: PointerSource::Mouse,
                delivery: Delivery::Direct,
            }
        }
    };
    list.on_event(&tap(70.0, 60.0, true));
    list.on_event(&tap(70.0, 60.0, false));

    let cmds = list.commands();
    let mut r = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        w,
        h,
        SoftwareRendererConfig::default(),
    );
    r.begin_frame(w, h, 1.0, 0).unwrap();
    r.render_frame(cmds.as_slice(), Some(Color::from_rgb_u8(20, 22, 28)))
        .unwrap();
    let rgba = r.read_rgba().expect("pixmap exists after a frame");
    common::save_png(&out, w, h, rgba);
}

#[test]
#[ignore = "PNG-dump utility, not a regression test: run it explicitly with TELAR_SLIDER_OUT set"]
fn slider_visual_png() {
    let out = std::env::var("TELAR_SLIDER_OUT").expect("set TELAR_SLIDER_OUT to the path to write");

    let (w, h) = (360u32, 120u32);
    reset_layout_runtime();
    common::open_text_metrics();

    let value = 0.4f32;
    let thumb = StyledContainer::new(
        LayoutStyle::new().width(16.0).height(16.0),
        |_r| {
            RectStyle::default()
                .with_fill(Color::from_rgb_u8(90, 130, 246))
                .with_radius(BorderRadius::all(8.0))
        },
        vec![],
    )
    .unwrap()
    .with_transform(move |r| box_transform(r, 0.0, 1.0, 1.0, value * 264.0, 0.0));
    let track = StyledContainer::new(
        LayoutStyle::new().flex_column().width(280.0).height(16.0),
        |_r| {
            RectStyle::default()
                .with_fill(Color::from_rgb_u8(45, 49, 58))
                .with_radius(BorderRadius::all(8.0))
        },
        vec![box_item(thumb)],
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(w as f32)
            .height(h as f32)
            .padding_all(40.0),
        &[track.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(w as f32),
        AvailableSpace::Definite(h as f32),
    )
    .unwrap();

    let list = ComponentList::new(RootHolder { field: track });
    let cmds = list.commands();
    let mut r = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        w,
        h,
        SoftwareRendererConfig::default(),
    );
    r.begin_frame(w, h, 1.0, 0).unwrap();
    r.render_frame(cmds.as_slice(), Some(Color::from_rgb_u8(20, 22, 28)))
        .unwrap();
    let rgba = r.read_rgba().expect("pixmap exists after a frame");
    common::save_png(&out, w, h, rgba);
}

#[test]
#[ignore = "PNG-dump utility, not a regression test: run it explicitly with TELAR_OVERLAY_OUT set"]
fn overlay_visual_png() {
    let out =
        std::env::var("TELAR_OVERLAY_OUT").expect("set TELAR_OVERLAY_OUT to the path to write");

    let (w, h) = (420u32, 260u32);
    let ink = Color::from_rgb_u8(230, 232, 240);
    reset_layout_runtime();
    ui_core::set_surface_size(geometry_core::Size::new(w as f32, h as f32));
    common::open_text_metrics();

    let label = Text::new(
        || "Page content behind".to_string(),
        LayoutStyle::new().height(20.0),
        move || TextStyle::new(15.0, ink),
    )
    .unwrap();
    let page = StyledContainer::new(
        LayoutStyle::new()
            .flex_column()
            .width(w as f32)
            .height(h as f32)
            .padding_all(20.0),
        |_r| RectStyle::default().with_fill(Color::from_rgb_u8(32, 36, 44)),
        vec![box_item(label)],
    )
    .unwrap();

    let dialog_label = Text::new(
        || "Overlay on top".to_string(),
        LayoutStyle::new().height(22.0),
        move || TextStyle::new(17.0, ink),
    )
    .unwrap();
    let dialog = StyledContainer::new(
        LayoutStyle::new()
            .flex_column()
            .width(220.0)
            .height(90.0)
            .padding_all(20.0),
        |_r| {
            RectStyle::default()
                .with_fill(Color::from_rgb_u8(60, 66, 82))
                .with_border(Border::uniform(Color::from_rgb_u8(90, 130, 246), 1.5))
                .with_radius(BorderRadius::all(10.0))
        },
        vec![box_item(dialog_label)],
    )
    .unwrap();

    // The overlay fills the surface whatever box it is declared beside, so its dialog centers on the surface rather than in the wrapper.
    let wrapper = Container::new(LayoutStyle::new().flex_column(), vec![box_item(page)]).unwrap();
    compute_layout(
        wrapper.layout_node(),
        AvailableSpace::Definite(w as f32),
        AvailableSpace::Definite(h as f32),
    )
    .unwrap();

    let overlay = Overlay::new(
        LayoutStyle::new()
            .flex_column()
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER),
        || Ok(vec![box_item(dialog)]),
    )
    .unwrap();
    ui_core::relayout_if_dirty();

    let list = ComponentList::new(OverlayRoot { wrapper, overlay });
    let cmds = list.commands();
    let mut r = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        w,
        h,
        SoftwareRendererConfig::default(),
    );
    r.begin_frame(w, h, 1.0, 0).unwrap();
    r.render_frame(cmds.as_slice(), Some(Color::from_rgb_u8(20, 22, 28)))
        .unwrap();
    let rgba = r.read_rgba().expect("pixmap exists after a frame");
    common::save_png(&out, w, h, rgba);
}

// The overlay's content is a root of its own laid out against the surface, so it is rendered here purely by referencing its view.
struct OverlayRoot {
    wrapper: Container,
    overlay: Overlay,
}
impl ui_tree::Component for OverlayRoot {
    fn view(&self) -> ui_tree::RenderNode {
        ui_tree::RenderNode::group([self.wrapper.view(), self.overlay.view()])
    }
}

// `ComponentList` needs a single root.
struct RootHolder {
    field: StyledContainer,
}
impl ui_tree::Component for RootHolder {
    fn view(&self) -> ui_tree::RenderNode {
        self.field.view()
    }
    fn on_event(&mut self, event: &Event) -> ui_tree::EventResult {
        self.field.on_event(event)
    }
}
