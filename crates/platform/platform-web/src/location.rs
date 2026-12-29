//! The browser's session history as the app's [`LocationSource`]: `pushState`/`replaceState` out, `popstate` and `hashchange` in, and the document's scroll position kept per entry.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Array, Object, Reflect};
use platform_core::{Event, HistoryStep, Location, LocationFormat, LocationSource};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::Closure;

use crate::dom;
use crate::platform::{Listener, listen};

const STATE_KEY: &str = "telar";

/// The least time between two history writes, pushes included. A browser refuses or delays a page writing faster — Safari throws past a hundred `pushState` and `replaceState` calls in ten seconds — and an app's address can change on every frame, as it does while a slider is dragged.
const WRITE_INTERVAL_MS: f64 = 200.0;

/// How many of the app's histories are remembered by where their page was left: the ones left last, more than a person comes back through.
const REMEMBERED_SCROLLS: usize = 64;

/// How long a step the app makes waits for the browser to arrive where it was last asked to go, which takes it a few milliseconds. A browser that refuses to go says nothing.
const ARRIVAL_MS: f64 = 1000.0;

/// The browser's session history, as the app's address.
///
/// Every entry carries the app's whole history in its `history.state`, with the browser's own place for each part of it, so a reload or a traversal restores the stack the entry was made from rather than a single page, as the app has changed it since, and the page's scroll position (the surface's primary scroll), so back and forward return to where the reader was. The browser's own scroll restoration is turned off, since it would restore before the app has drawn the page it belongs to.
///
/// `?telar-*` page settings are kept out of the locations the app sees and written back onto every address it pushes, so a setting made by a link survives navigating.
pub struct WebLocation {
    shared: Rc<Shared>,
    write_waiting: Closure<dyn FnMut()>,
    _listeners: Vec<Listener>,
}

/// A page of the app's history, and which of the browser's entries, counted from the first the app was opened on, was written for it: `None` for one the browser was never given, as those beneath the page an app opens several deep on.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    location: Location,
    index: Option<u32>,
}

fn locations(entries: &[Entry]) -> Vec<Location> {
    entries.iter().map(|entry| entry.location.clone()).collect()
}

fn top(entries: &[Entry]) -> Option<&Location> {
    entries.last().map(|entry| &entry.location)
}

struct Shared {
    format: LocationFormat,
    page_settings: Vec<(String, String)>,
    history: RefCell<Vec<Entry>>,
    /// The history of the entry the browser is showing, which it goes on showing for a moment after the app has stepped back from it.
    shown: RefCell<Vec<Entry>>,
    /// The browser's entry the app stands on, or that it was last asked to go to.
    at: Cell<u32>,
    /// Where the app had the page of that entry scrolled to in the last frame drawn of it, or where it is on its way to; `None` where the window scrolls it.
    scroll: Cell<Option<(f64, f64)>>,
    /// Where the page on top of each history was scrolled to as it was left, the last one last: what an entry visiting that history anew is written with.
    left_scrolls: RefCell<Vec<(Vec<Location>, (f64, f64))>>,
    written: RefCell<Written>,
    going: Cell<Option<Going>>,
    /// The steps the app has made since it asked the browser to go somewhere, which would be written into an entry it is only passing.
    waiting: RefCell<Vec<(HistoryStep, Vec<Location>)>>,
    left: RefCell<Option<Left>>,
    restoring: Restoring,
}

/// The browser's entry the app has asked it to go to, and when.
#[derive(Clone, Copy)]
struct Going {
    index: u32,
    since: f64,
}

