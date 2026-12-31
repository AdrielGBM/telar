//! Writing a page of the app ahead of time, with no browser: `cargo telar build --prerender` runs the app's own binary once per page with [`PRERENDER_ENV`] set, and this is what the binary does instead of opening a window.
//!
//! The tree is built the way the runner builds it on a surface — the same steps, in the same order, from the same inputs — so a client that starts from the inputs the page carries builds the same layout nodes, and so the same element ids. See `docs/prerender.md`.

use std::sync::Arc;

use platform_core::{Event, Location, SystemPreferences, TextScale};
use services_core::NoPaths;
use telar_protocol::{
    PRERENDER_ENV, PageLocation, PageRequest, Preferences, PrerenderRequest, PrerenderState,
    PrerenderedPage, STATE_VERSION,
};

use crate::app::App;
use crate::app_config::AppConfig;
use crate::app_identity::AppIdentity;
use crate::app_runtime::{AppRuntime, LocalApp};
use crate::runner::font_config::{SystemFonts, build_font_config};

use super::boot::{StoredChoices, split_config};
use super::page_links::PageLinks;

/// The frames a page is given to settle in, as the runner's clock counts them: ten seconds of motion.
const MAX_FRAMES: u32 = 600;

/// What the address of a page the app has no page for is built from: a segment no route reads.
const NOT_FOUND_SEGMENT: &str = "\u{0}telar-not-found";

/// The request this process was started with, when it was started to write a page.
pub(super) fn requested() -> Option<PrerenderRequest> {
    let raw = std::env::var(PRERENDER_ENV).ok()?;
    match serde_json::from_str(&raw) {
        Ok(request) => Some(request),
        Err(e) => {
            eprintln!("[telar] {PRERENDER_ENV} is not a prerender request: {e}");
            std::process::exit(2);
        }
    }
}

/// Writes the page `request` names where it says, and ends the process.
pub(super) fn run<A: App>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
    request: PrerenderRequest,
) -> ! {
    let page = prerender_page(config, app, identity, &request);
    let written = serde_json::to_vec(&page)
        .map_err(|e| e.to_string())
        .and_then(|json| write_new(&request.out, &json));
    match written {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            eprintln!("[telar] could not write {}: {e}", request.out.display());
            std::process::exit(1);
        }
    }
}

/// Creates `path` and fails if anything is already there, so a planted file or symlink is never written through.
fn write_new(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|e| e.to_string())
}

/// Builds `app` at the page `request` names, lets it settle, and writes the frame it settled on as a document.
///
/// Call it once per process: it installs what the runner would, and a second app built in the same thread inherits the first one's signals.
pub fn prerender_page<A: App>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
    request: &PrerenderRequest,
) -> PrerenderedPage {
    super::boot::install_app(identity.name(), Arc::new(NoPaths), StoredChoices::Now);
    // The build's own date would write a different page each time it ran.
    reactive_core::advance_clock_to(
        reactive_core::thread_clock_now(),
        reactive_core::scripted_date(),
    );
    let (window, fonts, uri_schemes) = split_config(config);
    let font_family = fonts.family.clone();
    renderer_text::fonts::install(build_font_config(
        fonts,
        &SystemFonts::from_provider(&NoPaths),
    ));
    ui_core::init_surface_text_metrics(Arc::new(renderer_text::ShaperMetrics));
    let window = super::resolved_window(window, app.window_config(), &identity);
    let mut app = LocalApp(app);
    let surface = request.surface;

    platform_core::set_location_format(platform_core::LocationFormat::new(&request.base));
    platform_core::set_asset_base(&request.base);
    // The page is served to every browser, and the one that takes it over shows its own convention from then on.
    app.set_surface_uri_schemes(&uri_schemes);
    app.set_surface_conventions(
        platform_core::SurfaceConventions {
            keyboard: platform_core::KeyboardConvention::Pc,
            ..platform_core::SurfaceConventions::default()
        }
        .as_document(),
    );
    app.set_system_preferences(&peek_system_preferences(&request.preferences));
    app.set_pointer_hover(super::hydration::PAGE_POINTER_HOVER);
    app.set_app_attention(super::hydration::PAGE_ATTENTION);
    app.set_connection(super::hydration::PAGE_CONNECTION);
    let size = geometry_core::Size::new(surface.width as f32, surface.height as f32);
    app.set_surface_size(size);
    app.set_location_history(&[location_of(&request.page)]);
    app.open_title(window.shown_title(), window.shown_title());
    app.open_font_family(font_family.as_ref());
    let mut tree = app.mount();
    app.set_surface_size(size);
    tree.on_event(&Event::WindowResized {
        width: surface.width,
        height: surface.height,
    });

    let settled = settle(&mut app, tree.as_ref());
    let has_address = matches!(request.page, PageRequest::At { .. });
    let commands = tree.frame().to_vec();
    let document = renderer_dom::prerender(&commands, app.clear_color());
    let links = PageLinks::of(&commands);
    let page = PrerenderedPage {
        lang: i18n_core::peek_locale(),
        title: ui_core::peek_surface_title(),
        host_attributes_html: document.host_attributes_html(),
        head: renderer_dom::reset_stylesheet() + &document.head,
        markup: document.markup,
        state: PrerenderState {
            version: STATE_VERSION,
            location: current_address().filter(|_| has_address),
            locale: i18n_core::peek_locale(),
            preferences: request.preferences.clone(),
            surface,
            signals: keyed_signals(),
        },
        shown: platform_core::location_history()
            .last()
            .filter(|_| has_address)
            .map(page_at),
        pages: platform_core::location_pages()
            .iter()
            .map(|location| page_at(&location.clone().without_locale()))
            .collect(),
        dead_links: links.dead,
        anchor_links: links.anchored,
        anchors: ui_core::page_anchors()
            .iter()
            .map(ToString::to_string)
            .collect(),
        locales: platform_core::location_locales(),
        base_locale: crate::location_locale::location_base_locale(),
        settled,
    };
    drop(tree);
    page
}

