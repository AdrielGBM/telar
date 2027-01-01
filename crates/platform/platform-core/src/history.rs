//! The app's side of its address: the history the platform last reported, whoever follows it, and the moves reported back.
//!
//! One history per app. A browser tab, an activity and a command line each carry one address, so the store is per thread rather than per surface: a window opened beside the primary one has nothing of its own to report.
//!
//! A location's fragment names an anchor on a page, not a page. Following one adds an entry to the platform's history — back returns to where the reader was — but the follower only ever sees pages: an entry that names an anchor on the page before it is that same page.
//!
//! A location's locale names the language a page is shown in, not a page either. An app that binds one ([`bind_location_locale`]) has its whole history written in a single locale: the one its address was opened at, or the one the app switched to since. The follower never sees it.

use std::rc::Rc;

use semantics_core::LocaleTag;

use crate::{HistoryStep, HistoryUpdate, Location, WindowCommand, push_window_command};

/// Whether the app went where the platform's history did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adoption {
    /// It shows the pages it was handed, or what it has in their place.
    Shown,
    /// It is still where it was, asking a person about work they would lose. Once they choose to go, the move is made as the app's own.
    Held,
}

/// What keeps the app's pages in step with its address — in practice a route stack, and in practice `Navigator::follow_location`.
///
/// It sees pages only: every location it is handed or asked to open carries no fragment and no locale, and an anchor followed on a page is not an entry of its own here (see the module docs).
pub trait HistoryFollower {
    /// The platform's pages are now `history`: the address the app was opened at, a back or forward, a link opened into the running app. The follower shows them, or says it [holds](Adoption::Held) the person where they were, and the platform then goes back there.
    fn adopt(&self, history: &[Location]) -> Adoption;

    /// Opens `location` as a new entry, unless it is the place already shown, which adds none. `false` when there is no page for it.
    fn push(&self, location: &Location) -> bool;

    /// Shows `location` in place of the current entry. `false` when there is no page for it.
    fn replace(&self, location: &Location) -> bool;

    /// Steps one entry back. `false` at the first one, and `true` too where the page asks before it goes.
    fn back(&self) -> bool;

    /// Whether [`back`](Self::back) has an entry to step to. Read as a signal is, by whoever tracks it.
    fn can_back(&self) -> bool;

    /// Starts what the page at `location` will read, since a person is about to follow a link to it, and opens nothing. Nothing by default.
    fn prepare(&self, _location: &Location) {}

    /// Every page this follower has an address for that stands on its own — no locale, no anchor — for a tool that visits each one: a prerender writing a page per location, a sitemap. Empty when it cannot say.
    fn pages(&self) -> Vec<Location> {
        Vec::new()
    }

    /// Whether `location` is a page of the app, for a tool that checks where its links go. `true` when it cannot say.
    fn has_page(&self, _location: &Location) -> bool {
        true
    }
}

/// What keeps the app's language in step with the locale its address carries — in practice `telar::follow_location_locale`.
pub trait LocaleFollower {
    /// The locale to write an address in when the one the app opened at names none. One of the locales bound with it.
    fn choose(&self) -> LocaleTag;

    /// The address now names `locale`: the one the app was opened or linked at, or the one a link went to. The app shows it.
    fn adopt(&self, locale: &LocaleTag);
}

/// Names one [`follow_location_history`] registration, for [`unfollow_location_history`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryFollowerId(u64);

type AnchorRevealer = Rc<dyn Fn(&str)>;
type HistoryListener = Rc<dyn Fn()>;

struct Locales {
    available: Vec<LocaleTag>,
    follower: Rc<dyn LocaleFollower>,
    /// `None` until the history opens, when the address or the follower names one.
    current: Option<LocaleTag>,
}

impl Locales {
    fn carried(&self, locale: &LocaleTag) -> Option<LocaleTag> {
        self.available.contains(locale).then(|| locale.clone())
    }
}

#[derive(Default)]
struct Hub {
    history: Vec<Location>,
    follower: Option<(HistoryFollowerId, Rc<dyn HistoryFollower>)>,
    next_id: u64,
    revealer: Option<AnchorRevealer>,
    listener: Option<HistoryListener>,
    /// An anchor asked for before anything could reveal it: the fragment the app was opened at.
    unrevealed: Option<String>,
    /// An anchor to add on top once the follower reports the page it is on, for a push that names another page's anchor.
    arriving: Option<Location>,
    locales: Option<Locales>,
    /// Whether the platform has named the history the app opened on. A locale the app sets before then does not outrank the one the address names.
    opened: bool,
}