/// Where the app was when the browser moved to another entry by itself.
#[derive(Clone)]
struct Left {
    entries: Vec<Entry>,
    index: u32,
    scroll: (f64, f64),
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
            at: Cell::new(0),
            scroll: Cell::new(None),
            left_scrolls: RefCell::default(),
            written: RefCell::default(),
            going: Cell::new(None),
            waiting: RefCell::default(),
            left: RefCell::default(),
            restoring: Restoring::default(),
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
        let entries = match (current, stored) {
            (Some(current), Some(stamped)) if top(&stamped.entries) == Some(&current) => {
                shared.scroll.set(Some(stamped.scroll));
                shared.restoring.scroll_to(stamped.scroll);
                shared.at.set(stamped.index);
                stamped.entries
            }
            (current, _) => {
                let index = Some(shared.at.get());
                let opened = current.map(|location| Entry { location, index });
                opened.into_iter().collect()
            }
        };
        let history = locations(&entries);
        shared.stand_on(entries);
        shared.stamp_current();
        // Stamping the entry the page loaded on opens no window, so the first replace after it lands at once.
        shared.written.borrow_mut().at = 0.0;
        history
    }

    fn push(&mut self, history: &[Location]) {
        if !self.shared.waits(HistoryStep::Push(1), history) {
            self.shared.push(history);
        }
    }

    fn replace(&mut self, history: &[Location]) {
        if !history.is_empty() && !self.shared.waits(HistoryStep::Replace, history) {
            self.shared.stand_at(history);
            self.shared.replace_soon(&self.write_waiting);
        }
    }

    fn back(&mut self, count: usize, history: &[Location]) {
        if !self.shared.waits(HistoryStep::Back(count), history) {
            self.shared.back(count, history);
        }
    }

    fn visit(&mut self, count: usize, history: &[Location]) {
        if !self.shared.waits(HistoryStep::Visit(count), history) {
            self.shared.visit(count, history);
        }
    }

    fn stay(&mut self, history: &[Location]) {
        if !self.shared.return_to_left() {
            self.replace(history);
        }
    }

    // A frame drawn after the app moved and before the browser heard shows a page the entry does not.
    fn frame_drawn(&mut self) {
        let shared = &self.shared;
        if locations(&shared.shown.borrow()) == platform_core::location_history() {
            shared.scroll.set(page_scroll());
        }
    }
}

impl Shared {
    /// Whether the browser is on its way to an entry the app asked for, and `step` waits until it is there.
    fn waits(&self, step: HistoryStep, history: &[Location]) -> bool {
        let is_going = self
            .going
            .get()
            .is_some_and(|going| js_sys::Date::now() - going.since < ARRIVAL_MS);
        if is_going {
            self.waiting.borrow_mut().push((step, history.to_vec()));
        } else {
            self.make_waiting();
        }
        is_going
    }

    fn make_waiting(&self) {
        self.going.set(None);
        while self.going.get().is_none() && !self.waiting.borrow().is_empty() {
            let (step, history) = self.waiting.borrow_mut().remove(0);
            match step {
                HistoryStep::Push(_) => self.push(&history),
                HistoryStep::Back(count) => self.back(count, &history),
                HistoryStep::Visit(count) => self.visit(count, &history),
                HistoryStep::Replace | HistoryStep::Stay => {
                    self.stand_at(&history);
                    self.write_replace(self.left_at());
                }
            }
        }
    }

    fn push(&self, history: &[Location]) {
        self.moves_on();
        self.stamp_current();
        let Some(top) = history.last() else {
            return;
        };
        let keeps_scroll = self.shows_page_of(history);
        let scroll = if keeps_scroll {
            scroll_position()
        } else {
            (0.0, 0.0)
        };
        if self.enter(history, scroll) && top.fragment().is_none() && !keeps_scroll {
            scroll_page_to(0.0, 0.0);
        }
    }

    // Each page is written where it was left, for a reader who comes back to it. The app has it there still, unless the document is what scrolls, which it does for one page at a time.
    fn visit(&self, count: usize, history: &[Location]) {
        self.moves_on();
        self.stamp_current();
        let beneath = history.len() - count.min(history.len());
        for depth in beneath + 1..=history.len() {
            let visited = &history[..depth];
            let scroll = self.left_scroll(visited);
            if !self.enter(visited, scroll) {
                return;
            }
            if depth == history.len() && document_scrolls_the_page() {
                scroll_page_to(scroll.0, scroll.1);
                self.restoring.scroll_to(scroll);
            }
        }
    }

