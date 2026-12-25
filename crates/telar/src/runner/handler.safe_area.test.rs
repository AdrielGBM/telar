use std::cell::Cell;
use std::rc::Rc;

use geometry_core::Insets;
use platform_headless::HeadlessWindow;

use super::*;
use crate::app::App;
use crate::app_runtime::LocalApp;

const NOTCHED: Insets = Insets::new(47.0, 0.0, 34.0, 0.0);

struct Blank;

impl App for Blank {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(
            ui_core::Container::new(layout_core::LayoutStyle::new(), Vec::new())
                .expect("an empty box builds"),
        )
    }
}

/// A runtime with a safe-area store of its own, as a hot-reloaded guest links its own copy of the store: what the runner tells it lands there, and its tree is built from what is there.
struct OwnStore {
    app: LocalApp<Blank>,
    safe_area: Cell<Insets>,
    built_with: Rc<Cell<Option<Insets>>>,
}

impl AppRuntime for OwnStore {
    fn mount(&mut self) -> Box<dyn crate::tree::UiTree> {
        self.built_with.set(Some(self.safe_area.get()));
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

    fn set_safe_area_insets(&self, insets: Insets) {
        self.safe_area.set(insets);
    }
}

fn own_store(built_with: &Rc<Cell<Option<Insets>>>) -> Box<dyn AppRuntime> {
    Box::new(OwnStore {
        app: LocalApp(Blank),
        safe_area: Cell::new(Insets::default()),
        built_with: Rc::clone(built_with),
    })
}

fn handler(app: Box<dyn AppRuntime>) -> AppHandler<HeadlessWindow, ()> {
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        app,
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "safe-area-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.new_events();
    handler
}

fn report_notched(handler: &mut AppHandler<HeadlessWindow, ()>, window: &HeadlessWindow) {
    handler.on_event(
        Event::SafeAreaChanged { insets: NOTCHED },
        window.now(),
        window,
    );
}

#[test]
fn insets_reported_before_the_first_tree_are_the_ones_it_is_built_with() {
    let window = HeadlessWindow::new(390, 844);
    let built_with = Rc::new(Cell::new(None));
    let mut handler = handler(own_store(&built_with));
    report_notched(&mut handler, &window);
    assert!(
        handler.on_resume(&window),
        "precondition: a renderer is built"
    );
    assert_eq!(built_with.get(), Some(NOTCHED));
}

/// A reloaded guest starts with a store that knows no insets: without the ones last reported handed over as it mounts, its overlays sit under the notch until the system reports again.
#[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
#[test]
fn a_runtime_swapped_in_by_a_reload_is_built_with_the_insets_already_reported() {
    let window = HeadlessWindow::new(390, 844);
    let first = Rc::new(Cell::new(None));
    let mut handler = handler(own_store(&first));
    assert!(
        handler.on_resume(&window),
        "precondition: a renderer is built"
    );
    report_notched(&mut handler, &window);

    let reloaded = Rc::new(Cell::new(None));
    handler.swap_app(own_store(&reloaded), &window);
    assert_eq!(reloaded.get(), Some(NOTCHED));
}