impl Hub {
    fn in_locale(&self, location: Location) -> Location {
        match self.locales.as_ref().and_then(|l| l.current.clone()) {
            Some(locale) => location.with_locale(locale),
            None => location,
        }
    }

    fn all_in_locale(&self, history: Vec<Location>) -> Vec<Location> {
        history
            .into_iter()
            .map(|location| self.in_locale(location))
            .collect()
    }

    /// Rewrites the whole history in the locale the address carries, answering with it when that changed anything.
    fn restamp(&mut self) -> Option<Vec<Location>> {
        let history = self.all_in_locale(self.history.clone());
        let changed = history != self.history;
        self.history = history.clone();
        changed.then_some(history)
    }
}

reactive_local::dropless_thread_local! {
    static HUB: released Hub = Hub::default();
}

fn with_hub<R>(f: impl FnOnce(&mut Hub) -> R) -> R {
    HUB.with(|hub| f(&mut hub.borrow_mut()))
}

fn follower() -> Option<Rc<dyn HistoryFollower>> {
    with_hub(|hub| hub.follower.as_ref().map(|(_, follower)| follower.clone()))
}

/// The page `location` shows: without the anchor it names and the locale it is shown in.
fn page_of(location: &Location) -> Location {
    location.clone().without_fragment().without_locale()
}

/// Whether `location` names an anchor on `page`, the page shown before it, rather than a page of its own.
fn folds_into(location: &Location, page: Option<&Location>) -> bool {
    location.fragment().is_some() && page == Some(&page_of(location))
}

/// The pages `history` shows, root-first: each entry without its anchor and its locale, and an entry that names an anchor on the page before it folded into that page.
pub fn pages_of(history: &[Location]) -> Vec<Location> {
    let mut pages: Vec<Location> = Vec::with_capacity(history.len());
    for location in history {
        if !folds_into(location, pages.last()) {
            pages.push(page_of(location));
        }
    }
    pages
}

/// The whole history that shows `pages`: the entries of `current` for every page the two share from the root, anchors included, then the rest of `pages`.
fn history_showing(current: &[Location], pages: &[Location]) -> Vec<Location> {
    let mut kept = Vec::with_capacity(current.len().max(pages.len()));
    let mut shown: Vec<Location> = Vec::new();
    for location in current {
        if !folds_into(location, shown.last()) {
            let page = page_of(location);
            if pages.get(shown.len()) != Some(&page) {
                break;
            }
            shown.push(page);
        }
        kept.push(location.clone());
    }
    kept.extend(pages[shown.len()..].iter().cloned());
    kept
}

/// The app's history, root-first, as the platform last reported it or was last told — anchor entries included, every entry in the locale the address carries. Empty until a platform names one.
pub fn location_history() -> Vec<Location> {
    with_hub(|hub| hub.history.clone())
}

/// Hands over the history the platform reports — the one it opened on, or one it moved to by itself — and tells the follower the pages it shows. Arriving at an entry that names an anchor reveals it. The runner calls this; a test or a tool with no platform can call it to stand in for one.
///
/// With a locale bound, the first history settles the app's locale: the one its top entry names, or the follower's choice when it names none. Every later one is shown in the locale the app is in, and an entry that names another — one a browser returns to from before a switch — is rewritten in place.
///
/// A follower that [holds](Adoption::Held) the person where they were has the history put back, and the platform told to [stay](HistoryStep::Stay) there.
pub fn receive_location_history(history: Vec<Location>) {
    let opening = with_hub(|hub| !std::mem::replace(&mut hub.opened, true));
    if opening {
        settle_locale(history.last().and_then(Location::locale));
    }
    let (shown, arrived_at, before) = with_hub(|hub| {
        let shown = hub.all_in_locale(history.clone());
        let before = std::mem::replace(&mut hub.history, shown.clone());
        hub.arriving = None;
        let arrived_at = shown
            .last()
            .filter(|top| before.last() != Some(*top))
            .and_then(|top| top.fragment().map(str::to_owned));
        (shown, arrived_at, before)
    });
    let adoption = follower().map_or(Adoption::Shown, |follower| {
        follower.adopt(&pages_of(&shown))
    });
    if adoption == Adoption::Held {
        with_hub(|hub| hub.history = before.clone());
        push_window_command(WindowCommand::Navigate(HistoryUpdate {
            step: HistoryStep::Stay,
            history: before,
        }));
        return;
    }
    announce();
    if shown != history {
        replace_on_platform(location_history());
    }
    if let Some(anchor) = arrived_at {
        request_reveal(anchor);
    }
}