    /// Opens an entry of the browser on top for `history`, or writes it over the one shown where the browser refuses, with its page scrolled to `scroll`. `false` where it refuses that too.
    fn enter(&self, history: &[Location], scroll: (f64, f64)) -> bool {
        let Some(top) = history.last() else {
            return false;
        };
        let href = self.href(top);
        let at = self.at.get();
        let (above, in_place) = (self.placed(history, at + 1), self.placed(history, at));
        let entries = if self.write_history(
            "pushState refused the entry; replacing the current one",
            |history| {
                let state = write_state(&above, scroll, &self.format);
                history.push_state_with_url(&state, "", Some(&href))
            },
        ) {
            self.at.set(at + 1);
            above
        } else if self.write_history("replaceState refused the entry too", |history| {
            let state = write_state(&in_place, scroll, &self.format);
            history.replace_state_with_url(&state, "", Some(&href))
        }) {
            in_place
        } else {
            return false;
        };
        self.stand_on(entries);
        self.scroll.set(page_scroll().and(Some(scroll)));
        true
    }

    // The entries the app stepped back over are kept, so the browser's forward button can return to them. How far it is there is the browser's to count: it has entries the app replaced, and may have none for a page the app opened deep on.
    fn back(&self, count: usize, history: &[Location]) {
        self.moves_on();
        self.stamp_current();
        let entries: Vec<Entry> = match count < self.history.borrow().len() {
            true => {
                let known = self.history.borrow();
                known.iter().take(history.len()).cloned().collect()
            }
            false => self.visited_from(history),
        };
        match entries.last().and_then(|entry| entry.index) {
            Some(index) => {
                *self.history.borrow_mut() = entries;
                self.go_to(index);
            }
            None => {
                self.stand_at(history);
                self.write_replace(scroll_position());
            }
        }
    }

    /// `history` as the entry before the first of the ones the app is on, which it made its last visit from. Where the pages beneath have theirs is for that entry to say.
    fn visited_from(&self, history: &[Location]) -> Vec<Entry> {
        let first = self.history.borrow().first().and_then(|entry| entry.index);
        let before = first.and_then(|index| index.checked_sub(1));
        let place_of = |depth: usize| before.filter(|_| depth + 1 == history.len());
        history
            .iter()
            .enumerate()
            .map(|(depth, location)| Entry {
                location: location.clone(),
                index: place_of(depth),
            })
            .collect()
    }

    /// Goes back to where the app was when the browser moved by itself, and answers whether it knows where that is.
    fn return_to_left(&self) -> bool {
        let Some(left) = self.left.borrow().clone() else {
            return false;
        };
        self.restoring.scroll_to(left.scroll);
        self.scroll.set(page_scroll().and(Some(left.scroll)));
        *self.history.borrow_mut() = left.entries;
        self.go_to(left.index);
        true
    }

    /// The app has left where the browser's last move by itself found it.
    fn moves_on(&self) {
        self.left.take();
        self.restoring.stop();
    }

    /// The app is at `history`, on the entry it stands on.
    fn stand_at(&self, history: &[Location]) {
        self.left.take();
        self.stand_on(self.placed(history, self.at.get()));
    }

    /// The app and the browser agree on `entries`.
    fn stand_on(&self, entries: Vec<Entry>) {
        *self.shown.borrow_mut() = entries.clone();
        *self.history.borrow_mut() = entries;
    }

    /// `history` with the browser's place for each page, the top one's being `at`: those the app was on already keep theirs, by their depth where only what they show changed.
    fn placed(&self, history: &[Location], at: u32) -> Vec<Entry> {
        let known = self.history.borrow();
        let is_as_deep = known.len() == history.len();
        let shared = known
            .iter()
            .zip(history)
            .take_while(|(entry, location)| entry.location == **location)
            .count();
        let place_of = |depth: usize| match depth + 1 == history.len() {
            true => Some(at),
            false => known
                .get(depth)
                .filter(|_| is_as_deep || depth < shared)
                .and_then(|entry| entry.index)
                // Written over by the page on top, as one the app opens another above in one move is.
                .filter(|index| *index != at),
        };
        history
            .iter()
            .enumerate()
            .map(|(depth, location)| Entry {
                location: location.clone(),
                index: place_of(depth),
            })
            .collect()
    }

