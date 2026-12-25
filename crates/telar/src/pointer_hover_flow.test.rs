//! Whether the pointer can hover reaching an application through the real runner: the headless platform's report in, the store a view follows out.

#[path = "test_common.rs"]
mod common;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use common::FillApp;
use platform_headless::HeadlessPlatform;
use telar::backend::run_with_platform;
use telar::{
    App, AppConfig, AppPathsProvider, Color, LayoutItem, NoPaths, PointerHover, peek_pointer_hover,
};

struct Recorder {
    fill: FillApp,
    hover_at_build: Rc<Cell<Option<PointerHover>>>,
}

impl App for Recorder {
    fn root(&self) -> Box<dyn LayoutItem> {
        self.hover_at_build.set(Some(peek_pointer_hover()));
        self.fill.root()
    }
}

fn hover_at_build(reported: PointerHover) -> Option<PointerHover> {
    let hover_at_build = Rc::new(Cell::new(None));
    let recorder = Recorder {
        fill: FillApp {
            color: Color::from_rgb_u8(1, 2, 3),
        },
        hover_at_build: hover_at_build.clone(),
    };
    run_with_platform::<_, _, ()>(
        HeadlessPlatform::new(8, 8).with_pointer_hover(reported),
        AppConfig::default(),
        Arc::new(NoPaths) as Arc<dyn AppPathsProvider>,
        recorder,
        telar::AppIdentity::new(
            "telar-pointer-hover-test",
            telar::AppId::for_package("telar-pointer-hover-test"),
        ),
    )
    .expect("headless run failed");
    hover_at_build.get()
}

#[test]
fn the_tree_is_built_already_knowing_the_pointer_cannot_hover() {
    assert_eq!(
        hover_at_build(PointerHover::Unavailable),
        Some(PointerHover::Unavailable)
    );
}

#[test]
fn the_tree_is_built_knowing_the_pointer_hovers() {
    assert_eq!(
        hover_at_build(PointerHover::Available),
        Some(PointerHover::Available)
    );
}
