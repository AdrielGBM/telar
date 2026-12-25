use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use platform_core::{
    AppId, EventHandler, MultiSurfacePlatform, PlatformError, SurfaceId, WindowConfig,
};
use platform_headless::HeadlessWindow;
use services_core::{AppPathsProvider, NoPaths};

use crate::app::App;
use crate::app_config::AppConfig;
use crate::app_identity::AppIdentity;
use crate::runner::resolved_window;

// The order the two window sources resolve in, pinned so a boot-path merge cannot flip it silently: the dev overrides land on the caller's config, and `App::window_config` replaces it outright.
#[test]
fn the_app_window_config_wins_over_the_dev_overrides() {
    struct Opinionated;
    impl App for Opinionated {
        fn root(&self) -> Box<dyn ui_core::LayoutItem> {
            unreachable!("window resolution never builds the tree")
        }
        fn window_config(&self) -> Option<platform_core::WindowConfig> {
            Some(platform_core::WindowConfig {
                title: Some("from the app".to_string()),
                ..Default::default()
            })
        }
    }
    struct Indifferent;
    impl App for Indifferent {
        fn root(&self) -> Box<dyn ui_core::LayoutItem> {
            unreachable!("window resolution never builds the tree")
        }
    }

    let dev_window = platform_core::WindowConfig {
        title: Some("from cargo telar dev".to_string()),
        ..Default::default()
    };
    assert_eq!(
        resolved_window(
            dev_window.clone(),
            Opinionated.window_config(),
            &named("pkg")
        )
        .shown_title(),
        "from the app"
    );
    assert_eq!(
        resolved_window(dev_window, Indifferent.window_config(), &named("pkg")).shown_title(),
        "from cargo telar dev"
    );
}

#[test]
fn a_window_nobody_titled_is_named_after_the_package() {
    assert_eq!(
        resolved_window(
            platform_core::WindowConfig::default(),
            None,
            &named("my-app")
        )
        .shown_title(),
        "my-app"
    );
}

#[test]
fn a_window_belongs_to_the_application_whichever_configuration_describes_it() {
    let declared = AppId::parse("org.example.Notes").unwrap();
    let other = AppId::parse("org.example.Other").unwrap();
    let notes = AppIdentity::new("notes", declared.clone());
    let shown = |from_app| resolved_window(WindowConfig::default(), from_app, &notes).app_id;

    assert_eq!(shown(None), Some(declared.clone()));
    assert_eq!(shown(Some(WindowConfig::default())), Some(declared.clone()));
    assert_eq!(
        shown(Some(WindowConfig {
            app_id: Some(other.clone()),
            ..WindowConfig::default()
        })),
        Some(other.clone())
    );

    let caller = WindowConfig {
        app_id: Some(other.clone()),
        ..WindowConfig::default()
    };
    for from_app in [None, Some(WindowConfig::default())] {
        assert_eq!(
            resolved_window(caller.clone(), from_app, &notes).app_id,
            Some(other.clone())
        );
    }
}

/// A backend that opens nothing and keeps the windows it was asked for.
#[derive(Clone, Default)]
struct Asked(Rc<RefCell<Vec<WindowConfig>>>);

impl MultiSurfacePlatform for Asked {
    type Window = HeadlessWindow;

    fn run_surfaces<H, F>(
        self,
        surfaces: Vec<(SurfaceId, WindowConfig)>,
        _factory: F,
    ) -> Result<(), PlatformError>
    where
        H: EventHandler<HeadlessWindow> + 'static,
        F: Fn(SurfaceId) -> H + 'static,
    {
        let windows = surfaces.into_iter().map(|(_, window)| window);
        self.0.borrow_mut().extend(windows);
        Ok(())
    }
}

#[test]
fn an_entry_point_written_by_hand_opens_windows_of_the_application_it_names() {
    let asked = Asked::default();
    let id = AppId::parse("org.example.Notes").unwrap();
    crate::backend::run_multi_with_platform(
        asked.clone(),
        vec![(SurfaceId(0), AppConfig::default())],
        |_| Arc::new(NoPaths) as Arc<dyn AppPathsProvider>,
        |_| -> Box<dyn App> { unreachable!("nothing asks for the content of a window not opened") },
        AppIdentity::new("notes", id.clone()),
    )
    .unwrap();
    let windows = asked.0.borrow();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].app_id, Some(id));
    assert_eq!(windows[0].shown_title(), "notes");
}

#[cfg(feature = "hot-reload")]
#[test]
fn the_window_cargo_telar_dev_encodes_is_the_window_the_app_opens() {
    use platform_core::{FullscreenMode, WindowPosition};
    use telar_project::WindowSection;
    use telar_project::protocol::{dev_window_env, dev_window_from_env};

    let section = WindowSection {
        title: Some("dev".to_string()),
        width: Some(640),
        height: Some(480),
        decorations: Some(false),
        resizable: Some(false),
        transparent: Some(true),
        fullscreen: Some(FullscreenMode::Borderless),
        position: Some(WindowPosition::At(10, -20)),
    };
    let env = dev_window_env(&section);
    let overrides = dev_window_from_env(|name| {
        env.iter()
            .find(|(var, _)| *var == name)
            .map(|(_, value)| value.clone())
    })
    .expect("what cargo telar dev writes reads back");

    let mut window = platform_core::WindowConfig::default();
    super::apply(overrides, &mut window);
    assert_eq!(window.title.as_deref(), Some("dev"));
    assert_eq!((window.width, window.height), (640, 480));
    assert!(!window.has_decorations);
    assert!(!window.is_resizable);
    assert!(window.is_transparent);
    assert_eq!(window.fullscreen, platform_core::FullscreenMode::Borderless);
    assert_eq!(window.position, platform_core::WindowPosition::At(10, -20));
}

fn named(name: &str) -> AppIdentity {
    AppIdentity::new(name, AppId::for_package(name))
}