/// Runs frames, letting a frame's budget pass on the clock before each, until two in a row compose the same commands and nothing is animating, and says whether that happened before [`MAX_FRAMES`].
fn settle(app: &mut LocalApp<impl App>, tree: &dyn crate::tree::UiTree) -> bool {
    let mut last = None;
    for _ in 0..MAX_FRAMES {
        reactive_core::advance_clock(super::FRAME_BUDGET);
        reactive_core::batch(|| {
            app.drain_tasks();
            app.motion_tick();
        });
        app.relayout();
        let mut redraw_requested = false;
        app.on_frame(&mut platform_core::AppContext::new(
            &mut redraw_requested,
            None,
            None,
            None,
        ));
        ui_core::end_keyboard_frame();
        let generation = tree.generation();
        if last == Some(generation) && !app.motion_has_active() {
            return true;
        }
        last = Some(generation);
    }
    tracing::warn!(
        "the page was still changing after {}s of frames; writing the frame it reached",
        (super::FRAME_BUDGET * MAX_FRAMES).as_secs_f32()
    );
    false
}

/// The preferences a reader nobody has asked yet is assumed to have, as the platform would report them. Text is assumed at its designed size: the page writes its type relative to the root font size, so the reader's browser scales it before the app reads the scale it asked for. No date is assumed: the page is written once and read on any day, so it shows what the app shows when the platform cannot say, and the reader's browser reports the date once the app takes the page over.
fn peek_system_preferences(preferences: &Preferences) -> SystemPreferences {
    SystemPreferences {
        color_scheme: preferences.color_scheme,
        reduced_motion: preferences.reduced_motion,
        high_contrast: preferences.high_contrast,
        locales: preferences.locales.clone(),
        regional: preferences.regional,
        text_scale: TextScale::UNSCALED,
        today: None,
    }
}

fn location_of(page: &PageRequest) -> Location {
    match page {
        PageRequest::At { location } => {
            let at = Location::from_segments(location.segments.iter().cloned());
            match &location.locale {
                Some(locale) => at.with_locale(locale.clone()),
                None => at,
            }
        }
        PageRequest::NotFound => Location::root().segment(NOT_FOUND_SEGMENT),
    }
}

pub(super) fn page_at(location: &Location) -> PageLocation {
    PageLocation {
        segments: location.segments().to_vec(),
        locale: location.locale().cloned(),
    }
}

/// The address the app settled on, written as it writes its own with no base path: a page asked for in no locale is written in the one the app chose.
fn current_address() -> Option<String> {
    let current = platform_core::location_history().last()?.clone();
    let format =
        platform_core::LocationFormat::root().with_locales(platform_core::location_locales());
    Some(format.format(&current.without_fragment()))
}

/// Every keyed signal the tree read, and the theme's choices, as the values they had when the page was written.
fn keyed_signals() -> std::collections::BTreeMap<String, String> {
    serde_json::from_str(&crate::hot_state::hot_snapshot_json()).unwrap_or_default()
}

#[cfg(test)]
#[path = "prerender.test.rs"]
mod tests;
