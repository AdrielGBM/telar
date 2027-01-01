use platform_core::ColorScheme;
use platform_headless::HeadlessWindow;
use renderer_core::Color;
use theme_core::ThemeTokens;

use super::*;
use crate::app::App;
use crate::app_runtime::LocalApp;
use crate::runner::FRAME_BUDGET;

const INK: Color = Color::rgb(0.1, 0.1, 0.12);
const PAPER: Color = Color::rgb(0.96, 0.97, 1.0);

#[derive(Clone)]
struct Over(Color);

impl ThemeTokens for Over {
    fn surface(&self) -> Color {
        self.0
    }
}

/// An app that clears its window to what it is told, and draws a box on its theme's surface.
struct Cleared(Option<Color>);

impl App for Cleared {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let style = layout_core::LayoutStyle::new().width(40.0).height(20.0);
        let boxed = ui_core::Rectangle::new(style, || {
            renderer_core::RectStyle::filled(theme_core::use_theme_tokens().surface(), 0.0)
        });
        ui_core::box_item(boxed.expect("a rectangle builds"))
    }

    fn clear_color(&self) -> Option<Color> {
        self.0
    }
}

fn opened(clear: Option<Color>) -> (AppHandler<HeadlessWindow, ()>, HeadlessWindow) {
    let window = HeadlessWindow::new(120, 80);
    let mut handler = build_app_handler::<HeadlessWindow, ()>(
        Box::new(LocalApp(Cleared(clear))),
        Arc::new(services_core::NoPaths),
        crate::runner::font_config::FontSetup::default(),
        RendererChoice::Software,
        renderer_core::DebugSettings::default(),
        "ground-scheme-test".to_string(),
        SurfaceRenderer::builtin(),
    );
    handler.new_events();
    assert!(
        handler.on_resume(&window),
        "precondition: a renderer is built"
    );
    draw(&mut handler, &window);
    (handler, window)
}

fn draw(handler: &mut AppHandler<HeadlessWindow, ()>, window: &HeadlessWindow) {
    handler.new_events();
    window.clock().advance(FRAME_BUDGET);
    handler.on_redraw(window);
    handler.about_to_wait();
}

/// What the system draws over the app, a phone's clock and icons, has to be read on it: the window hears which ground that is from the first frame, and again as the app is switched between light and dark.
#[test]
fn the_window_is_told_as_the_theme_goes_from_light_to_dark() {
    theme_core::set_theme(Over(PAPER));
    let (mut handler, window) = opened(None);
    assert_eq!(window.ground_scheme(), Some(ColorScheme::Light));

    theme_core::set_theme(Over(INK));
    draw(&mut handler, &window);
    assert_eq!(window.ground_scheme(), Some(ColorScheme::Dark));

    theme_core::set_theme(Over(PAPER));
    draw(&mut handler, &window);
    assert_eq!(window.ground_scheme(), Some(ColorScheme::Light));
}

/// An app that clears its window to a color of its own stands on that one, whatever its theme's surface is, and on the theme's where its own lets it through.
#[test]
fn a_clear_color_is_the_ground_over_the_theme_s_surface() {
    theme_core::set_theme(Over(PAPER));
    let ground_of = |clear| {
        let (_handler, window) = opened(Some(clear));
        window.ground_scheme()
    };
    assert_eq!(ground_of(INK), Some(ColorScheme::Dark));
    assert_eq!(ground_of(Color::TRANSPARENT), Some(ColorScheme::Light));
}
