//! `cargo telar build --target web --prerender`: every page of the site written ahead of time, by the app itself.
//!
//! The app is built once more for the machine running the build, with `telar/prerender`, and started once per page with the request in [`PRERENDER_ENV`], and once more for each width the page is fitted to. What it writes back is filled into the same template the build already expanded, so a prerendered page differs from the plain one only in what the host element holds, the state it carries and the page's own language and title.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use telar_project::{DeadLinks, PrerenderSection};
use telar_protocol::{
    PRERENDER_ENV, PageDocument, PageLocation, PageRequest, PageViews, PrerenderRequest,
    PrerenderState, PrerenderedPage, Reader,
};

use crate::runner::artifacts::{self, build_with_diagnostics, with_json_messages};
use crate::runner::config::ResolvedPackage;

use super::assets;
use super::fitting;
use super::in_order::in_order;
use super::negotiation;
use super::page::Page;
use super::site::{PageMeta, Site, SitePages};

/// The page a static host serves for an address it has no file for.
pub(super) const NOT_FOUND_FILE: &str = "404.html";

/// Builds the app's own binary for this machine, with the frontend `frontend` names and `telar/prerender`, and returns where cargo put it.
pub(super) fn build_host_binary(
    cargo_args: &[String],
    frontend: &[String],
    package: &ResolvedPackage,
) -> Result<PathBuf, String> {
    let args = host_binary_args(cargo_args, frontend);
    eprintln!("[cargo-telar] Building the app for this machine, to prerender its pages...");
    let (succeeded, report) = build_with_diagnostics(Command::new("cargo").args(&args));
    if !succeeded {
        return Err("the prerender build failed".to_string());
    }
    artifacts::binary(
        report.artifacts(),
        &package.package_dir,
        package.default_run.as_deref(),
    )
    .map_err(|e| format!("{e} The prerender runs the binary whose `main` calls `run()`."))
}

fn host_binary_args(cargo_args: &[String], frontend: &[String]) -> Vec<String> {
    let mut args = vec!["build".to_string(), "--bins".to_string()];
    args.extend(cargo_args.iter().cloned());
    args.extend(frontend.iter().cloned());
    args.push("--features".to_string());
    args.push("telar/prerender".to_string());
    with_json_messages(&mut args);
    args
}

/// Every page to write once the app has said which it has: each of its pages in each locale its address carries, or each page once when it carries none.
fn plan(discovered: &PrerenderedPage) -> Vec<PageLocation> {
    let mut pages: BTreeSet<PageLocation> = discovered
        .pages
        .iter()
        .map(|page| PageLocation {
            segments: page.segments.clone(),
            locale: None,
        })
        .collect();
    pages.insert(PageLocation::root());
    if discovered.locales.is_empty() {
        return pages.into_iter().collect();
    }
    discovered
        .locales
        .iter()
        .flat_map(|locale| pages.iter().map(move |page| page.in_locale(locale)))
        .collect()
}

/// Runs the app for each page of the site and writes them into `out`; see [`write_site`].
pub(super) fn write_pages(
    out: &Path,
    base: &Page,
    template: &str,
    binary: &Path,
    package_root: &Path,
    settings: &PrerenderSection,
    site: &Site,
) -> Result<SitePages, String> {
    let scratch = crate::runner::scratch::scratch_dir("prerender")?;
    let app = HostApp {
        binary,
        package_root,
        scratch: scratch.path(),
        settings,
        base: site.base(),
        started: AtomicUsize::new(0),
    };
    let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    write_site(out, base, template, site, settings, threads, app)
}

/// Who says what each page of a site shows.
trait PageSource: Sync {
    /// The page `request` names, as it is written.
    fn page(&self, request: &PageRequest) -> Result<PrerenderedPage, String>;

    /// What each of `readers` is shown of the page `request` names, which was written with `state`.
    fn views(
        &self,
        request: &PageRequest,
        state: &PrerenderState,
        readers: &[Reader],
    ) -> Result<Vec<PageDocument>, String>;
}

/// The app's own binary, started once for each thing asked of it.
struct HostApp<'a> {
    binary: &'a Path,
    package_root: &'a Path,
    scratch: &'a Path,
    settings: &'a PrerenderSection,
    base: &'a str,
    started: AtomicUsize,
}

impl HostApp<'_> {
    fn run<T: serde::de::DeserializeOwned>(
        &self,
        page: &PageRequest,
        index: usize,
        views: Option<PageViews>,
    ) -> Result<T, String> {
        let request = PrerenderRequest {
            out: self.scratch.join(format!("page-{index}.json")),
            page: page.clone(),
            surface: self.settings.surface(),
            preferences: self.settings.preferences(),
            base: self.base.to_string(),
            wait: self.settings.wait(),
            views,
        };
        prerender(self.binary, self.package_root, &request)
    }

    fn next_index(&self) -> usize {
        self.started.fetch_add(1, Ordering::Relaxed)
    }
}