/// The follower's pages are now `pages`; the platform is told the step that gets its history there, if there is one. The anchor entries of the pages that stay are kept.
pub fn report_location_history(pages: Vec<Location>) {
    let history = with_hub(|hub| history_showing(&hub.history, &pages));
    report_arriving(history, HistoryUpdate::between);
}

/// The follower went to `pages`, a stack of its own that is no step from the one it was on, as the one of another tab is. Each page is a new entry on top of what the platform shows, so going back there returns to the stack left: a [visit](HistoryStep::Visit). Pages that are the ones shown already add nothing.
pub fn visit_location_history(pages: Vec<Location>) {
    if pages_of(&location_history()) == pages {
        return report_location_history(pages);
    }
    report_arriving(pages, |from, to| {
        let step = match from.is_empty() {
            true => HistoryStep::Replace,
            false => HistoryStep::Visit(to.len()),
        };
        Some(HistoryUpdate {
            step,
            history: to.to_vec(),
        })
    });
}

/// The follower went back to `pages`, the stack it was on before its last [visit](visit_location_history), and the platform steps back over every entry of the one it leaves.
pub fn return_to_location_history(pages: Vec<Location>) {
    if pages_of(&location_history()) == pages {
        return;
    }
    report_arriving(pages, |from, to| {
        Some(HistoryUpdate {
            step: HistoryStep::Back(from.len()),
            history: to.to_vec(),
        })
    });
}

/// Moves to `history` in the locale the address carries, by the step `between` finds, adding the anchor that was waiting for the page it ends on.
fn report_arriving(
    mut history: Vec<Location>,
    between: impl FnOnce(&[Location], &[Location]) -> Option<HistoryUpdate>,
) {
    let arrived = with_hub(|hub| {
        let is_at = |anchor: &mut Location| history.last().map(page_of) == Some(page_of(anchor));
        let arrived = hub.arriving.take_if(is_at);
        history.extend(arrived.clone());
        history = hub.all_in_locale(std::mem::take(&mut history));
        arrived
    });
    report_step(history, between);
    if let Some(fragment) = arrived.as_ref().and_then(Location::fragment) {
        request_reveal(fragment.to_owned());
    }
}

fn report_history(history: Vec<Location>) {
    report_step(history, HistoryUpdate::between);
}

fn report_step(
    history: Vec<Location>,
    between: impl FnOnce(&[Location], &[Location]) -> Option<HistoryUpdate>,
) {
    let update = with_hub(|hub| {
        let update = between(&hub.history, &history)?;
        hub.history = history;
        Some(update)
    });
    if let Some(update) = update {
        announce();
        push_window_command(WindowCommand::Navigate(update));
    }
}

fn replace_on_platform(history: Vec<Location>) {
    push_window_command(WindowCommand::Navigate(HistoryUpdate {
        step: HistoryStep::Replace,
        history,
    }));
}

/// The follower could not show the pages the platform reported as they were — an entry it has no page for, an address it writes differently — and shows `pages` instead. The platform's current entry is rewritten to match, never stepped back: the entries a user came from stay where they were.
pub fn rewrite_location_history(pages: Vec<Location>) {
    let changed = with_hub(|hub| {
        let history = hub.all_in_locale(history_showing(&hub.history, &pages));
        let changed = hub.history != history;
        hub.history = history.clone();
        changed.then_some(history)
    });
    if let Some(history) = changed {
        announce();
        replace_on_platform(history);
    }
}

