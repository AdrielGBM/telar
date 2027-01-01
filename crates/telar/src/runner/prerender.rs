//! Writing a page of the app ahead of time, with no browser: `cargo telar build --prerender` runs the app's own binary once per page with [`PRERENDER_ENV`] set, and this is what the binary does instead of opening a window.
//!
//! The tree is built the way the runner builds it on a surface — the same steps, in the same order, from the same inputs — so a client that starts from the inputs the page carries builds the same layout nodes, and so the same element ids. See `docs/prerender.md`.

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use platform_core::{Event, Location, SystemPreferences, TextScale};
use services_core::NoPaths;
use telar_protocol::{
    PRERENDER_ENV, PageDocument, PageLocation, PageRequest, PageViews, Preferences,
    PrerenderRequest, PrerenderState, PrerenderedPage, Reader, STATE_VERSION, Surface,
};

use crate::app::App;
use crate::app_config::AppConfig;
use crate::app_identity::AppIdentity;
use crate::app_runtime::{AppRuntime, LocalApp};
use crate::runner::font_config::{SystemFonts, build_font_config};
use crate::tree::UiTree;

use super::boot::{StoredChoices, split_config};
use super::hydration::Hydration;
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

/// Writes the page `request` names, or how it is shown to those it names, where it says, and ends the process.
pub(super) fn run<A: App>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
    request: PrerenderRequest,
) -> ! {
    let json = match &request.views {
        None => serde_json::to_vec(&prerender_page(config, app, identity, &request))
            .map_err(|e| e.to_string()),
        Some(PageViews { state, readers }) => read_state(state).and_then(|state| {
            let views = prerender_views(config, app, identity, &request, state, readers);
            serde_json::to_vec(&views).map_err(|e| e.to_string())
        }),
    };
    let written = json.and_then(|json| write_new(&request.out, &json));
    match written {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            eprintln!("[telar] could not write {}: {e}", request.out.display());
            std::process::exit(1);
        }
    }
}

fn read_state(path: &std::path::Path) -> Result<PrerenderState, String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&raw).map_err(|e| e.to_string())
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
    let mut shown = Shown::open(config, app, identity, request, None);
    let settled = shown.settle(request);
    let has_address = matches!(request.page, PageRequest::At { .. });
    let links = PageLinks::of(&shown.tree.frame());
    PrerenderedPage {
        lang: i18n_core::peek_locale(),
        title: ui_core::peek_surface_title(),
        document: shown.document(request.surface),
        state: PrerenderState {
            version: STATE_VERSION,
            location: current_address().filter(|_| has_address),
            locale: i18n_core::peek_locale(),
            preferences: request.preferences.clone(),
            surface: request.surface,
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
        settled: settled.is_still,
        unanswered: settled.unanswered,
    }
}

/// What each of `readers` is shown of the page `request` names, which was written with `state`: the app starts from the page and is then told of each reader in turn, as the client that takes the page over is told of its own, so a box the two are both shown has the same id in both.
///
/// Call it once per process, as [`prerender_page`].
pub fn prerender_views<A: App>(
    config: AppConfig,
    app: A,
    identity: AppIdentity,
    request: &PrerenderRequest,
    state: PrerenderState,
    readers: &[Reader],
) -> Vec<PageDocument> {
    let mut shown = Shown::open(config, app, identity, request, Some(state));
    let views = readers.iter().map(|reader| {
        shown.resize(reader.surface);
        shown
            .app
            .set_system_preferences(&peek_system_preferences(&reader.preferences));
        shown.settle(request);
        shown.document(reader.surface)
    });
    views.collect()
}

/// An app with its tree up, on a surface nobody sees.
struct Shown<A: App> {
    // Dropped first: the tree's effects read what the app's runtime holds.
    tree: Box<dyn UiTree>,
    app: LocalApp<A>,
}

impl<A: App> Shown<A> {
    /// Builds `app` at the page `request` names, from the inputs the page was written with when it already was.
    fn open(
        config: AppConfig,
        app: A,
        identity: AppIdentity,
        request: &PrerenderRequest,
        page: Option<PrerenderState>,
    ) -> Self {
        remote_core::engine::write_page();
        super::boot::install_app(identity.name(), None, Arc::new(NoPaths), StoredChoices::Now);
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
        if let Some(page) = page.and_then(|state| hydration_of(state, &request.preferences)) {
            page.restore();
        }
        app.set_surface_size(size_of(request.surface));
        app.set_location_history(&[location_of(&request.page)]);
        app.open_title(window.shown_title(), window.shown_title());
        app.open_font_family(font_family.as_ref());
        let tree = app.mount();
        let mut shown = Self { tree, app };
        shown.resize(request.surface);
        shown
    }

    fn resize(&mut self, surface: Surface) {
        self.app.set_surface_size(size_of(surface));
        self.tree.on_event(&Event::WindowResized {
            width: surface.width,
            height: surface.height,
        });
    }

