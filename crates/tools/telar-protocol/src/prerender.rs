//! What `cargo telar build --prerender` and an app built to prerender itself say to each other, and the state a prerendered page carries.
//!
//! The packager starts the app's own binary once per page with [`PRERENDER_ENV`] holding a [`PrerenderRequest`]; the app runs headless at that address, writes a [`PrerenderedPage`] where the request says, and exits. One process per page, because a page is what one browser tab loads: every page is built from nothing, the way the client that adopts it will be.
//!
//! A page is for whoever opens it, and what each of them sees is the app's to say. So once a page is written the app is started again for it with [`PrerenderRequest::views`]: it starts from the page as a client does, is told who is looking, and writes what each [`Reader`] is shown in a list of [`PageDocument`]s, for the packager to fit the page to them all.
//!
//! [`PrerenderState`] is the half the client reads back. It goes into the page as `<script type="application/json" id="telar-state">`, and holds every input the page was built from that the client could not otherwise know to be the same.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use semantics_core::LocaleTag;
use serde::{Deserialize, Serialize};

/// The variable the request travels in.
pub const PRERENDER_ENV: &str = "TELAR_PRERENDER";

/// The `id` of the script element a prerendered page carries its [`PrerenderState`] in.
pub const STATE_ELEMENT_ID: &str = "telar-state";

/// The version of [`PrerenderState`] this crate writes. A client reading a state of another version builds from nothing instead of adopting the page.
pub const STATE_VERSION: u32 = 2;

/// The surface a page is built for when the project names none in `[telar.web.prerender]`.
pub const DEFAULT_SURFACE: (u32, u32) = (1280, 800);

/// How long a page waits for its remote data when the project says nothing in `[telar.web.prerender]`, in seconds.
pub const DEFAULT_WAIT: u64 = 10;

/// Whether `segment` names one entry inside whatever directory it is joined to, on every platform: a single plain name, never a separator, a drive or UNC prefix, `.` or `..`.
pub fn is_contained_segment(segment: &str) -> bool {
    let mut components = Path::new(segment).components();
    let single_name = matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    );
    single_name && !segment.contains([':', '/', '\\', '\0'])
}

/// One page to build.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PrerenderRequest {
    /// Where the [`PrerenderedPage`] is written, as JSON.
    pub out: PathBuf,
    /// The place the page shows.
    pub page: PageRequest,
    /// The surface the page is laid out on, in CSS pixels.
    pub surface: Surface,
    /// What the reader is assumed to prefer.
    pub preferences: Preferences,
    /// The path the site is served under, with a leading and a closing `/`: what the page's links and the build's files are written under.
    #[serde(default = "root_path")]
    pub base: String,
    /// How long the page waits for the remote data it is to have, in seconds.
    #[serde(default = "default_wait")]
    pub wait: u64,
    /// What to write in place of the page: how it is shown to others, as a list of [`PageDocument`]s.
    #[serde(default)]
    pub views: Option<PageViews>,
}

/// A page already written, and who else is to be shown it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PageViews {
    /// The file that holds the [`PrerenderState`] the page was written with, as JSON.
    pub state: PathBuf,
    /// Who is shown the page, one after another: each as the change a running app is told of.
    pub readers: Vec<Reader>,
}

/// Whoever a page is shown to.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Reader {
    /// The surface they see it on.
    pub surface: Surface,
    /// What they prefer.
    pub preferences: Preferences,
}

fn default_wait() -> u64 {
    DEFAULT_WAIT
}

fn root_path() -> String {
    "/".to_string()
}

/// Which page a request is for.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageRequest {
    /// The page at `location`. A location naming no locale opens in whichever one the app settles on, as it does in a browser.
    At {
        /// The page to build.
        location: PageLocation,
    },
    /// What the app shows at an address it has no page for.
    NotFound,
}

/// A location as a page is addressed by: its path, and the locale it is shown in. Nothing a static file cannot stand for: no query, no anchor.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct PageLocation {
    /// The path segments below the site's root, in order; empty for the root page.
    pub segments: Vec<String>,
    /// The locale the page is shown in, when its address carries one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<LocaleTag>,
}

impl PageLocation {
    /// The page at the site's root, in no locale.
    pub fn root() -> Self {
        Self::default()
    }

    /// The same page in `locale`.
    pub fn in_locale(&self, locale: &LocaleTag) -> Self {
        Self {
            segments: self.segments.clone(),
            locale: Some(locale.clone()),
        }
    }

    /// Where the page's file goes under the site's root: its locale, then its segments, then `index.html`, which every static host serves for the directory's address with or without its closing `/`. `None` for a segment no file system path can hold.
    pub fn file(&self) -> Option<PathBuf> {
        let mut path = PathBuf::new();
        let locale = self.locale.as_ref().map(ToString::to_string);
        for segment in locale.iter().chain(&self.segments) {
            if !is_contained_segment(segment) {
                return None;
            }
            path.push(segment);
        }
        path.push("index.html");
        Some(path)
    }

