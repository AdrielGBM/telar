use std::collections::BTreeMap;

use platform_core::ColorScheme;
use telar_protocol::{Preferences, PrerenderState, STATE_VERSION, Surface};

use super::Hydration;

/// The state the browser half is tested reading (`platform-web`'s `served.test.rs`).
const READ_BY_THE_BROWSER: &str =
    include_str!("../../../platform/platform-web/src/served_state_fixture.json");

#[test]
fn the_client_reads_the_format_the_packager_writes() {
    let written = PrerenderState {
        version: STATE_VERSION,
        location: Some("/es/proyectos".to_string()),
        locale: Some(crate::locale_tag!("es")),
        preferences: Preferences {
            color_scheme: Some(ColorScheme::Dark),
            reduced_motion: Some(true),
            high_contrast: None,
            locales: vec![crate::locale_tag!("es-CL"), crate::locale_tag!("en")],
            regional: "fw-sun-hc-c12".parse().unwrap(),
        },
        surface: Surface {
            width: 1280,
            height: 800,
        },
        signals: BTreeMap::from([
            ("site::visits".to_string(), "3".to_string()),
            ("@telar/theme.scheme".to_string(), "system".to_string()),
        ]),
    };
    let read: serde_json::Value = serde_json::from_str(READ_BY_THE_BROWSER).unwrap();
    assert_eq!(serde_json::to_value(&written).unwrap(), read);
}

#[test]
fn a_state_in_another_format_builds_from_nothing() {
    let state = |version| {
        Hydration::new(
            version,
            platform_core::SystemPreferences::default(),
            (1280, 800),
            None,
            Vec::new(),
        )
    };
    assert!(state(STATE_VERSION).is_some());
    assert!(state(STATE_VERSION + 1).is_none());
}

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;

/// An app whose tree is shaped by the scheme it is first built under, with a keyed signal and an entrance animation.
struct Shaped;

impl crate::app::App for Shaped {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let visits = crate::hot_signal("hydration::visits", 3u32);
        let entrance = motion_core::Animated::new(
            0.0f32,
            motion_core::tween(
                std::time::Duration::from_millis(400),
                motion_core::Easing::Linear,
            ),
        );
        entrance.retarget(1.0);
        let mut children: Vec<Box<dyn ui_core::LayoutItem>> = Vec::new();
        if preferences_core::use_color_scheme() == Some(ColorScheme::Dark) {
            let banner = ui_core::Container::new(layout_core::LayoutStyle::new(), Vec::new())
                .unwrap()
                .role(renderer_core::Role::Banner);
            children.push(Box::new(banner));
        }
        let line = ui_core::Text::new(
            move || format!("visits {} at {}", visits.get(), entrance.get()),
            layout_core::LayoutStyle::new(),
            || renderer_core::TextStyle::new(16.0, renderer_core::Color::BLACK),
        )
        .unwrap();
        children.push(Box::new(line));
        let main = ui_core::Container::new(layout_core::LayoutStyle::new().flex_column(), children)
            .unwrap()
            .role(renderer_core::Role::Main);
        Box::new(main)
    }

    fn clear_color(&self) -> Option<renderer_core::Color> {
        match preferences_core::use_color_scheme() {
            Some(ColorScheme::Dark) => Some(renderer_core::Color::BLACK),
            _ => Some(renderer_core::Color::WHITE),
        }
    }
}

fn main_id(commands: &[renderer_core::DrawCommand]) -> Option<u64> {
    commands.iter().find_map(|command| match command {
        renderer_core::DrawCommand::PushElement { element }
            if element.semantics.role == renderer_core::Role::Main =>
        {
            Some(element.id.0)
        }
        _ => None,
    })
}

fn texts(commands: &[renderer_core::DrawCommand]) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            renderer_core::DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

