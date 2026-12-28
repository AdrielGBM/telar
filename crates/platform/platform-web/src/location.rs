//! The browser's session history as the app's [`LocationSource`]: `pushState`/`replaceState` out, `popstate` and `hashchange` in, and the document's scroll position kept per entry.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Array, Object, Reflect};
use platform_core::{Event, Location, LocationFormat, LocationSource};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::Closure;

use crate::dom;
use crate::platform::{Listener, listen};

const STATE_KEY: &str = "telar";

/// The least time between two history writes, pushes included. A browser refuses or delays a page writing faster — Safari throws past a hundred `pushState` and `replaceState` calls in ten seconds — and an app's address can change on every frame, as it does while a slider is dragged.
const WRITE_INTERVAL_MS: f64 = 200.0;

/// The browser's session history, as the app's address.
///
/// Every entry carries the app's whole history in its `history.state`, so a reload or a traversal restores the stack the entry was made from rather than a single page, and the page's scroll position (the surface's primary scroll), so back and forward return to where the reader was. The browser's own scroll restoration is turned off, since it would restore before the app has drawn the page it belongs to.
///
/// `?telar-*` page settings are kept out of the locations the app sees and written back onto every address it pushes, so a setting made by a link survives navigating.
pub struct WebLocation {
    shared: Rc<Shared>,
    write_waiting: Closure<dyn FnMut()>,
    _listeners: Vec<Listener>,
}

struct Shared {
    format: LocationFormat,
    page_settings: Vec<(String, String)>,
    history: RefCell<Vec<Location>>,
    /// The history of the entry the browser is showing, which it goes on showing for a moment after the app has stepped back from it.
    shown: RefCell<Vec<Location>>,
    /// Where the app had the page of that entry scrolled to in the last frame drawn of it, or where it is on its way to; `None` where the window scrolls it.
    scroll: Cell<Option<(f64, f64)>>,
    written: RefCell<Written>,
}

#[derive(Default)]
struct Written {
    at: f64,
    waiting: Option<i32>,
}

impl WebLocation {
    /// Addresses written in `format`; `None` takes the base from the page's `<base href>`, and `/` where it has none. A format that names no locales reads the ones the app's address carries ([`platform_core::location_locales`]), so `/es/` is a locale rather than a page.
    pub fn new(format: Option<LocationFormat>) -> Self {
        let mut format = format.unwrap_or_else(base_from_document);
        if format.locales().is_empty() {
            format = format.with_locales(platform_core::location_locales());
        }
        if format.origin().is_none()
            && let Ok(origin) = dom::window().location().origin()
        {
            format = format.with_origin(origin);
        }
        platform_core::set_location_format(format.clone());
        let shared = Rc::new(Shared {
            format,
            page_settings: page_settings(),
            history: RefCell::new(Vec::new()),
            shown: RefCell::new(Vec::new()),
            scroll: Cell::new(None),
            written: RefCell::default(),
        });
        let viewport: web_sys::EventTarget = dom::window().into();
        let listeners = vec![
            {
                let shared = shared.clone();
                listen(&viewport, "popstate", true, move |event| {
                    let state = event
                        .dyn_ref::<web_sys::PopStateEvent>()
                        .map(|event| event.state())
                        .unwrap_or(JsValue::NULL);
                    shared.traversed(state);
                })
            },
            {
                let shared = shared.clone();
                listen(&viewport, "hashchange", true, move |_| {
                    shared.traversed(browser_history().state().unwrap_or(JsValue::NULL))
                })
            },
            {
                let shared = shared.clone();
                listen(&viewport, "pagehide", true, move |_| shared.stamp_current())
            },
        ];
        let write_waiting = {
            let shared = shared.clone();
            Closure::new(move || shared.write_replace(scroll_position()))
        };
        Self {
            shared,
            write_waiting,
            _listeners: listeners,
        }
    }

    /// The format this location source writes and reads addresses in.
    pub fn format(&self) -> &LocationFormat {
        &self.shared.format
    }
}

impl Drop for WebLocation {
    // The waiting replace would call a closure dropped with this, so it is made now instead.
    fn drop(&mut self) {
        if self.shared.written.borrow().waiting.is_some() {
            self.shared.write_replace(scroll_position());
        }
    }
}