    /// Asks the browser for its entry `index`, which it goes to in a moment.
    fn go_to(&self, index: u32) {
        let delta = i64::from(index) - i64::from(self.at.replace(index));
        // A delta of zero reloads the page.
        if delta != 0 {
            let since = js_sys::Date::now();
            self.going.set(Some(Going { index, since }));
            let _ = browser_history().go_with_delta(delta as i32);
        }
    }

    /// What the app has on the pages of `stamped` by now: one it changed after another was opened over it could not be written into its own entry, which the browser was no longer on.
    fn as_known(&self, stamped: &[Entry]) -> Vec<Entry> {
        let known = self.history.borrow();
        let by_now = |entry: &Entry| {
            let same = |other: &&Entry| other.index.is_some() && other.index == entry.index;
            known.iter().find(same).unwrap_or(entry).clone()
        };
        stamped.iter().map(by_now).collect()
    }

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
        let shown = locations(&self.shown.borrow());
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

    /// Writes the history it stands for and the current scroll position into the entry the browser is showing, so leaving it — by a push, a traversal or a reload — can come back to both. A replace still waiting is written now, address and all.
    fn stamp_current(&self) {
        self.remember_scroll();
        if self.written.borrow().waiting.is_some() {
            self.write_replace(self.left_at());
            return;
        }
        let state = write_state(&self.shown.borrow(), self.left_at(), &self.format);
        self.write_history(
            "replaceState refused to stamp the current entry",
            |history| history.replace_state(&state, ""),
        );
    }

    fn remember_scroll(&self) {
        let shown = locations(&self.shown.borrow());
        let mut left = self.left_scrolls.borrow_mut();
        left.retain(|(history, _)| *history != shown);
        if left.len() == REMEMBERED_SCROLLS {
            left.remove(0);
        }
        left.push((shown, self.left_at()));
    }