    fn settle(&mut self, request: &PrerenderRequest) -> Settled {
        let patience = Duration::from_secs(request.wait);
        settle(&mut self.app, self.tree.as_ref(), patience)
    }

    /// The frame it shows, as the document of a page laid out on `surface`.
    fn document(&self, surface: Surface) -> PageDocument {
        let commands = self.tree.frame().to_vec();
        let document = renderer_dom::prerender(size_of(surface), &commands, self.app.clear_color());
        PageDocument {
            host_attributes_html: document.host_attributes_html(),
            head: renderer_dom::reset_stylesheet() + &document.head,
            markup: document.markup,
        }
    }
}

fn size_of(surface: Surface) -> geometry_core::Size {
    geometry_core::Size::new(surface.width as f32, surface.height as f32)
}

fn hydration_of(state: PrerenderState, preferences: &Preferences) -> Option<Hydration> {
    Hydration::new(
        state.version,
        peek_system_preferences(preferences),
        (state.surface.width, state.surface.height),
        state.locale,
        state.signals.into_iter().collect(),
    )
}

/// How the page stood as it was let settle.
struct Settled {
    is_still: bool,
    /// The remote data it was to have and has not, each with why.
    unanswered: Vec<String>,
}

/// Wakes the page as something it waits for arrives.
struct Arrivals(mpsc::Receiver<()>);

impl Arrivals {
    fn listen() -> Self {
        let (arrived, arrivals) = mpsc::channel();
        reactive_core::set_task_waker(move || {
            // Nobody listens any more once the page has settled.
            let _ = arrived.send(());
        });
        Self(arrivals)
    }

    /// Waits for the next one, as long as `patience`. A wait of the page's own, such as the rest before a request is tried again, passes on its clock once it has passed on the machine's.
    fn wait(&self, patience: Duration) {
        let now = reactive_core::thread_clock_now();
        let due = reactive_core::next_timer_due().map(|due| due.saturating_duration_since(now));
        let rest = due.filter(|due| *due < patience);
        if self.0.recv_timeout(rest.unwrap_or(patience)).is_err()
            && let Some(rest) = rest
        {
            reactive_core::advance_clock(rest);
        }
        while self.0.try_recv().is_ok() {}
    }
}

/// Lets the page settle with every motion that has no end held where the browser's first tree has it, which is built with no time passing: a spinner that turned would never let it, and would be written at an angle of its own.
fn settle(app: &mut LocalApp<impl App>, tree: &dyn UiTree, patience: Duration) -> Settled {
    motion_core::hold_endless(true);
    let settled = run_until_still(app, tree, patience);
    motion_core::hold_endless(false);
    settled
}

/// Runs frames, letting a frame's budget pass on the clock before each, until two in a row compose the same commands and nothing is animating, and says whether that happened before [`MAX_FRAMES`]. While remote data the page is to have is on its way no frame counts, for `patience` in all.
fn run_until_still(app: &mut LocalApp<impl App>, tree: &dyn UiTree, patience: Duration) -> Settled {
    let (arrivals, started) = (Arrivals::listen(), Instant::now());
    let (mut last, mut frames) = (None, 0);
    while frames < MAX_FRAMES {
        run_frame(app);
        let requests = remote_core::engine::page_requests();
        if !requests.waiting.is_empty() {
            let left = patience.saturating_sub(started.elapsed());
            if left.is_zero() {
                let seconds = patience.as_secs();
                let late = requests.waiting.into_iter();
                let late = late.map(|request| format!("{request}: no answer in {seconds} s"));
                return Settled {
                    is_still: true,
                    unanswered: requests.failed.into_iter().chain(late).collect(),
                };
            }
            arrivals.wait(left);
            last = None;
            continue;
        }
        frames += 1;
        let generation = tree.generation();
        if last == Some(generation) && !app.motion_has_active() {
            return Settled {
                is_still: true,
                unanswered: requests.failed,
            };
        }
        last = Some(generation);
    }
    tracing::warn!(
        "the page was still changing after {}s of frames; writing the frame it reached",
        (super::FRAME_BUDGET * MAX_FRAMES).as_secs_f32()
    );
    Settled {
        is_still: false,
        unanswered: remote_core::engine::page_requests().failed,
    }
}

fn run_frame(app: &mut LocalApp<impl App>) {
    reactive_core::advance_clock(super::FRAME_BUDGET);
    reactive_core::batch(|| {
        app.fire_timers();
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

/// Every keyed signal the tree read, and the theme's choices, as the values they had when the page was written, with the remote data that is the page's.
fn keyed_signals() -> std::collections::BTreeMap<String, String> {
    let held = remote_core::engine::write_page_down();
    let held = held.map(|held| (crate::hot_state::REMOTE_KEY.to_owned(), held));
    crate::hot_state::snapshot()
        .into_iter()
        .chain(held)
        .collect()
}

#[cfg(test)]
#[path = "prerender.test.rs"]
mod tests;