impl LocationSource for WebLocation {
    fn initial(&mut self) -> Vec<Location> {
        let _ = browser_history().set_scroll_restoration(web_sys::ScrollRestoration::Manual);
        let shared = &self.shared;
        let current = shared.current();
        let stored = read_state(
            &browser_history().state().unwrap_or(JsValue::NULL),
            &shared.format,
        );
        let history = match (current, stored) {
            (Some(current), Some((history, scroll))) if history.last() == Some(&current) => {
                shared.scroll.set(Some(scroll));
                restore_scroll(scroll);
                history
            }
            (current, _) => current.into_iter().collect(),
        };
        *shared.history.borrow_mut() = history.clone();
        *shared.shown.borrow_mut() = history.clone();
        shared.stamp_current();
        // Stamping the entry the page loaded on opens no window, so the first replace after it lands at once.
        shared.written.borrow_mut().at = 0.0;
        history
    }

    fn push(&mut self, history: &[Location]) {
        let shared = &self.shared;
        shared.stamp_current();
        let Some(top) = history.last() else {
            return;
        };
        let keeps_scroll = shared.shows_page_of(history);
        let scroll = if keeps_scroll {
            scroll_position()
        } else {
            (0.0, 0.0)
        };
        let state = write_state(history, scroll, &shared.format);
        let href = shared.href(top);
        let committed = shared.write_history(
            "pushState refused the entry; replacing the current one",
            |history| history.push_state_with_url(&state, "", Some(&href)),
        ) || shared
            .write_history("replaceState refused the entry too", |history| {
                history.replace_state_with_url(&state, "", Some(&href))
            });
        if !committed {
            return;
        }
        *shared.history.borrow_mut() = history.to_vec();
        *shared.shown.borrow_mut() = history.to_vec();
        shared.scroll.set(page_scroll().and(Some(scroll)));
        if top.fragment().is_none() && !keeps_scroll {
            scroll_page_to(0.0, 0.0);
        }
    }

    fn replace(&mut self, history: &[Location]) {
        if history.is_empty() {
            return;
        }
        *self.shared.history.borrow_mut() = history.to_vec();
        *self.shared.shown.borrow_mut() = history.to_vec();
        self.shared.replace_soon(&self.write_waiting);
    }

    // The entries the app stepped back over are kept, so the browser's forward button can return to them.
    fn back(&mut self, count: usize, history: &[Location]) {
        self.shared.stamp_current();
        *self.shared.history.borrow_mut() = history.to_vec();
        let _ = browser_history().go_with_delta(-(count.min(i32::MAX as usize) as i32));
    }

    // A frame drawn after the app moved and before the browser heard shows a page the entry does not.
    fn frame_drawn(&mut self) {
        let shared = &self.shared;
        if *shared.shown.borrow() == platform_core::location_history() {
            shared.scroll.set(page_scroll());
        }
    }
}

impl Shared {
    fn current(&self) -> Option<Location> {
        let location = dom::window().location();
        let reference = format!(
            "{}{}{}",
            location.pathname().ok()?,
            location.search().unwrap_or_default(),
            location.hash().unwrap_or_default()
        );
        let parsed = self.format.parse(&reference)?;
        Some(without_page_settings(parsed))
    }

    /// Whether `history` ends in the page the browser is showing with other parameters: another way to show it, which leaves it scrolled where it is.
    fn shows_page_of(&self, history: &[Location]) -> bool {
        let shown = self.shown.borrow();
        let (Some(from), Some(to)) = (shown.last(), history.last()) else {
            return false;
        };
        let shared = shown
            .iter()
            .zip(history)
            .take_while(|(a, b)| a == b)
            .count();
        let mut crossed = shown[shared..].iter().chain(&history[shared..]);
        from.params() != to.params()
            && from.fragment() == to.fragment()
            && from.segments() == to.segments()
            && crossed.all(|entry| entry.segments() == to.segments())
    }

    fn href(&self, location: &Location) -> String {
        let with_settings = self
            .page_settings
            .iter()
            .fold(location.clone(), |location, (key, value)| {
                location.with_param(key.clone(), value.clone())
            });
        self.format.format(&with_settings)
    }

    /// Writes the app's history and the current scroll position into the entry the browser is showing, so leaving it — by a push, a traversal or a reload — can come back to both. A replace still waiting is written now, address and all.
    fn stamp_current(&self) {
        if self.written.borrow().waiting.is_some() {
            self.write_replace(self.left_at());
            return;
        }
        let state = write_state(&self.history.borrow(), self.left_at(), &self.format);
        self.write_history(
            "replaceState refused to stamp the current entry",
            |history| history.replace_state(&state, ""),
        );
    }