impl PageSource for HostApp<'_> {
    fn page(&self, request: &PageRequest) -> Result<PrerenderedPage, String> {
        self.run(request, self.next_index(), None)
    }

    fn views(
        &self,
        request: &PageRequest,
        state: &PrerenderState,
        readers: &[Reader],
    ) -> Result<Vec<PageDocument>, String> {
        let index = self.next_index();
        let held = self.scratch.join(format!("state-{index}.json"));
        let json = serde_json::to_vec(state).map_err(|e| e.to_string())?;
        std::fs::write(&held, json)
            .map_err(|e| format!("could not write {}: {e}", held.display()))?;
        let views = PageViews {
            state: held,
            readers: readers.to_vec(),
        };
        self.run(request, index, Some(views))
    }
}

/// Writes every page `source` gives for the site into `out`, over the plain `index.html` the build already wrote, and a `404.html`, each fitted to every reader of the `settings`, and says which it wrote.
///
/// Under an address that carries a locale, `/` is no page of its own: the root page negotiates the reader's locale and sends them to its root.
///
/// A page whose address the app leaves for another is not written: its file would show, at that address, what the app never shows there. The root of a locale is still written plain, since the root page sends readers to it.
fn write_site(
    out: &Path,
    base: &Page,
    template: &str,
    site: &Site,
    settings: &PrerenderSection,
    threads: NonZeroUsize,
    source: impl PageSource,
) -> Result<SitePages, String> {
    let root = source.page(&asking_for(&PageLocation::root()))?;
    let mut pages = site_pages(&root);
    let locations = std::mem::take(&mut pages.pages);
    let is_root = |location: &PageLocation| *location == PageLocation::root();
    let requests: Vec<PageRequest> = locations
        .iter()
        .filter(|location| !is_root(location))
        .map(asking_for)
        .chain([PageRequest::NotFound])
        .collect();
    let mut results = in_order(&requests, threads, |request| source.page(request))?;
    let not_found = results
        .pop()
        .expect("the page for a missing address is asked for last");
    if locations.iter().any(is_root) {
        results.insert(0, root);
    }
    let mut written = Vec::with_capacity(locations.len());
    for (location, page) in locations.into_iter().zip(results) {
        note_unsettled(&asking_for(&location), &page);
        if !page.is_elsewhere(&location) {
            written.push((location, page));
            continue;
        }
        eprintln!("[cargo-telar] {}", skipped(&location, &page));
        if let (Some(locale), true) = (&location.locale, location.segments.is_empty()) {
            let mut plain = base.clone();
            plain.lang = locale.clone();
            plain.dir = i18n_core::Direction::for_locale(locale);
            write_page(
                &out.join(locale.to_string()).join("index.html"),
                &plain,
                template,
                false,
            )?;
        }
    }
    note_unsettled(&PageRequest::NotFound, &not_found);
    let unanswered = unanswered_of(&written, &not_found);
    for said in &unanswered {
        eprintln!("[cargo-telar] {said}");
    }
    if !unanswered.is_empty() {
        return Err(format!(
            "{} page(s) could not be written with the data they are to have",
            unanswered.len()
        ));
    }
    let dead = dead_links_of(&written, &not_found);
    for link in &dead {
        eprintln!("[cargo-telar] {link}");
    }
    if settings.dead_links() == DeadLinks::Deny && !dead.is_empty() {
        return Err(format!(
            "{} link(s) lead nowhere, which `[telar.web.prerender] dead_links = \"deny\"` does not allow",
            dead.len()
        ));
    }
    let stylesheets = fit(&written, &not_found, settings, threads, &source)?;
    pages.pages = written.iter().map(|(at, _)| at.clone()).collect();
    let mut root_titles = BTreeMap::new();
    for ((location, page), stylesheet) in written.iter().zip(&stylesheets) {
        if let (Some(locale), true) = (&location.locale, location.segments.is_empty()) {
            root_titles.insert(locale.clone(), page.title.clone());
        }
        let Some(file) = location.file() else {
            continue;
        };
        let mut filled = page_for(base, page, site, Some(location), &pages);
        filled.head.insert(0, stylesheet.clone());
        write_page(
            &out.join(file),
            &filled,
            template,
            location == &PageLocation::root(),
        )?;
    }
    if let Some(base_locale) = &pages.base_locale {
        let html = negotiation::root_page(site, &pages, base_locale, &root_titles);
        std::fs::write(out.join("index.html"), html)
            .map_err(|e| format!("could not write {}: {e}", out.join("index.html").display()))?;
    }
    let mut filled = page_for(base, &not_found, site, None, &pages);
    filled.head.splice(0..0, stylesheets.last().cloned());
    write_page(&out.join(NOT_FOUND_FILE), &filled, template, false)?;
    Ok(pages)
}

