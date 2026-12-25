use std::cell::Cell;
use std::rc::Rc;

use platform_headless::HeadlessWindow;

use super::*;
use crate::app::App;
use crate::app_runtime::LocalApp;

struct Blank;

impl App for Blank {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(
            ui_core::Container::new(layout_core::LayoutStyle::new(), Vec::new())
                .expect("an empty box builds"),
        )
    }
}

/// A runtime with a store of its own, as a hot-reloaded guest links its own copy: what the runner tells it lands there, and its tree is built from what is there.
struct OwnStore {
    app: LocalApp<Blank>,
    factor: Rc<Cell<f32>>,
    built_with: Rc<Cell<Option<f32>>>,
}

impl AppRuntime for OwnStore {
    fn mount(&mut self) -> Box<dyn crate::tree::UiTree> {
        self.built_with.set(Some(self.factor.get()));
        self.app.mount()
    }

    fn clear_color(&self) -> Option<renderer_core::Color> {
        self.app.clear_color()
    }

    fn window_config(&self) -> Option<platform_core::WindowConfig> {
        self.app.window_config()
    }

    fn on_frame(&mut self, ctx: &mut platform_core::AppContext) {
        self.app.on_frame(ctx)
    }

    fn set_surface_scale_factor(&self, factor: f32) {
        self.factor.set(factor);
    }
}

fn handler(app: Box<dyn AppRuntime>) -> AppHandler<HeadlessWindow, ()> {
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        app,
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "scale-factor-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.new_events();
    handler
}

#[test]
fn the_tree_is_built_at_the_windows_scale_factor_and_hears_it_change() {
    let window = HeadlessWindow::with_scale_factor(390, 844, 2.0);
    let (factor, built_with) = (Rc::new(Cell::new(1.0)), Rc::new(Cell::new(None)));
    let mut handler = handler(Box::new(OwnStore {
        app: LocalApp(Blank),
        factor: Rc::clone(&factor),
        built_with: Rc::clone(&built_with),
    }));
    assert!(
        handler.on_resume(&window),
        "precondition: a renderer is built"
    );
    assert_eq!(built_with.get(), Some(2.0));

    handler.on_event(
        Event::ScaleFactorChanged { scale_factor: 3.0 },
        window.now(),
        &window,
    );
    assert_eq!(factor.get(), 3.0, "the window moved to a denser display");
}
