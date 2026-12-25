//! Integration test for the headless `Platform` backend: drive a real rsx app end-to-end through `run_with_platform` + `HeadlessPlatform` and assert on the read-back pixels. This exercises the full pipeline (event → reactive → layout → software render → pixels) through the *same* `EventHandler` seam the winit backend uses — the headless backend only swaps the window/loop.

#[path = "test_common.rs"]
mod common;

use std::sync::{Arc, Mutex};

use common::{FillApp, assert_center_rgb};
use platform_headless::{FrameSink, HeadlessPlatform};
use telar::NoPaths;
use telar::backend::run_with_platform;
use telar::{AppConfig, AppPathsProvider, Color};

#[test]
fn headless_renders_fill_color_to_pixels() {
    let (w, h) = (64u32, 48u32);
    let sink: FrameSink = Arc::new(Mutex::new(None));

    let platform = HeadlessPlatform::new(w, h)
        .with_frames(2)
        .capture_into(sink.clone());

    // `()` is the no-op dev overlay — the same one a non-dev desktop build uses.
    run_with_platform::<_, _, ()>(
        platform,
        AppConfig::default(),
        std::sync::Arc::new(NoPaths) as std::sync::Arc<dyn AppPathsProvider>,
        FillApp {
            color: Color::from_rgb_u8(50, 120, 200),
        },
        telar::AppIdentity::new(
            "telar-headless-test",
            telar::AppId::for_package("telar-headless-test"),
        ),
    )
    .expect("headless run failed");

    let pixels = sink.lock().unwrap().take().expect("no frame was captured");
    assert_center_rgb(&pixels, w, h, [50, 120, 200], "single-surface fill");
}