/// The stylesheet that fits each page of the site to every reader of the `settings`, the last the one for a missing address, telling what each leaves as it was written.
fn fit(
    written: &[(PageLocation, PrerenderedPage)],
    not_found: &PrerenderedPage,
    settings: &PrerenderSection,
    threads: NonZeroUsize,
    source: &impl PageSource,
) -> Result<Vec<String>, String> {
    let readers = settings.readers();
    let pages: Vec<(PageRequest, &PrerenderedPage)> = written
        .iter()
        .map(|(location, page)| (asking_for(location), page))
        .chain([(PageRequest::NotFound, not_found)])
        .collect();
    let asked: Vec<_> = pages
        .iter()
        .flat_map(|(request, page)| readers.iter().map(move |at| (request, &page.state, at)))
        .collect();
    let mut views = in_order(&asked, threads, |(request, state, readers)| {
        let shown = source.views(request, state, readers)?;
        Ok::<_, String>(readers.iter().cloned().zip(shown).collect::<Vec<_>>())
    })?
    .into_iter();
    let mut misfits = Vec::new();
    let mut stylesheets = Vec::new();
    for (request, page) in &pages {
        let shown: Vec<(Reader, PageDocument)> =
            views.by_ref().take(readers.len()).flatten().collect();
        let fitted = fitting::fit(page, &shown);
        stylesheets.push(fitted.stylesheet);
        misfits.push((describe(request), fitted.misfits));
    }
    for said in fitting::told(&misfits) {
        eprintln!("[cargo-telar] {said}");
    }
    Ok(stylesheets)
}

/// What is said of each page that was to have remote data and has not: written as it stands, it would show an error to whoever opens it.
fn unanswered_of(
    written: &[(PageLocation, PrerenderedPage)],
    not_found: &PrerenderedPage,
) -> Vec<String> {
    written
        .iter()
        .map(|(location, page)| (asking_for(location), page))
        .chain([(PageRequest::NotFound, not_found)])
        .filter(|(_, page)| !page.unanswered.is_empty())
        .map(|(request, page)| {
            let said = page.unanswered.join("; ");
            format!("{} is to have {said}", describe(&request))
        })
        .collect()
}

/// A link that leads nowhere, by the first page it was seen on.
struct DeadLink {
    said: String,
    /// The pages it is on, by their place among those written.
    pages: BTreeSet<usize>,
}

/// What is said of each link of the site that leads nowhere, once per address: to no page of the app, or to a place its page does not name. A page not among `written` is not known to lack a name.
fn dead_links_of(
    written: &[(PageLocation, PrerenderedPage)],
    not_found: &PrerenderedPage,
) -> Vec<String> {
    let places: BTreeMap<&PageLocation, &[String]> = written
        .iter()
        .map(|(location, page)| (location, page.anchors.as_slice()))
        .collect();
    let mut order: Vec<&str> = Vec::new();
    let mut dead: BTreeMap<&str, DeadLink> = BTreeMap::new();
    let pages = written
        .iter()
        .map(|(location, page)| (asking_for(location), page))
        .chain([(PageRequest::NotFound, not_found)]);
    for (at, (request, page)) in pages.enumerate() {
        let to_no_page = page
            .dead_links
            .iter()
            .map(|link| (link, "which is no page of the app".to_string()));
        let to_no_place = page.anchor_links.iter().filter_map(|to| {
            let names = match &to.page {
                None => page.anchors.as_slice(),
                Some(target) => places.get(target).copied()?,
            };
            let why = format!("and no place on that page is named `{}`", to.anchor);
            (!names.contains(&to.anchor)).then_some((&to.link, why))
        });
        for (link, why) in to_no_page.chain(to_no_place) {
            let found = dead.entry(&link.address).or_insert_with(|| {
                order.push(&link.address);
                let on = describe(&request);
                let words = match link.words.is_empty() {
                    true => "a link with no name".to_string(),
                    false => format!("the link \"{}\"", link.words),
                };
                DeadLink {
                    said: format!("{on}: {words} goes to {}, {why}", link.address),
                    pages: BTreeSet::new(),
                }
            });
            found.pages.insert(at);
        }
    }
    order
        .iter()
        .map(|address| &dead[address])
        .map(|link| match link.pages.len() - 1 {
            0 => link.said.clone(),
            more => format!("{} (and from {more} more page(s))", link.said),
        })
        .collect()
}

