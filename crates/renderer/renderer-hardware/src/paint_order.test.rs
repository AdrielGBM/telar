//! Draws that overlap on the GPU show in the order they were painted, however the renderer batches them. Skips when no GPU adapter is available, unless `TELAR_REQUIRE_GPU` says one was expected.

use telar_renderer_hardware::testing::skip_without_gpu;

use std::sync::Arc;

use geometry_core::Rect;
use platform_headless::HeadlessWindow;
use renderer_core::{
    Color, DrawCommand, ImageData, ImageFill, Raster, RectStyle, RenderBackend, TextStyle,
};
use renderer_text::TextShaperConfig;
use telar_renderer_hardware::HardwareRenderer;

const RED: [u8; 4] = [220, 40, 40, 255];
const GREEN: [u8; 4] = [40, 200, 60, 255];

struct Frame {
    pixels: Vec<u8>,
    width: u32,
}

impl Frame {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    fn inked_within(&self, area: Rect) -> usize {
        pixels_in(area)
            .filter(|&(x, y)| self.at(x, y)[0] > 128 && self.at(x, y)[2] > 128)
            .count()
    }
}

fn pixels_in(area: Rect) -> impl Iterator<Item = (u32, u32)> {
    let (x0, y0) = (area.x as u32, area.y as u32);
    let (x1, y1) = (x0 + area.width as u32, y0 + area.height as u32);
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
}

fn gpu(width: u32, height: u32, commands: &[DrawCommand], what: &str) -> Option<Frame> {
    let mut renderer = match pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
        width,
        height,
        None,
        false,
        TextShaperConfig::default(),
        renderer_core::DebugSettings::default(),
    )) {
        Ok(renderer) => renderer,
        Err(e) => {
            skip_without_gpu(what, e);
            return None;
        }
    };
    renderer
        .begin_frame(width, height, 1.0, 1)
        .expect("begin_frame");
    renderer
        .render_frame(commands, Some(Color::BLACK))
        .expect("render_frame");
    Some(Frame {
        pixels: renderer.read_rgba().expect("read_rgba"),
        width,
    })
}

fn text(content: &str, rect: Rect) -> DrawCommand {
    DrawCommand::Text {
        spans: None,
        text: Arc::from(content),
        rect,
        style: Arc::new(TextStyle::new(24.0, Color::WHITE)),
    }
}

fn filled(rect: Rect, rgba: [u8; 4]) -> DrawCommand {
    let [r, g, b, _] = rgba;
    DrawCommand::Rect {
        rect,
        style: Arc::new(RectStyle::filled(Color::from_rgb_u8(r, g, b), 0.0)),
    }
}

fn picture(rgba: [u8; 4]) -> Arc<ImageData> {
    Arc::new(ImageData::from_premultiplied(rgba.to_vec(), 1, 1).expect("one pixel"))
}

fn image(data: &Arc<ImageData>, rect: Rect) -> DrawCommand {
    DrawCommand::Image {
        data: data.clone(),
        rect,
        raster: Raster::Pixel,
        fill: ImageFill::Stretch,
    }
}

#[test]
fn an_opaque_rect_painted_after_text_hides_it() {
    let button = Rect::new(0.0, 0.0, 150.0, 48.0);
    let caption = Rect::new(10.0, 8.0, 120.0, 32.0);
    let panel = Rect::new(4.0, 4.0, 140.0, 40.0);
    let button_and_caption = [filled(button, GREEN), text("Logo", caption)];
    let Some(shown) = gpu(160, 48, &button_and_caption, "text alone") else {
        return;
    };
    assert!(
        shown.inked_within(panel) > 20,
        "the caption draws where the panel will cover it"
    );

    let covered = gpu(
        160,
        48,
        &[&button_and_caption[..], &[filled(panel, RED)]].concat(),
        "text under a rect",
    )
    .expect("an adapter was found");
    for (x, y) in pixels_in(panel) {
        assert_eq!(covered.at(x, y), RED, "({x}, {y}) shows the panel");
    }
}

#[test]
fn every_row_of_a_list_shows_its_label_over_its_background() {
    let rows: Vec<Rect> = (0..6)
        .map(|i| Rect::new(0.0, i as f32 * 40.0, 160.0, 40.0))
        .collect();
    let commands: Vec<DrawCommand> = rows
        .iter()
        .flat_map(|row| {
            [
                filled(*row, GREEN),
                text("Item", Rect::new(row.x + 8.0, row.y + 4.0, 140.0, 32.0)),
            ]
        })
        .collect();
    let Some(frame) = gpu(160, 240, &commands, "list rows") else {
        return;
    };
    for row in rows {
        assert!(
            frame.inked_within(row) > 20,
            "the label shows over the row at y = {}",
            row.y
        );
        assert_eq!(
            frame.at(150, row.y as u32 + 20),
            GREEN,
            "and the row's background around it"
        );
    }
}

#[test]
fn overlapping_pictures_show_in_the_order_they_were_painted() {
    let red = picture(RED);
    let green = picture(GREEN);
    let commands = [
        image(&red, Rect::new(0.0, 0.0, 30.0, 20.0)),
        image(&green, Rect::new(20.0, 0.0, 30.0, 20.0)),
        image(&red, Rect::new(40.0, 0.0, 30.0, 20.0)),
    ];
    let Some(frame) = gpu(80, 20, &commands, "overlapping pictures") else {
        return;
    };
    assert_eq!(frame.at(10, 10), RED);
    assert_eq!(
        frame.at(25, 10),
        GREEN,
        "the green picture over the first red one"
    );
    assert_eq!(frame.at(35, 10), GREEN);
    assert_eq!(
        frame.at(45, 10),
        RED,
        "the second red picture over the green one"
    );
    assert_eq!(frame.at(60, 10), RED);
}

#[test]
fn pictures_apart_from_each_other_all_show() {
    let red = picture(RED);
    let green = picture(GREEN);
    let commands = [
        image(&red, Rect::new(0.0, 0.0, 20.0, 20.0)),
        image(&green, Rect::new(20.0, 0.0, 20.0, 20.0)),
        image(&red, Rect::new(40.0, 0.0, 20.0, 20.0)),
        image(&green, Rect::new(60.0, 0.0, 20.0, 20.0)),
    ];
    let Some(frame) = gpu(80, 20, &commands, "pictures apart") else {
        return;
    };
    assert_eq!(
        [10, 30, 50, 70].map(|x| frame.at(x, 10)),
        [RED, GREEN, RED, GREEN]
    );
}