    /// Where the entry the browser is showing leaves its page: read where the document scrolls it, and as last drawn where the app does, since the app may already have the next page up.
    fn left_at(&self) -> (f64, f64) {
        match self.scroll.get() {
            Some(drawn) if !document_scrolls_the_page() => drawn,
            _ => scroll_position(),
        }
    }

    fn write_history(
        &self,
        refusal: &str,
        write: impl FnOnce(&web_sys::History) -> Result<(), JsValue>,
    ) -> bool {
        self.written.borrow_mut().at = js_sys::Date::now();
        match write(&browser_history()) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(?error, "{refusal}");
                false
            }
        }
    }

    /// Replaces the entry the browser is showing with the history now, or, when it was written less than [`WRITE_INTERVAL_MS`] ago, once that much has passed: with the history as it is by then, so the last of a burst is the one that lands.
    fn replace_soon(&self, write: &Closure<dyn FnMut()>) {
        let wait = {
            let written = self.written.borrow();
            if written.waiting.is_some() {
                return;
            }
            written.at + WRITE_INTERVAL_MS - js_sys::Date::now()
        };
        if wait <= 0.0 {
            self.write_replace(scroll_position());
            return;
        }
        let timer = dom::window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                write.as_ref().unchecked_ref(),
                wait.ceil() as i32,
            )
            .ok();
        match timer {
            Some(timer) => self.written.borrow_mut().waiting = Some(timer),
            None => self.write_replace(scroll_position()),
        }
    }

    fn write_replace(&self, scroll: (f64, f64)) {
        self.cancel_waiting_replace();
        let history = self.history.borrow();
        let Some(top) = history.last() else {
            return;
        };
        let state = write_state(&history, scroll, &self.format);
        self.write_history("replaceState refused the history", |history| {
            history.replace_state_with_url(&state, "", Some(&self.href(top)))
        });
    }

    fn cancel_waiting_replace(&self) {
        if let Some(timer) = self.written.borrow_mut().waiting.take() {
            dom::window().clear_timeout_with_handle(timer);
        }
    }

    /// The browser moved to another entry by itself. An entry this app stamped says which history it belongs to; any other is a new one the browser opened on top — a same-page link, an address edited by hand — and is stamped now.
    fn traversed(&self, state: JsValue) {
        // A replace still waiting was for the entry the browser has just left.
        self.cancel_waiting_replace();
        let Some(current) = self.current() else {
            return;
        };
        let known = self.history.borrow().clone();
        let mut returns_to = None;
        let history = match read_state(&state, &self.format) {
            Some((history, scroll)) if history.last() == Some(&current) => {
                if !self.shows_page_of(&history) {
                    returns_to = Some(scroll);
                }
                history
            }
            _ if known.last() == Some(&current) => known.clone(),
            _ => {
                let mut history = known.clone();
                history.push(current);
                *self.history.borrow_mut() = history.clone();
                self.stamp_current();
                history
            }
        };
        *self.shown.borrow_mut() = history.clone();
        if history != known {
            *self.history.borrow_mut() = history.clone();
            platform_core::post_event(Event::LocationChanged { history });
        }
        // Asked for after the app has been told, so its first attempt finds the page of this entry up rather than the one left.
        if let Some(scroll) = returns_to {
            self.scroll.set(Some(scroll));
            restore_scroll(scroll);
        }
    }
}

fn browser_history() -> web_sys::History {
    dom::window()
        .history()
        .expect("a browser window has a history")
}

/// Where the page is scrolled to: the surface's primary scroll, read where it lives. The document's own scroll holds it on a document backend, and is read directly there because the app hears of a scroll a frame late; a canvas draws it, so only the app knows it.
fn scroll_position() -> (f64, f64) {
    let window = dom::window();
    let document = (
        window.scroll_x().unwrap_or_default(),
        window.scroll_y().unwrap_or_default(),
    );
    if document_scrolls_the_page() {
        return document;
    }
    page_scroll().unwrap_or(document)
}

/// Where the app has the page on screen scrolled to, or `None` where it shows none that scrolls.
fn page_scroll() -> Option<(f64, f64)> {
    platform_core::primary_scroll_offset().map(|(x, y)| (x as f64, y as f64))
}