fn asking_for(location: &PageLocation) -> PageRequest {
    PageRequest::At {
        location: location.clone(),
    }
}

/// Why the page at `location` is not written, for whoever listed it.
fn skipped(location: &PageLocation, page: &PrerenderedPage) -> String {
    let shown = page.state.location.as_deref().unwrap_or("/");
    let advice = match location.segments.is_empty() {
        true => "it is left to the running app",
        false => "mark its route `unlisted` if it is not to be written ahead",
    };
    format!(
        "skipping {}: the app goes to {shown} from there; {advice}",
        describe(&asking_for(location))
    )
}

/// The pages to write once the app has said which it has, and the locales its address carries; a page no file path can hold is left out, with a note.
fn site_pages(root: &PrerenderedPage) -> SitePages {
    let pages = plan(root)
        .into_iter()
        .filter(|location| {
            let held = location.file().is_some();
            if !held {
                eprintln!(
                    "[cargo-telar] skipping the page at /{}: a segment no file path can hold",
                    location.segments.join("/")
                );
            }
            held
        })
        .collect();
    let base_locale = match root.locales.is_empty() {
        true => None,
        false => root
            .base_locale
            .clone()
            .or_else(|| root.locales.first().cloned()),
    };
    SitePages {
        pages,
        locales: root.locales.clone(),
        base_locale,
        not_found: true,
        page_dirs: Vec::new(),
    }
}

/// Runs the app once for `request` and reads back what it wrote.
fn prerender<T: serde::de::DeserializeOwned>(
    binary: &Path,
    package_root: &Path,
    request: &PrerenderRequest,
) -> Result<T, String> {
    let encoded = serde_json::to_string(request).map_err(|e| e.to_string())?;
    let status = Command::new(binary)
        .env(PRERENDER_ENV, encoded)
        .current_dir(package_root)
        .status()
        .map_err(|e| format!("could not start {}: {e}", binary.display()))?;
    if !status.success() {
        return Err(format!(
            "the app exited with {status} while prerendering {}",
            describe(&request.page)
        ));
    }
    let raw = std::fs::read(&request.out)
        .map_err(|e| format!("could not read {}: {e}", request.out.display()))?;
    serde_json::from_slice(&raw).map_err(|e| {
        format!(
            "the page the app wrote for {} could not be read: {e}",
            describe(&request.page)
        )
    })
}

fn note_unsettled(request: &PageRequest, page: &PrerenderedPage) {
    if !page.settled {
        eprintln!(
            "[cargo-telar] {} was still changing when it was written; it holds the frame it had reached",
            describe(request)
        );
    }
}

fn describe(page: &PageRequest) -> String {
    match page {
        PageRequest::At { location } => {
            let locale = location
                .locale
                .as_ref()
                .map(|locale| format!("/{locale}"))
                .unwrap_or_default();
            format!("the page at {locale}/{}", location.segments.join("/"))
        }
        PageRequest::NotFound => "the page for a missing address".to_string(),
    }
}

/// The plain page with what the app wrote for one place filled in, and the tags that describe it. `location` is `None` for the page served at any address.
fn page_for(
    base: &Page,
    page: &PrerenderedPage,
    site: &Site,
    location: Option<&PageLocation>,
    pages: &SitePages,
) -> Page {
    let mut filled = base.clone();
    if let Some(lang) = &page.lang {
        filled.lang = lang.clone();
        filled.dir = i18n_core::Direction::for_locale(lang);
    }
    if !page.title.is_empty() {
        filled.title = page.title.clone();
    }
    filled.base = site.base().to_string();
    filled.meta = site.head_tags(&PageMeta {
        title: &filled.title,
        lang: &filled.lang,
        location,
        pages,
    });
    filled.host = page.document.host_attributes_html.clone();
    filled.head.push(page.document.head.clone());
    filled.prerendered = page.document.markup.clone();
    filled.state = serde_json::to_value(&page.state).ok();
    filled
}

pub(super) fn write_page(
    path: &Path,
    page: &Page,
    template: &str,
    replace: bool,
) -> Result<(), String> {
    let html = page
        .render(template)
        .map_err(|e| format!("the page template: {e}"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    if replace {
        return std::fs::write(path, html)
            .map_err(|e| format!("could not write {}: {e}", path.display()));
    }
    assets::write_new(path, html.as_bytes())
}

#[cfg(test)]
#[path = "prerender.test.rs"]
mod tests;