/// Opens `location` as a new entry: through the follower, which opens the page for it, or straight onto the platform's history when nothing follows it. `false` when the follower has no page for it. The place being shown is open already, so going to it adds no entry.
///
/// A location that names an anchor opens its page if that is not the one shown, then adds the anchor as an entry of its own and reveals it once it is there.
///
/// A location that names one of the bound locales switches the app to it first, rewriting the entry shown rather than adding one; a link to the place being shown, in another language, goes no further than that.
pub fn push_location(location: Location) -> bool {
    let Some(location) = arrive_in_locale(location) else {
        return true;
    };
    let Some(anchor) = location.fragment().map(str::to_owned) else {
        return push_page(location);
    };
    let page = location.clone().without_fragment();
    if current_page().as_ref() == Some(&page) {
        push_page_anchor(&anchor);
        return true;
    }
    with_hub(|hub| hub.arriving = Some(location));
    let pushed = push_page(page);
    if !pushed {
        with_hub(|hub| hub.arriving = None);
    }
    pushed
}

fn push_page(location: Location) -> bool {
    if let Some(follower) = follower() {
        return follower.push(&location);
    }
    if current_page().as_ref() != Some(&location) {
        report_location_history(pages_with(|pages| pages.push(location)));
    }
    true
}

/// Shows `location` in place of the current entry, the same way [`push_location`] opens one.
pub fn replace_location(location: Location) -> bool {
    let Some(location) = arrive_in_locale(location) else {
        return true;
    };
    let location = location.without_fragment();
    if let Some(follower) = follower() {
        return follower.replace(&location);
    }
    report_location_history(pages_with(|pages| {
        pages.pop();
        pages.push(location);
    }));
    true
}

/// Switches to the locale `location` names, and answers with the place it names in no locale; `None` when the switch was the whole of the move, because that place is the one shown.
fn arrive_in_locale(location: Location) -> Option<Location> {
    let Some(locale) = location.locale().cloned() else {
        return Some(location);
    };
    let place = location.without_locale();
    if !switch_locale(&locale, true) {
        return Some(place);
    }
    let shown = location_history().pop().map(Location::without_locale);
    (shown.as_ref() != Some(&place)).then_some(place)
}

/// Steps the app's history one entry back. `false` at its first entry, where going back is the platform's to decide, and `true` where the page asks about unsaved work before it goes, since the person was answered.
///
/// An entry that names an anchor is stepped back over like any other, leaving the page where it is.
pub fn history_back() -> bool {
    let history = location_history();
    if history.len() >= 2 && history.last().and_then(Location::fragment).is_some() {
        let mut back = history;
        back.pop();
        let returned_to = back.last().and_then(Location::fragment).map(str::to_owned);
        report_history(back);
        if let Some(anchor) = returned_to {
            request_reveal(anchor);
        }
        return true;
    }
    if let Some(follower) = follower() {
        return follower.back();
    }
    let mut pages = pages_of(&history);
    if pages.len() < 2 {
        return false;
    }
    pages.pop();
    report_location_history(pages);
    true
}

/// Whether [`history_back`] has an entry to step to. What the follower says is read as a signal is; for the rest, [`set_history_listener`] says when to ask again.
pub fn history_can_back() -> bool {
    let history = location_history();
    if history.len() >= 2 && history.last().and_then(Location::fragment).is_some() {
        return true;
    }
    follower().map_or_else(|| pages_of(&history).len() >= 2, |it| it.can_back())
}

/// Makes `listener` hear that the app's history changed, or who follows it, in place of any before it. Installed by whoever turns [`history_can_back`] into something a view follows.
pub fn set_history_listener(listener: impl Fn() + 'static) {
    with_hub(|hub| hub.listener = Some(Rc::new(listener)));
}

fn announce() {
    if let Some(listener) = with_hub(|hub| hub.listener.clone()) {
        listener();
    }
}

/// `history` with `location` opened on top, as a link the system hands a running app opens it. The place being shown is open already, so a link to it adds no entry.
pub fn history_with_link(mut history: Vec<Location>, location: Location) -> Vec<Location> {
    let place = |location: &Location| location.clone().without_locale();
    if history.last().map(place) != Some(place(&location)) {
        history.push(location);
    }
    history
}

fn pages_with(change: impl FnOnce(&mut Vec<Location>)) -> Vec<Location> {
    let mut pages = pages_of(&location_history());
    change(&mut pages);
    pages
}