/// How many editions were asked for.
static EDITIONS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[derive(Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
struct Edition;

impl remote_core::Fetch for Edition {
    type Data = u32;
    type Error = std::convert::Infallible;

    async fn fetch(self) -> Result<u32, std::convert::Infallible> {
        reactive_core::wait(std::time::Duration::from_millis(20)).await;
        Ok(EDITIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1)
    }

    fn policy() -> remote_core::Policy<Self> {
        remote_core::Policy::new().keep(remote_core::Keep::named("edition", 1).in_pages())
    }
}

/// An app with a box more once its edition is there.
struct Paper;

impl crate::app::App for Paper {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        let edition = remote_core::remote(|| Edition);
        let mut children: Vec<Box<dyn ui_core::LayoutItem>> = Vec::new();
        if reactive_core::untrack(|| edition.data()).is_some() {
            let banner = ui_core::Container::new(layout_core::LayoutStyle::new(), Vec::new());
            children.push(Box::new(banner.unwrap()));
        }
        let line = ui_core::Text::new(
            move || format!("edition {:?}", edition.data()),
            layout_core::LayoutStyle::new(),
            || renderer_core::TextStyle::new(16.0, renderer_core::Color::BLACK),
        );
        children.push(Box::new(line.unwrap()));
        let main = ui_core::Container::new(layout_core::LayoutStyle::new(), children).unwrap();
        Box::new(main.role(renderer_core::Role::Main))
    }
}

fn paper_identity() -> crate::AppIdentity {
    let name = "telar-hydration-paper-test";
    crate::AppIdentity::new(name, crate::AppId::for_package(name))
}

#[test]
fn the_first_tree_has_the_data_the_page_was_written_with_and_asks_for_it_after() {
    let state = std::thread::spawn(|| {
        let request = telar_protocol::PrerenderRequest {
            out: std::env::temp_dir().join("telar-hydration-paper.json"),
            page: telar_protocol::PageRequest::At {
                location: telar_protocol::PageLocation::root(),
            },
            surface: Surface {
                width: WIDTH,
                height: HEIGHT,
            },
            preferences: Preferences::default(),
            base: "/".to_string(),
            wait: 10,
            views: None,
        };
        let config = crate::app_config::AppConfig::default();
        let page = crate::runner::prerender_page(config, Paper, paper_identity(), &request);
        assert!(
            page.document.markup.contains("edition Some(1)"),
            "{}",
            page.document.markup
        );
        page.state
    })
    .join()
    .expect("the page is written");
    let hydration = Hydration::new(
        state.version,
        platform_core::SystemPreferences::default(),
        (state.surface.width, state.surface.height),
        state.locale,
        state.signals.into_iter().collect(),
    )
    .expect("a state this client reads");

    let recording = renderer_record::Recording::new();
    super::super::generic::run_on_platform::<_, Paper, ()>(
        platform_headless::HeadlessPlatform::new(WIDTH, HEIGHT)
            .as_document()
            .with_location([platform_core::Location::root()])
            .with_frames(6),
        crate::app_config::AppConfig::default(),
        std::sync::Arc::new(services_core::NoPaths),
        Paper,
        paper_identity(),
        super::super::host::SurfaceRenderer::installed(renderer_record::RecordingFactory::new(
            recording.clone(),
            std::sync::Arc::new(renderer_text::ShaperMetrics),
        )),
        None,
        Some(hydration),
    )
    .expect("headless run failed");
    let shown: Vec<_> = recording
        .frames()
        .iter()
        .flat_map(|frame| texts(&frame.commands))
        .collect();
    assert_eq!(shown.first().map(String::as_str), Some("edition Some(1)"));
    assert_eq!(shown.last().map(String::as_str), Some("edition Some(2)"));
}

#[test]
fn the_first_tree_is_built_from_the_page_and_then_follows_the_browser() {
    let request = telar_protocol::PrerenderRequest {
        out: std::env::temp_dir().join("telar-hydration-flow.json"),
        page: telar_protocol::PageRequest::At {
            location: telar_protocol::PageLocation::root(),
        },
        surface: Surface {
            width: WIDTH,
            height: HEIGHT,
        },
        preferences: Preferences {
            color_scheme: Some(ColorScheme::Dark),
            ..Preferences::default()
        },
        base: "/".to_string(),
        wait: 0,
        views: None,
    };
    let page = crate::runner::prerender_page(
        crate::app_config::AppConfig::default(),
        Shaped,
        crate::AppIdentity::new(
            "telar-hydration-test",
            crate::AppId::for_package("telar-hydration-test"),
        ),
        &request,
    );
    let written_main = page
        .document
        .markup
        .split("<main data-telar-id=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next()?.parse::<u64>().ok())
        .expect("the page has its main box");
    let mut state = page.state.clone();
    state
        .signals
        .insert("hydration::visits".to_string(), "7".to_string());
    let hydration = Hydration::new(
        state.version,
        platform_core::SystemPreferences {
            color_scheme: Some(ColorScheme::Dark),
            ..platform_core::SystemPreferences::default()
        },
        (state.surface.width, state.surface.height),
        state.locale,
        state.signals.into_iter().collect(),
    )
    .expect("a state this client reads");

    let recording = renderer_record::Recording::new();
    super::super::generic::run_on_platform::<_, Shaped, ()>(
        platform_headless::HeadlessPlatform::new(WIDTH, HEIGHT)
            .as_document()
            .with_location([platform_core::Location::root()])
            .with_system_preferences(platform_core::SystemPreferences {
                color_scheme: Some(ColorScheme::Light),
                ..platform_core::SystemPreferences::default()
            })
            .with_frames(2),
        crate::app_config::AppConfig::default(),
        std::sync::Arc::new(services_core::NoPaths),
        Shaped,
        crate::AppIdentity::new(
            "telar-hydration-test",
            crate::AppId::for_package("telar-hydration-test"),
        ),
        super::super::host::SurfaceRenderer::installed(renderer_record::RecordingFactory::new(
            recording.clone(),
            std::sync::Arc::new(renderer_text::ShaperMetrics),
        )),
        None,
        Some(hydration),
    )
    .expect("headless run failed");

    let first = recording
        .frames()
        .into_iter()
        .next()
        .expect("a first frame");
    assert_eq!(
        main_id(&first.commands),
        Some(written_main),
        "built under the scheme the page assumed, the tree opens the nodes the page names"
    );
    assert_eq!(
        first.clear,
        Some(renderer_core::Color::WHITE),
        "the scheme this browser reports arrives before the first frame"
    );
    assert_eq!(
        texts(&first.commands),
        ["visits 7 at 1"],
        "the keyed signal is the page's and the entrance has already played"
    );
}

/// A theme of one color.
#[derive(Clone)]
struct Ink(renderer_core::Color);

impl theme_core::ThemeTokens for Ink {
    fn primary(&self) -> renderer_core::Color {
        self.0
    }
}

/// An app in a theme of its own, with a sidebar where there is room for one and a menu where there is not. Its title is as large as the surface is wide, in a theme that follows the scheme as what stands behind it does.
struct Adapting;

fn line(words: &'static str, size: impl Fn() -> f32 + 'static) -> Box<dyn ui_core::LayoutItem> {
    let style =
        move || renderer_core::TextStyle::new(size(), theme_core::use_theme_tokens().primary());
    let layout = layout_core::LayoutStyle::new();
    Box::new(ui_core::Text::new(move || words.to_string(), layout, style).unwrap())
}

impl crate::app::App for Adapting {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        ui_core::reset_layout_runtime();
        theme_core::set_theme(Ink(renderer_core::Color::rgb(1.0, 0.0, 0.0)));
        let titled = theme_core::follow_theme(|| match theme_core::use_resolved_scheme() {
            ColorScheme::Dark => Ink(renderer_core::Color::WHITE),
            ColorScheme::Light => Ink(renderer_core::Color::BLACK),
        });
        let title = ui_core::provide_theme(titled, || {
            Ok(line("Welcome", || ui_core::use_surface_width() / 10.0))
        });
        let side = ui_core::Region::new(
            layout_core::LayoutStyle::new(),
            || ui_core::use_surface_width() >= 600.0,
            |is_wide| Ok(line(if is_wide { "Sidebar" } else { "Menu" }, || 16.0)),
        );
        let children: Vec<Box<dyn ui_core::LayoutItem>> =
            vec![Box::new(side.unwrap()), Box::new(title.unwrap())];
        let main = ui_core::Container::new(layout_core::LayoutStyle::new().flex_column(), children);
        Box::new(main.unwrap().role(renderer_core::Role::Main))
    }

    fn clear_color(&self) -> Option<renderer_core::Color> {
        Shaped.clear_color()
    }
}

#[test]
fn what_a_page_is_written_for_another_reader_is_what_their_first_frame_shows() {
    let narrow = Surface {
        width: 390,
        height: HEIGHT,
    };
    let identity = || {
        let name = "telar-hydration-adapting-test";
        crate::AppIdentity::new(name, crate::AppId::for_package(name))
    };
    let preferring = |scheme| Preferences {
        color_scheme: Some(scheme),
        ..Preferences::default()
    };
    let request = telar_protocol::PrerenderRequest {
        out: std::env::temp_dir().join("telar-hydration-adapting.json"),
        page: telar_protocol::PageRequest::At {
            location: telar_protocol::PageLocation::root(),
        },
        surface: Surface {
            width: 1280,
            height: HEIGHT,
        },
        preferences: preferring(ColorScheme::Light),
        base: "/".to_string(),
        wait: 0,
        views: None,
    };
    let in_a_process_of_its_own = |work: Box<dyn FnOnce() -> String + Send>| {
        std::thread::spawn(work).join().expect("the app ran")
    };
    let asked = request.clone();
    let state = in_a_process_of_its_own(Box::new(move || {
        let config = crate::app_config::AppConfig::default();
        let page = crate::runner::prerender_page(config, Adapting, identity(), &asked);
        assert!(page.document.markup.contains("Sidebar"));
        serde_json::to_string(&page.state).unwrap()
    }));
    let state: PrerenderState = serde_json::from_str(&state).unwrap();
    let held = state.clone();
    let shown = in_a_process_of_its_own(Box::new(move || {
        let readers =
            [ColorScheme::Light, ColorScheme::Dark].map(|scheme| telar_protocol::Reader {
                surface: narrow,
                preferences: preferring(scheme),
            });
        let config = crate::app_config::AppConfig::default();
        let views =
            crate::runner::prerender_views(config, Adapting, identity(), &request, held, &readers);
        let [light, dark] = views.as_slice() else {
            panic!("one page for each reader");
        };
        assert!(
            light
                .host_attributes_html
                .contains("background-color:#ffffff")
        );
        assert!(
            dark.host_attributes_html
                .contains("background-color:#000000")
        );
        for (page, title) in [(light, "color:#000000"), (dark, "color:#ffffff")] {
            assert!(page.markup.contains(title), "{}", page.markup);
            assert!(page.markup.contains("color:#ff0000"), "{}", page.markup);
        }
        dark.markup.clone()
    }));
    assert!(
        shown.contains("Menu") && !shown.contains("Sidebar"),
        "{shown}"
    );

    let hydration = Hydration::new(
        state.version,
        platform_core::SystemPreferences {
            color_scheme: state.preferences.color_scheme,
            ..platform_core::SystemPreferences::default()
        },
        (state.surface.width, state.surface.height),
        state.locale,
        state.signals.into_iter().collect(),
    );
    let recording = renderer_record::Recording::new();
    super::super::generic::run_on_platform::<_, Adapting, ()>(
        platform_headless::HeadlessPlatform::new(narrow.width, narrow.height)
            .as_document()
            .with_location([platform_core::Location::root()])
            .with_system_preferences(platform_core::SystemPreferences {
                color_scheme: Some(ColorScheme::Dark),
                ..platform_core::SystemPreferences::default()
            })
            .with_frames(2),
        crate::app_config::AppConfig::default(),
        std::sync::Arc::new(services_core::NoPaths),
        Adapting,
        identity(),
        super::super::host::SurfaceRenderer::installed(renderer_record::RecordingFactory::new(
            recording.clone(),
            std::sync::Arc::new(renderer_text::ShaperMetrics),
        )),
        None,
        hydration,
    )
    .expect("headless run failed");
    let frames = recording.frames();
    let first = frames.first().expect("a first frame");
    let size = geometry_core::Size::new(narrow.width as f32, narrow.height as f32);
    let taken_over = renderer_dom::prerender(size, &first.commands, first.clear);
    assert_eq!(taken_over.markup, shown);
}
