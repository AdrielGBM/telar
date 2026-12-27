use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{BlendMode, LayerMask, TextStyle};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

use super::*;

wasm_bindgen_test_configure!(run_in_browser);

async fn turn() {
    let tick = js_sys::Promise::new(&mut |resolve, _| {
        let _ =
            crate::dom_window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 10);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(tick).await;
}

/// A frame of text in a layer of its own, which takes a buffer the device maps as it makes it.
fn draw(renderer: &mut WebGpuRenderer, generation: u64, opacity: f32) -> Result<(), RendererError> {
    renderer.begin_frame(200, 100, 1.0, generation)?;
    renderer.render_frame(
        &[
            DrawCommand::PushLayer {
                opacity,
                backdrop_blur: None,
                blend: BlendMode::Normal,
                mask: LayerMask::None,
            },
            DrawCommand::Text {
                text: "Programación".into(),
                spans: None,
                rect: Rect::new(0.0, 0.0, 200.0, 40.0),
                style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
            },
            DrawCommand::PopLayer,
        ],
        Some(Color::WHITE),
    )
}

/// Makes every device answer as one the browser took back does, which destroying it from the page does not.
fn refuse_mapped_buffers() {
    js_sys::Function::new_no_args(
        "GPUDevice.prototype.createBuffer = () => { throw new RangeError('createBuffer failed'); };",
    )
    .call0(&wasm_bindgen::JsValue::NULL)
    .unwrap();
}

#[wasm_bindgen_test]
async fn a_page_whose_device_the_browser_takes_away_says_so_and_goes_on() {
    if crate::webgpu_available().await.is_err() {
        return;
    }
    let document = crate::dom_window().document().unwrap();
    let host: web_sys::HtmlElement = document.create_element("div").unwrap().dyn_into().unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let mut renderer = WebGpuRenderer::new(
        crate::canvas_in(&host).unwrap(),
        Default::default(),
        HardwareRendererConfig::default(),
    );
    for generation in 0..500 {
        if draw(&mut renderer, generation, 0.5).is_ok() {
            break;
        }
        turn().await;
    }
    assert_eq!(
        host.text_content().unwrap(),
        "",
        "the canvas is all the page shows while it can be drawn on"
    );

    renderer_hardware::gpu::shared()
        .expect("the renderer opened the device it draws with")
        .device
        .destroy();
    refuse_mapped_buffers();
    for _ in 0..200 {
        if !host.text_content().unwrap().is_empty() {
            break;
        }
        turn().await;
    }
    assert!(
        !host.text_content().unwrap().is_empty(),
        "the page says why it stopped"
    );
    assert!(
        draw(&mut renderer, 501, 0.4).is_ok(),
        "no frame is owed any more"
    );
    host.remove();
}