fn current_page() -> Option<Location> {
    pages_of(&location_history()).pop()
}

/// Adds an entry naming the anchor `name` on the page being shown, and reveals it. Following the same anchor twice adds it once.
///
/// What following a link to an anchor does: the reader's place before it becomes an entry back returns to, and the address names where they went, as a same-page link does on the web.
pub fn push_page_anchor(name: &str) {
    let page = current_page().unwrap_or_default();
    let entry = with_hub(|hub| hub.in_locale(page.with_fragment(name)));
    let mut history = location_history();
    if history.last() != Some(&entry) {
        history.push(entry);
        report_history(history);
    }
    request_reveal(name.to_owned());
}

/// The anchor `from` is now called `to` — a name that follows the locale, after a language switch — so every entry naming it names it by its new name, and the platform's entry is rewritten to match. What `page_anchor:` reports when the name it reads changes.
pub fn rename_page_anchor(from: &str, to: &str) {
    if from == to {
        return;
    }
    let renamed = |location: Location| match location.fragment() {
        Some(fragment) if fragment == from => location.with_fragment(to),
        _ => location,
    };
    let changed = with_hub(|hub| {
        if hub.unrevealed.as_deref() == Some(from) {
            hub.unrevealed = Some(to.to_owned());
        }
        hub.arriving = hub.arriving.take().map(renamed);
        let history: Vec<Location> = hub.history.iter().cloned().map(renamed).collect();
        let changed = hub.history != history;
        hub.history = history.clone();
        changed.then_some(history)
    });
    if let Some(history) = changed {
        replace_on_platform(history);
    }
}

/// Makes `revealer` what reveals an anchor the history arrives at, and hands it the one the app was opened at if nothing could reveal that yet. Installed by the tree's anchor registry.
pub fn set_page_anchor_revealer(revealer: impl Fn(&str) + 'static) {
    let pending = with_hub(|hub| {
        hub.revealer = Some(Rc::new(revealer));
        hub.unrevealed.take()
    });
    if let Some(anchor) = pending {
        request_reveal(anchor);
    }
}

fn request_reveal(anchor: String) {
    let revealer = with_hub(|hub| {
        let revealer = hub.revealer.clone();
        if revealer.is_none() {
            hub.unrevealed = Some(anchor.clone());
        }
        revealer
    });
    if let Some(reveal) = revealer {
        reveal(&anchor);
    }
}

/// Makes `follower` the one the app's history is kept in step with, replacing any before it.
pub fn follow_location_history(follower: Rc<dyn HistoryFollower>) -> HistoryFollowerId {
    let id = with_hub(|hub| {
        hub.next_id += 1;
        let id = HistoryFollowerId(hub.next_id);
        hub.follower = Some((id, follower));
        id
    });
    announce();
    id
}

/// Whether `id` is still the follower: no later [`follow_location_history`] has replaced it and it has not stopped.
pub fn is_following_location_history(id: HistoryFollowerId) -> bool {
    with_hub(|hub| {
        hub.follower
            .as_ref()
            .is_some_and(|(current, _)| *current == id)
    })
}

/// Stops following, if `id` is still the follower: one that was replaced since has nothing left to withdraw.
pub fn unfollow_location_history(id: HistoryFollowerId) {
    if is_following_location_history(id) {
        let withdrawn = with_hub(|hub| hub.follower.take());
        drop(withdrawn);
        announce();
    }
}

/// Makes the app's address carry its locale, as one of `available`, with `follower` keeping the app's language in step with it. Replaces any binding before it; an app that never binds one has addresses with no locale in them.
///
/// Bound before the history opens — the usual place is the app's setup — the address the app opens at decides the locale. Bound after, the history it already has does, and is rewritten in that locale.
pub fn bind_location_locale(available: Vec<LocaleTag>, follower: Rc<dyn LocaleFollower>) {
    let opened = with_hub(|hub| {
        let kept = hub.locales.take().and_then(|locales| locales.current);
        let mut locales = Locales {
            available,
            follower,
            current: None,
        };
        locales.current = kept.and_then(|locale| locales.carried(&locale));
        hub.locales = Some(locales);
        hub.opened
    });
    if !opened {
        return;
    }
    if location_locale().is_none() {
        let named = location_history()
            .last()
            .and_then(|top| top.locale().cloned());
        settle_locale(named.as_ref());
    }
    if let Some(history) = with_hub(Hub::restamp) {
        replace_on_platform(history);
    }
}