    /// Where the page on top of `history` was scrolled to when it was last left, or its top for one that never was.
    fn left_scroll(&self, history: &[Location]) -> (f64, f64) {
        let left = self.left_scrolls.borrow();
        let known = left.iter().find(|(shown, _)| shown == history);
        known.map(|(_, scroll)| *scroll).unwrap_or_default()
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
        let Some(top) = top(&history) else {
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
        let Some(current) = self.current() else {
            return;
        };
        let stamped = read_state(&state, &self.format)
            .filter(|stamped| top(&stamped.entries) == Some(&current));
        let index = stamped.as_ref().map(|stamped| stamped.index);
        // A browser says twice that it moved between two fragments.
        if index.is_some() && index == self.shown.borrow().last().and_then(|shown| shown.index) {
            return;
        }
        // A replace still waiting was for the entry the browser has just left.
        self.cancel_waiting_replace();
        if let Some(stamped) = &stamped
            && self.going.get().map(|going| going.index) == index
        {
            return self.arrived(stamped);
        }
        self.going.set(None);
        self.waiting.take();
        self.remember_scroll();
        let known = self.history.borrow().clone();
        if self.left.borrow().is_none() || locations(&known) == platform_core::location_history() {
            *self.left.borrow_mut() = Some(Left {
                entries: known.clone(),
                index: self.at.get(),
                scroll: self.left_at(),
            });
        }
        let mut returns_to = None;
        match stamped {
            Some(stamped) => {
                self.at.set(stamped.index);
                let entries = self.as_known(&stamped.entries);
                if !self.shows_page_of(&locations(&entries)) {
                    returns_to = Some(stamped.scroll);
                }
                let is_behind = entries != stamped.entries;
                self.stand_on(entries);
                if is_behind {
                    self.write_replace(stamped.scroll);
                }
            }
            _ if top(&known) == Some(&current) => self.stand_on(known.clone()),
            _ => {
                let index = self.at.get() + 1;
                self.at.set(index);
                let mut entries = known.clone();
                entries.push(Entry {
                    location: current,
                    index: Some(index),
                });
                self.stand_on(entries);
                self.stamp_current();
            }
        }
        let history = locations(&self.history.borrow());
        if history != locations(&known) {
            platform_core::post_event(Event::LocationChanged { history });
        }
        // Asked for after the app has been told, so its first attempt finds the page of this entry up rather than the one left.
        if let Some(scroll) = returns_to {
            self.scroll.set(Some(scroll));
            self.restoring.scroll_to(scroll);
        }
    }

    /// The browser is at the entry the app asked it for.
    fn arrived(&self, stamped: &Stamped) {
        let mut entries = self.history.borrow().clone();
        for (entry, written) in entries.iter_mut().zip(&stamped.entries) {
            if entry.index.is_none() && entry.location == written.location {
                entry.index = written.index;
            }
        }
        // The page never left the screen, so it is not scrolled to where its entry was last written.
        let stayed = self.left.take().map(|left| left.scroll);
        if stayed.is_none() && !self.shows_page_of(&locations(&entries)) {
            self.scroll.set(Some(stamped.scroll));
            self.restoring.scroll_to(stamped.scroll);
        }
        let is_behind = entries != stamped.entries;
        self.stand_on(entries);
        if is_behind {
            self.write_replace(stayed.unwrap_or(stamped.scroll));
        }
        self.make_waiting();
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

/// The page being scrolled back to where an entry was left, over the frames that takes: only the last place asked for is gone to.
#[derive(Clone, Default)]
struct Restoring(Rc<Cell<u32>>);

impl Restoring {
    fn stop(&self) {
        self.0.set(self.0.get().wrapping_add(1));
    }

    /// Scrolls the page to a place once the app has drawn enough of the page to reach it: a page adopted from history is laid out over the next frames, and a position past its current end would be clamped short.
    fn scroll_to(&self, (x, y): (f64, f64)) {
        const FRAMES: u32 = 30;
        self.stop();
        let (last, asked) = (self.0.clone(), self.0.get());
        let attempt: FrameLoop = Rc::new(RefCell::new(None));
        let again = attempt.clone();
        let mut left = FRAMES;
        *attempt.borrow_mut() = Some(Closure::new(move || {
            let mut is_done = last.get() != asked;
            if !is_done {
                scroll_page_to(x, y);
                let (at_x, at_y) = scroll_position();
                left -= 1;
                is_done = ((at_x - x).abs() < 1.0 && (at_y - y).abs() < 1.0) || left == 0;
            }
            if is_done {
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
}

/// What an entry of the browser carries: the app's history as it was written, its own index in the browser's, and where its page was scrolled to.
struct Stamped {
    entries: Vec<Entry>,
    index: u32,
    scroll: (f64, f64),
}

fn write_state(entries: &[Entry], (x, y): (f64, f64), format: &LocationFormat) -> JsValue {
    let history: Array = entries
        .iter()
        .map(|entry| JsValue::from_str(&format.format(&entry.location)))
        .collect();
    let indexes: Array = entries
        .iter()
        .map(|entry| entry.index.map_or(JsValue::NULL, JsValue::from))
        .collect();
    let telar = Object::new();
    let _ = Reflect::set(&telar, &"history".into(), &history);
    let _ = Reflect::set(&telar, &"indexes".into(), &indexes);
    let _ = Reflect::set(&telar, &"scrollX".into(), &x.into());
    let _ = Reflect::set(&telar, &"scrollY".into(), &y.into());
    let state = Object::new();
    let _ = Reflect::set(&state, &STATE_KEY.into(), &telar);
    state.into()
}

fn read_state(state: &JsValue, format: &LocationFormat) -> Option<Stamped> {
    let telar = Reflect::get(state, &STATE_KEY.into()).ok()?;
    let list =
        |key: &str| -> Option<Array> { Reflect::get(&telar, &key.into()).ok()?.dyn_into().ok() };
    let (history, indexes) = (list("history")?, list("indexes")?);
    let entries: Vec<Entry> = history
        .iter()
        .zip(indexes.iter())
        .filter_map(|(address, index)| {
            Some(Entry {
                location: format.parse(&address.as_string()?)?,
                index: index.as_f64().map(|index| index as u32),
            })
        })
        .collect();
    let index = entries.last()?.index?;
    let number = |key: &str| {
        Reflect::get(&telar, &key.into())
            .ok()
            .and_then(|value| value.as_f64())
            .unwrap_or_default()
    };
    let scroll = (number("scrollX"), number("scrollY"));
    Some(Stamped {
        entries,
        index,
        scroll,
    })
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