fn scroll_page_to(x: f64, y: f64) {
    if document_scrolls_the_page() || !platform_core::scroll_primary_to(x as f32, y as f32) {
        dom::window().scroll_to_with_x_and_y(x, y);
    }
}

fn document_scrolls_the_page() -> bool {
    let selector = format!(
        "[{}]",
        platform_core::primary_scroll::DOCUMENT_SCROLL_ATTRIBUTE
    );
    dom::document()
        .query_selector(&selector)
        .ok()
        .flatten()
        .is_some()
}

type FrameLoop = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

/// Scrolls the page back to where an entry was left, once the app has drawn enough of the page to reach it: a page adopted from history is laid out over the next frames, and a position past its current end would be clamped short.
fn restore_scroll((x, y): (f64, f64)) {
    const FRAMES: u32 = 30;
    let attempt: FrameLoop = Rc::new(RefCell::new(None));
    let again = attempt.clone();
    let mut left = FRAMES;
    *attempt.borrow_mut() = Some(Closure::new(move || {
        scroll_page_to(x, y);
        let (at_x, at_y) = scroll_position();
        left -= 1;
        if ((at_x - x).abs() < 1.0 && (at_y - y).abs() < 1.0) || left == 0 {
            again.borrow_mut().take();
            return;
        }
        if let Some(callback) = again.borrow().as_ref() {
            let _ = dom::window().request_animation_frame(callback.as_ref().unchecked_ref());
        }
    }));
    if let Some(callback) = attempt.borrow().as_ref() {
        let _ = dom::window().request_animation_frame(callback.as_ref().unchecked_ref());
    }
}

fn write_state(history: &[Location], (x, y): (f64, f64), format: &LocationFormat) -> JsValue {
    let entries: Array = history
        .iter()
        .map(|location| JsValue::from_str(&format.format(location)))
        .collect();
    let telar = Object::new();
    let _ = Reflect::set(&telar, &"history".into(), &entries);
    let _ = Reflect::set(&telar, &"scrollX".into(), &x.into());
    let _ = Reflect::set(&telar, &"scrollY".into(), &y.into());
    let state = Object::new();
    let _ = Reflect::set(&state, &STATE_KEY.into(), &telar);
    state.into()
}

fn read_state(state: &JsValue, format: &LocationFormat) -> Option<(Vec<Location>, (f64, f64))> {
    let telar = Reflect::get(state, &STATE_KEY.into()).ok()?;
    let entries: Array = Reflect::get(&telar, &"history".into())
        .ok()?
        .dyn_into()
        .ok()?;
    let history: Vec<Location> = entries
        .iter()
        .filter_map(|entry| format.parse(&entry.as_string()?))
        .collect();
    if history.is_empty() {
        return None;
    }
    let number = |key: &str| {
        Reflect::get(&telar, &key.into())
            .ok()
            .and_then(|value| value.as_f64())
            .unwrap_or_default()
    };
    Some((history, (number("scrollX"), number("scrollY"))))
}

fn is_page_setting(key: &str) -> bool {
    key.starts_with("telar-")
}

fn without_page_settings(location: Location) -> Location {
    if !location
        .params()
        .iter()
        .any(|(key, _)| is_page_setting(key))
    {
        return location;
    }
    let mut kept = Location::from_segments(location.segments().iter().cloned());
    for (key, value) in location
        .params()
        .iter()
        .filter(|(key, _)| !is_page_setting(key))
    {
        kept = kept.with_param(key.clone(), value.clone());
    }
    match location.fragment() {
        Some(fragment) => kept.with_fragment(fragment),
        None => kept,
    }
}

fn page_settings() -> Vec<(String, String)> {
    let search = dom::window().location().search().unwrap_or_default();
    LocationFormat::root()
        .parse(&search)
        .map(|location| {
            location
                .params()
                .iter()
                .filter(|(key, _)| is_page_setting(key))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn base_from_document() -> LocationFormat {
    let document = dom::document();
    let declared = document
        .query_selector("base[href]")
        .ok()
        .flatten()
        .is_some();
    let base = declared
        .then(|| document.base_uri().ok().flatten())
        .flatten()
        .and_then(|uri| web_sys::Url::new(&uri).ok())
        .map(|url| url.pathname())
        .map(|path| path[..=path.rfind('/').unwrap_or(0)].to_string());
    base.map(|path| LocationFormat::new(&path))
        .unwrap_or_default()
}