/// Every page the follower of the app's address declares, as [`HistoryFollower::pages`] names them: the places a prerender writes, once per locale the address carries. Empty while nothing follows the address, or when the follower cannot say.
pub fn location_pages() -> Vec<Location> {
    follower()
        .map(|follower| follower.pages())
        .unwrap_or_default()
}

/// Has the follower of the app's address start what the page `location` shows will read, without going there, as [`HistoryFollower::prepare`] does: what a link asks for once a person is about to follow it. The page being shown has started already.
pub fn prepare_location(location: &Location) {
    let page = page_of(location);
    if let Some(follower) = follower()
        && current_page().as_ref() != Some(&page)
    {
        follower.prepare(&page);
    }
}

/// Whether `location` is a page of the app, whatever anchor it names and locale it is shown in, as [`HistoryFollower::has_page`] answers. `true` while nothing follows the address, since nobody can say.
pub fn location_has_page(location: &Location) -> bool {
    follower().is_none_or(|follower| follower.has_page(&page_of(location)))
}

/// The locales the app's addresses carry, as [`bind_location_locale`] declared them. Empty for an app whose addresses carry none.
pub fn location_locales() -> Vec<LocaleTag> {
    with_hub(|hub| {
        hub.locales
            .as_ref()
            .map(|locales| locales.available.clone())
            .unwrap_or_default()
    })
}

/// The locale the app's address is written in, once the history it opened on settled one.
pub fn location_locale() -> Option<LocaleTag> {
    with_hub(|hub| hub.locales.as_ref().and_then(|l| l.current.clone()))
}

/// The app is now shown in `locale`: its address is rewritten in it, keeping the page and the anchor, in place of the entry shown rather than as a new one. Nothing happens for a locale the address does not carry, or before the history opens, when the address the app was opened at decides.
pub fn set_location_locale(locale: &LocaleTag) {
    switch_locale(locale, false);
}

/// `location` as the app's address writes it: in the locale the address carries, unless it names one of its own.
pub(crate) fn in_location_locale(location: Location) -> Location {
    if location.locale().is_some() {
        return location;
    }
    with_hub(|hub| hub.in_locale(location))
}

/// Settles the locale the history opens in: `named` when it is one of the bound locales, the follower's choice otherwise. The follower is told either way.
fn settle_locale(named: Option<&LocaleTag>) {
    let Some((follower, named)) = with_hub(|hub| {
        let locales = hub.locales.as_ref()?;
        Some((
            locales.follower.clone(),
            named.and_then(|locale| locales.carried(locale)),
        ))
    }) else {
        return;
    };
    let chosen = named.unwrap_or_else(|| follower.choose());
    let settled = with_hub(|hub| {
        let locales = hub.locales.as_mut()?;
        let locale = locales
            .carried(&chosen)
            .or_else(|| locales.available.first().cloned())?;
        locales.current = Some(locale.clone());
        Some(locale)
    });
    if let Some(locale) = settled {
        follower.adopt(&locale);
    }
}

/// Writes the whole history in `locale` and tells the platform, and the follower too when `adopt`. `false` when the address does not carry `locale`: none is bound, it is not one of them, or the history has not opened.
fn switch_locale(locale: &LocaleTag, adopt: bool) -> bool {
    let Some((switched, changed)) = with_hub(|hub| {
        if !hub.opened {
            return None;
        }
        let locales = hub.locales.as_mut()?;
        let locale = locales.carried(locale)?;
        if locales.current.as_ref() == Some(&locale) {
            return Some((None, None));
        }
        locales.current = Some(locale.clone());
        let follower = locales.follower.clone();
        Some((Some((follower, locale)), hub.restamp()))
    }) else {
        return false;
    };
    if let Some(history) = changed {
        replace_on_platform(history);
    }
    if adopt && let Some((follower, locale)) = switched {
        follower.adopt(&locale);
    }
    true
}

#[cfg(test)]
#[path = "history.test.rs"]
mod tests;