    /// How many directories below the site's root the page's file is.
    pub fn depth(&self) -> usize {
        self.segments.len() + usize::from(self.locale.is_some())
    }
}

/// The size of the surface a page is laid out on.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
    /// The width in CSS pixels.
    pub width: u32,
    /// The height in CSS pixels.
    pub height: u32,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            width: DEFAULT_SURFACE.0,
            height: DEFAULT_SURFACE.1,
        }
    }
}

/// The system preferences a page is built under: the ones a reader nobody has asked yet is assumed to have. `None` is a preference left unknown, which is what a browser reports before the app has read it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Preferences {
    /// The color scheme the reader prefers.
    #[serde(default)]
    pub color_scheme: Option<platform_core::ColorScheme>,
    /// Whether the reader asks for reduced motion.
    #[serde(default)]
    pub reduced_motion: Option<bool>,
    /// Whether the reader asks for higher contrast.
    #[serde(default)]
    pub high_contrast: Option<bool>,
    /// Most preferred first.
    #[serde(default)]
    pub locales: Vec<LocaleTag>,
    /// How the reader has dates, times and numbers written, where they set it apart from their language.
    #[serde(default)]
    pub regional: platform_core::RegionalPreferences,
}

/// What a page shows one reader.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct PageDocument {
    /// The attributes the element the app fills carries, escaped and each with a leading space, as they are written inside its start tag.
    pub host_attributes_html: String,
    /// What the page's `<head>` needs for the content to look as it will once the app runs.
    pub head: String,
    /// The content of the element the app fills.
    pub markup: String,
}

/// One page, as the app built it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PrerenderedPage {
    /// The language the page is in, when the app set one.
    pub lang: Option<LocaleTag>,
    /// The surface's title as the platform would show it: the app's, or the page's within it.
    pub title: String,
    /// What the page shows.
    pub document: PageDocument,
    /// Every input the page was built from, for the client to start from the same ones.
    pub state: PrerenderState,
    /// The page the address settled on, which is another than the one asked for where the app sends whoever opens it elsewhere. `None` for the page an address with no page of its own is served.
    pub shown: Option<PageLocation>,
    /// Every page the app declared while it ran at this one (see `Route::pages`), with no locale.
    pub pages: Vec<PageLocation>,
    /// The links of the page to an address no page of the app has.
    pub dead_links: Vec<PageLink>,
    /// The links of the page to a named place on a page, for whoever has them all to check.
    pub anchor_links: Vec<AnchorLink>,
    /// The names of the places on the page a link can go to.
    pub anchors: Vec<String>,
    /// The locales its address carries, as `follow_location_locale` bound them.
    pub locales: Vec<LocaleTag>,
    /// The locale an address falls back to when nothing chooses another, as `follow_location_locale` bound it.
    #[serde(default)]
    pub base_locale: Option<LocaleTag>,
    /// Whether the last two frames were the same, which is when the page is what the app shows rather than a moment on the way there.
    pub settled: bool,
    /// The remote data the page was to have and could not, each with why.
    #[serde(default)]
    pub unanswered: Vec<String>,
}

/// A link a page draws.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PageLink {
    /// What it says: its name, or the words drawn in it. Empty for a picture with no name.
    pub words: String,
    /// Where it goes: the address the page writes, or `#` and the name for a place on the page the link is on.
    pub address: String,
}

/// A link to a named place on a page.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AnchorLink {
    /// The link itself.
    pub link: PageLink,
    /// The page the place is on, or `None` for the one the link is on.
    pub page: Option<PageLocation>,
    /// The name of the place.
    pub anchor: String,
}

impl PrerenderedPage {
    /// Whether the app left the address of `asked` for that of another page. The locale is set aside, since an address that names none is opened in the one the app chooses.
    pub fn is_elsewhere(&self, asked: &PageLocation) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|shown| shown.segments != asked.segments)
    }
}

/// What a prerendered page was built from: the inputs a client starts from to build the same tree, in the same order, and so the same elements with the same ids.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PrerenderState {
    /// [`STATE_VERSION`] when it was written.
    pub version: u32,
    /// The address the page was built at, as the app writes it with no base path (`/es/projects`); `None` for the page an address with no page of its own is served.
    pub location: Option<String>,
    /// The locale the app was in.
    pub locale: Option<LocaleTag>,
    /// What the reader was assumed to prefer.
    pub preferences: Preferences,
    /// The surface the page was laid out on.
    pub surface: Surface,
    /// The value of every keyed signal the tree read, as JSON by key: the `.rsx` signals of a build that keys them, each `hot_signal`, the theme's mode and scheme preference, and the remote data the page was written with.
    pub signals: BTreeMap<String, String>,
}

#[cfg(test)]
#[path = "prerender.test.rs"]
mod tests;
