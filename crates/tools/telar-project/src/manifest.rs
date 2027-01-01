//! `telar.toml`, as one schema.
//!
//! One struct with `deny_unknown_fields` at **every** level, so a misspelled key is refused rather than read as a setting left off, and a [`load`](TelarManifest::load) that says which key it could not place.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use icons_core::{IconId, IconIdError};
use platform_core::AppId;
use semantics_core::LocaleTag;
use serde::Deserialize;
use telar_protocol::{Preferences, Reader, RendererChoice, Surface, WindowSection};

use crate::assets::{AssetKind, IdBaking};
use crate::fonts::FontDeclaration;
use crate::former_tags::FormerTag;
use crate::icons::{IconMode, IconsSection};
use crate::prelude::PreludeEntry;
use crate::previews::PreviewsSection;
use crate::rust_views::ViewsSection;
use crate::web::{OgImage, ThemeColor, WebHost};

/// The file this describes, in the package root.
pub const MANIFEST_FILENAME: &str = "telar.toml";

/// The dev-session settings: the window `cargo telar dev` opens, and whether it draws the overlay.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DevSection {
    /// The window the dev session opens.
    #[serde(default)]
    pub window: Option<WindowSection>,
    /// Whether the dev session draws the devtools overlay.
    #[serde(default)]
    pub devtools: Option<bool>,
    /// The command a dev session opens a place in a source file with, as one line of arguments with `{file}`, `{line}` and `{column}` in them: `"zed {file}:{line}:{column}"`. Run without a shell. `TELAR_EDITOR` overrides it, and with neither it is `code --goto {file}:{line}:{column}`.
    #[serde(default)]
    pub editor: Option<String>,
}

impl DevSection {
    fn over(self, base: Self) -> Self {
        Self {
            window: match (self.window, base.window) {
                (Some(own), Some(base)) => Some(window_over(own, base)),
                (own, base) => own.or(base),
            },
            devtools: self.devtools.or(base.devtools),
            editor: self.editor.or(base.editor),
        }
    }
}

fn window_over(own: WindowSection, base: WindowSection) -> WindowSection {
    WindowSection {
        title: own.title.or(base.title),
        width: own.width.or(base.width),
        height: own.height.or(base.height),
        decorations: own.decorations.or(base.decorations),
        resizable: own.resizable.or(base.resizable),
        transparent: own.transparent.or(base.transparent),
        fullscreen: own.fullscreen.or(base.fullscreen),
        position: own.position.or(base.position),
    }
}

/// One catalog discovery source: a directory name, or `false` to turn the source off. `true` is the default directory.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(try_from = "RawCatalogDir")]
pub enum CatalogDir {
    /// The source is off.
    Disabled,
    /// The source is read from its default directory.
    Default,
    /// The source is read from this directory, relative to the package root.
    Named(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCatalogDir {
    Enabled(bool),
    Named(String),
}

impl TryFrom<RawCatalogDir> for CatalogDir {
    type Error = String;

    fn try_from(raw: RawCatalogDir) -> Result<Self, String> {
        match raw {
            RawCatalogDir::Enabled(false) => Ok(Self::Disabled),
            RawCatalogDir::Enabled(true) => Ok(Self::Default),
            RawCatalogDir::Named(name) if name.is_empty() => {
                Err("a directory name, or `false` to turn the source off".to_string())
            }
            RawCatalogDir::Named(name) => Ok(Self::Named(name)),
        }
    }
}

impl CatalogDir {
    fn resolve(this: Option<&Self>, default: &str) -> Option<String> {
        match this {
            None | Some(Self::Default) => Some(default.to_string()),
            Some(Self::Disabled) => None,
            Some(Self::Named(name)) => Some(name.clone()),
        }
    }
}

/// Keys of a `[telar]` table once written under another name, each with its table and the one name it has now.
const FORMER_KEYS: &[(&str, &str, &str)] = &[
    ("i18n", "root", "root_dir"),
    ("i18n", "scan", "scan_dir"),
    ("i18n", "default", "default_locale"),
    ("web", "description", "description_key"),
];

/// Why each former key `manifest` writes is refused, naming the one to write.
fn former_key_problems(manifest: &toml::Table) -> Vec<String> {
    let telar = manifest.get("telar");
    FORMER_KEYS
        .iter()
        .filter(|(table, former, _)| {
            telar
                .and_then(|telar| telar.get(table)?.get(former))
                .is_some()
        })
        .map(|(table, former, now)| {
            format!("`[telar.{table}] {former}` is spelled `{now}`: a key has one name")
        })
        .collect()
}

/// Where translation catalogs are discovered. Both sources may be active at once; either set to `false` is off.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct I18nSection {
    /// The project-wide catalog directory, joined onto the package root. Default `"locales"`.
    pub root_dir: Option<CatalogDir>,
    /// The directory name looked for recursively under `src/`, for catalogs kept beside the module that reads them. Default `"i18n"`.
    pub scan_dir: Option<CatalogDir>,
    /// The locale a lookup falls back to. `None` means `en` if present, else the first tag found.
    pub default_locale: Option<LocaleTag>,
}

/// What only means something to a browser build: `[telar.web]`, read by `cargo telar build --target web` and `dev --target web` and by nothing else.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WebSection {
    /// The page template, joined onto the package root. Default `"web/index.html"`, falling back to the built-in page when that file does not exist.
    pub template: Option<String>,
    /// The directory copied verbatim into the output, joined onto the package root. Default `"web/public"`.
    pub public: Option<String>,
    /// The scheme and host the site is served at (`"https://example.com"`): what canonical links, alternate-language links, Open Graph URLs and the sitemap are written against.
    pub origin: Option<String>,
    /// The path the site is served under. Default `"/"`.
    pub base: Option<String>,
    /// The catalog key a page's description is read from, in the page's own locale.
    pub description_key: Option<String>,
    /// The picture a link preview shows: a file of the site or a full URL, for every locale or per locale.
    pub og_image: Option<OgImage>,
    /// The color a browser paints its interface in before the app has drawn.
    pub theme_color: Option<ThemeColor>,
    /// The host the output is shaped for. Default `"static"`.
    pub host: Option<WebHost>,
    /// What `cargo telar build --target web --prerender` builds each page under.
    #[serde(default)]
    pub prerender: PrerenderSection,
}

impl WebSection {
    const DEFAULT_TEMPLATE: &str = "web/index.html";
    const DEFAULT_PUBLIC: &str = "web/public";

    /// The template to expand, and whether the project named it rather than leaving the default.
    pub fn template_path(&self, package_root: &Path) -> (PathBuf, bool) {
        Self::resolve(
            package_root,
            self.template.as_deref(),
            Self::DEFAULT_TEMPLATE,
        )
    }

    /// The directory to copy, and whether the project named it rather than leaving the default.
    pub fn public_dir(&self, package_root: &Path) -> (PathBuf, bool) {
        Self::resolve(package_root, self.public.as_deref(), Self::DEFAULT_PUBLIC)
    }

    fn resolve(package_root: &Path, named: Option<&str>, default: &str) -> (PathBuf, bool) {
        (package_root.join(named.unwrap_or(default)), named.is_some())
    }
}

/// `[telar.web.prerender]`: the readers a page written ahead of time is written for, before anybody has asked the browser. The page itself is the first width and the first color scheme's, and is fitted to every other. Each preference left out is one the page is built not knowing, as a browser that has not answered yet would report it.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PrerenderSection {
    /// The surface widths in CSS pixels, the page's own first. Each serves from itself up to the next. Default [`Self::DEFAULT_WIDTHS`]; read through [`Self::widths`].
    pub widths: Option<Vec<u32>>,
    /// The surface height in CSS pixels, at every width. Default 800.
    pub height: Option<u32>,
    /// The color schemes readers prefer, the page's own first. Default both, light first; read through [`Self::color_schemes`].
    pub color_schemes: Option<Vec<platform_core::ColorScheme>>,
    /// Whether the reader asks for reduced motion; unset leaves it unknown.
    pub reduced_motion: Option<bool>,
    /// Whether the reader asks for higher contrast; unset leaves it unknown.
    pub high_contrast: Option<bool>,
    /// The system locales assumed, most preferred first.
    #[serde(default)]
    pub locales: Vec<LocaleTag>,
    /// How the reader has dates, times and numbers written, as the keywords of a locale's `-u-` extension (`"fw-mon-hc-h23"`); each one unset is left to the page's locale.
    #[serde(default)]
    pub regional: platform_core::RegionalPreferences,
    /// What a link that leads nowhere does to the build. Default `"warn"`; read through [`Self::dead_links`].
    pub dead_links: Option<DeadLinks>,
    /// How long a page waits for the remote data it is to have, in seconds. Default 10; read through [`Self::wait`].
    pub wait: Option<u64>,
}

/// What a link to an address the app has no page for, or to a place its page does not name, does to a build that writes its pages ahead.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DeadLinks {
    /// The build names each one and goes on.
    #[default]
    Warn,
    /// The build names every one and fails.
    Deny,
}

impl PrerenderSection {
    /// The widths a page is written for where the project names none: the page's own, then the narrowest phone in use, the sizes most phones come in, a large phone, a tablet upright and on its side, and the two sizes most larger screens come in.
    pub const DEFAULT_WIDTHS: [u32; 9] = [1280, 320, 360, 390, 430, 768, 1024, 1536, 1920];

    /// The surface widths a page is written for, its own first.
    pub fn widths(&self) -> &[u32] {
        self.widths.as_deref().unwrap_or(&Self::DEFAULT_WIDTHS)
    }

    /// The color schemes a page is written for, its own first.
    pub fn color_schemes(&self) -> &[platform_core::ColorScheme] {
        self.color_schemes
            .as_deref()
            .unwrap_or(&platform_core::ColorScheme::ALL)
    }

    /// What a link that leads nowhere does to the build.
    pub fn dead_links(&self) -> DeadLinks {
        self.dead_links.unwrap_or_default()
    }

    /// How long a page waits for the remote data it is to have, in seconds.
    pub fn wait(&self) -> u64 {
        self.wait.unwrap_or(telar_protocol::DEFAULT_WAIT)
    }

    /// The surface a page is laid out on.
    pub fn surface(&self) -> Surface {
        let fallback = Surface::default();
        self.surface_at(self.widths().first().copied().unwrap_or(fallback.width))
    }

    fn surface_at(&self, width: u32) -> Surface {
        Surface {
            width,
            height: self.height.unwrap_or(Surface::default().height),
        }
    }

    /// Everybody else a page is shown to, by the width they see it at: each color scheme at each width, but for the one the page is written for.
    pub fn readers(&self) -> Vec<Vec<Reader>> {
        let own = (self.surface(), self.preferences());
        let at_width = |width: &u32| -> Vec<Reader> {
            let schemes = self.color_schemes().iter();
            schemes
                .map(|scheme| (self.surface_at(*width), self.preferring(Some(*scheme))))
                .filter(|reader| *reader != own)
                .map(|(surface, preferences)| Reader {
                    surface,
                    preferences,
                })
                .collect()
        };
        let widths = self.widths().iter().map(at_width);
        widths.filter(|readers| !readers.is_empty()).collect()
    }

    /// Everything wrong with the table that the schema alone cannot see, one message each.
    pub(crate) fn problems(&self) -> Vec<String> {
        fn is_repeated<T: PartialEq>(values: &[T]) -> bool {
            (1..values.len()).any(|at| values[..at].contains(&values[at]))
        }
        let widths = self.widths();
        let schemes = self.color_schemes();
        let mut problems = Vec::new();
        if widths.is_empty() || widths.contains(&0) || is_repeated(widths) {
            problems.push(format!(
                "`[telar.web.prerender] widths = {widths:?}` is not a list of different widths, like [1280, 390], with the page's own first"
            ));
        }
        if schemes.is_empty() || is_repeated(schemes) {
            problems.push(
                "`[telar.web.prerender] color_schemes` is not a list of different schemes, like [\"light\", \"dark\"], with the page's own first"
                    .to_string(),
            );
        }
        problems
    }

    fn over(self, base: Self) -> Self {
        Self {
            widths: self.widths.or(base.widths),
            height: self.height.or(base.height),
            color_schemes: self.color_schemes.or(base.color_schemes),
            reduced_motion: self.reduced_motion.or(base.reduced_motion),
            high_contrast: self.high_contrast.or(base.high_contrast),
            locales: if self.locales.is_empty() {
                base.locales
            } else {
                self.locales
            },
            regional: self.regional.or(base.regional),
            dead_links: self.dead_links.or(base.dead_links),
            wait: self.wait.or(base.wait),
        }
    }

    /// The preferences a page is built under.
    pub fn preferences(&self) -> Preferences {
        self.preferring(self.color_schemes().first().copied())
    }

    fn preferring(&self, color_scheme: Option<platform_core::ColorScheme>) -> Preferences {
        Preferences {
            color_scheme,
            reduced_motion: self.reduced_motion,
            high_contrast: self.high_contrast,
            locales: self.locales.clone(),
            regional: self.regional,
        }
    }
}

/// The `[telar]` table.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TelarSection {
    /// The id the system knows this application by, `"org.example.Notes"`: the class of its windows, its `.desktop` file, its macOS bundle id and its Android package. Read through [`Self::known_as`], which answers for a package that names none.
    ///
    /// Never inherited: two applications of a workspace under one id would be one application to the system. A library may not set it, since it is no application.
    pub app_id: Option<AppId>,
    /// The renderer backend this package builds for.
    pub backend: Option<RendererChoice>,
    /// The directory a baked `src:"…"` resolves against, joined onto the package root. Default `"assets"`.
    pub assets: Option<String>,
    /// The theme type this package's components resolve `use_theme` against. A library may not set it, since it cannot name the theme type of an application that depends on it.
    pub theme: Option<String>,
    /// The crates whose items every `.rsx` of this package can name as tags, glob-imported after `telar`'s and before the package's own. `None` inherits the workspace's, except in a library, and `[]` declares none, so a package can opt out of a crate its workspace shares. Read through [`Self::prelude`] or [`crate::resolve_prelude`].
    pub prelude: Option<Vec<PreludeEntry>>,
    /// Whether this package is a library other crates depend on, such as a plugin written in `.rsx`. Compiled as a dependency, its `.rsx` is wired read-only from the Plain artifact it ships, and its `t!` lets the application override each string under the package's name.
    ///
    /// Never inherited: a workspace sharing one `telar.toml` holds applications too, and what a package is cannot be a default. Nor does a library inherit anything else; see [`TelarManifest::load`].
    #[serde(default)]
    pub library: bool,
    /// The `[telar.dev]` table.
    #[serde(default)]
    pub dev: DevSection,
    /// The `[telar.i18n]` table.
    #[serde(default)]
    pub i18n: I18nSection,
    /// The `[telar.web]` table.
    #[serde(default)]
    pub web: WebSection,
    /// The faces this project ships, one entry per file. See [`FontDeclaration`].
    #[serde(default)]
    pub fonts: Vec<FontDeclaration>,
    /// The crates whose previews `app!` lists after the package's own, and the viewports and matrices its previews name.
    #[serde(default)]
    pub previews: PreviewsSection,
    /// Where the ids of `telar-icons`' `icon` tag resolve and whether they are baked. `None` bakes nothing: every id is then left for a runtime source.
    pub icons: Option<IconsSection>,
    /// Whether the package keeps its views in `.rsx`, checked by `cargo telar check`. Never inherited: the modules it names are this package's.
    #[serde(default)]
    pub views: ViewsSection,
    /// The tags this package's components once had, each with the call written in its place, or `false` when nothing took it, so that a view of a package still writing one is told. Never inherited: they are this package's.
    #[serde(default)]
    pub former_tags: BTreeMap<String, FormerTag>,
}

/// The whole file.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TelarManifest {
    /// The `[telar]` table.
    #[serde(default)]
    pub telar: TelarSection,
}

/// Why a `telar.toml` could not be read.
#[derive(Debug)]
pub enum ManifestError {
    /// The file is there and does not parse, or names something the schema has no place for. The message is serde's, which names the key and the line.
    Invalid {
        /// The `telar.toml` that failed.
        path: PathBuf,
        /// What serde said about it.
        message: String,
    },
    /// The file exists and could not be read as text: a directory, a file that is not UTF-8, one the process may not open.
    Unreadable {
        /// The `telar.toml` that could not be read.
        path: PathBuf,
        /// The I/O error that stopped the read.
        source: std::io::Error,
    },
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Unreadable { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for ManifestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Invalid { .. } => None,
            Self::Unreadable { source, .. } => Some(source),
        }
    }
}

impl TelarManifest {
    /// Reads `<package_root>/telar.toml`, over the workspace root's if there is one.
    ///
    /// A package with no manifest gets the defaults — every setting here has one, and a project that configures nothing is the common case. A manifest that *exists* and cannot be understood is an error, so an unreadable file or a misspelled key never reads as "not configured".
    ///
    /// Settings are inherited key by key, so a workspace declares its theme, backend and catalogs once and a package overrides only what differs from its siblings. Every package of a workspace answering the same way is the common case, and saying it eight times is how the eight drift apart.
    ///
    /// A `[telar] library` inherits nothing: it ships its artifact transpiled against its own manifest, and once published there is no workspace above it, or there is an application's, when a copy is vendored into one. Either way the answer would differ from the one the artifact was written under.
    pub fn load(package_root: &Path) -> Result<Self, ManifestError> {
        let own = Self::read(package_root)?;
        let library = own.as_ref().is_some_and(|own| own.telar.library);
        let app_id = own.as_ref().and_then(|own| own.telar.app_id.clone());
        let views = own.as_ref().map(|own| own.telar.views.clone());
        let former_tags = own.as_ref().map(|own| own.telar.former_tags.clone());
        let inherited = Self::workspace_dir(package_root, library)
            .map(|root| Self::read(&root))
            .transpose()?
            .flatten();
        let mut manifest = match (own, inherited) {
            (Some(own), Some(base)) => Self {
                telar: own.telar.over(base.telar),
            },
            (own, base) => own.or(base).unwrap_or_default(),
        };
        manifest.telar.library = library;
        manifest.telar.app_id = app_id;
        manifest.telar.views = views.unwrap_or_default();
        manifest.telar.former_tags = former_tags.unwrap_or_default();
        let problems: Vec<String> = manifest
            .telar
            .web
            .problems()
            .into_iter()
            .chain(manifest.telar.icons.iter().flat_map(IconsSection::problems))
            .chain(manifest.telar.previews.problems())
            .collect();
        if !problems.is_empty() {
            return Err(ManifestError::Invalid {
                path: package_root.join(MANIFEST_FILENAME),
                message: problems.join("; "),
            });
        }
        Ok(manifest)
    }

    /// Every `telar.toml` [`load`](Self::load) reads for `package_root` that exists: the package's own, then the workspace's it inherits from, which a library has none of. What a build has to track to notice an inherited setting changing.
    pub fn files(package_root: &Path) -> Vec<PathBuf> {
        let library = Self::read(package_root)
            .ok()
            .flatten()
            .is_some_and(|own| own.telar.library);
        let workspace = Self::workspace_dir(package_root, library);
        std::iter::once(package_root.to_path_buf())
            .chain(workspace)
            .map(|dir| dir.join(MANIFEST_FILENAME))
            .filter(|path| path.is_file())
            .collect()
    }

    fn workspace_dir(package_root: &Path, library: bool) -> Option<PathBuf> {
        if library {
            return None;
        }
        crate::find_workspace_root(package_root).filter(|root| root != package_root)
    }

    fn read(dir: &Path) -> Result<Option<Self>, ManifestError> {
        let path = dir.join(MANIFEST_FILENAME);
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(ManifestError::Unreadable { path, source }),
        };
        let invalid = |message: String| ManifestError::Invalid {
            path: path.clone(),
            message,
        };
        let written: toml::Table = toml::from_str(&content).map_err(|e| invalid(e.to_string()))?;
        let former = former_key_problems(&written);
        if !former.is_empty() {
            return Err(invalid(former.join("; ")));
        }
        let manifest: Self = toml::from_str(&content).map_err(|e| invalid(e.to_string()))?;
        let problems: Vec<String> = manifest
            .telar
            .fonts
            .iter()
            .flat_map(FontDeclaration::problems)
            .chain(crate::prelude::problems(manifest.telar.prelude()))
            .chain(manifest.telar.library_theme_problem())
            .chain(manifest.telar.library_app_id_problem())
            .chain(manifest.telar.previews.file_problems())
            .chain(crate::former_tags::problems(&manifest.telar.former_tags))
            .collect();
        if !problems.is_empty() {
            return Err(ManifestError::Invalid {
                path,
                message: problems.join("; "),
            });
        }
        Ok(Some(manifest))
    }
}

impl TelarSection {
    /// This table's own keys, falling back to `base` key by key.
    fn over(self, base: Self) -> Self {
        Self {
            app_id: self.app_id,
            backend: self.backend.or(base.backend),
            assets: self.assets.or(base.assets),
            theme: self.theme.or(base.theme),
            prelude: self.prelude.or(base.prelude),
            library: self.library,
            dev: self.dev.over(base.dev),
            i18n: I18nSection {
                root_dir: self.i18n.root_dir.or(base.i18n.root_dir),
                scan_dir: self.i18n.scan_dir.or(base.i18n.scan_dir),
                default_locale: self.i18n.default_locale.or(base.i18n.default_locale),
            },
            web: WebSection {
                template: self.web.template.or(base.web.template),
                public: self.web.public.or(base.web.public),
                origin: self.web.origin.or(base.web.origin),
                base: self.web.base.or(base.web.base),
                description_key: self.web.description_key.or(base.web.description_key),
                og_image: self.web.og_image.or(base.web.og_image),
                theme_color: self.web.theme_color.or(base.web.theme_color),
                host: self.web.host.or(base.web.host),
                prerender: self.web.prerender.over(base.web.prerender),
            },
            // Whole rather than merged: a package naming any face of its own is declaring the set it ships.
            fonts: if self.fonts.is_empty() {
                base.fonts
            } else {
                self.fonts
            },
            previews: self.previews.over(base.previews),
            // Whole rather than merged: a package naming any source of its own is declaring where all of its icons come from.
            icons: self.icons.or(base.icons),
            views: self.views,
            former_tags: self.former_tags,
        }
    }

    /// Why a library naming a theme type is refused. It ships one artifact for every application that will depend on it, and none of their theme types is known when it is transpiled, so its `$theme` reads the `ThemeTokens` vocabulary every theme answers instead.
    fn library_theme_problem(&self) -> Option<String> {
        let theme = self.theme.as_deref().filter(|_| self.library)?;
        Some(format!(
            "`[telar] theme = \"{theme}\"` cannot be set in a `[telar] library`: a library is compiled into applications whose theme types it cannot name, so its `$theme.x` reads the shared `ThemeTokens` tokens instead. Remove the `theme` key"
        ))
    }

    fn library_app_id_problem(&self) -> Option<String> {
        let id = self.app_id.as_ref().filter(|_| self.library)?;
        Some(format!(
            "`[telar] app_id = \"{id}\"` cannot be set in a `[telar] library`: the id is the application's it is compiled into. Remove the `app_id` key"
        ))
    }

    /// The id the system knows `package`, the one this table configures, by: its `app_id`, or the one an application that names none gets from its package.
    pub fn known_as(&self, package: &str) -> AppId {
        self.app_id
            .clone()
            .unwrap_or_else(|| AppId::for_package(package))
    }

    /// What this package does with the ids its `.rsx` gives `kind`'s prop, as the `[telar.<section>]` that configures the kind says. A path kind, and a component kind whose section is absent, bakes nothing.
    pub fn id_baking(&self, kind: AssetKind) -> IdBaking {
        match kind {
            AssetKind::Icon => match self.icons.as_ref().map(IconsSection::mode) {
                Some(IconMode::Baked) => IdBaking::Required,
                Some(IconMode::Both) => IdBaking::Literals,
                Some(IconMode::Runtime) | None => IdBaking::Off,
            },
            AssetKind::Svg | AssetKind::Image => IdBaking::Off,
        }
    }

    /// The icon `written` names, spelled the way the bake keys it: `set:name`, with a bare name read in `[telar.icons] default_set`. `None` where the package configures no icons, whose ids then reach the component as written.
    pub fn canonical_icon_id(&self, written: &str) -> Option<Result<IconId, IconIdError>> {
        Some(self.icons.as_ref()?.icon_id(written))
    }

    /// How far the modules discovered in this package reach: a library keeps its own to itself, an application exposes them to its benches and integration tests.
    pub fn module_visibility(&self) -> crate::ModuleVisibility {
        match self.library {
            true => crate::ModuleVisibility::Crate,
            false => crate::ModuleVisibility::Public,
        }
    }

    /// The crates this package's `.rsx` glob-imports, in the order declared.
    pub fn prelude(&self) -> &[PreludeEntry] {
        self.prelude.as_deref().unwrap_or_default()
    }

    /// The directory a baked `src:"…"` resolves against, joined onto `package_root`.
    pub fn assets_root(&self, package_root: &Path) -> PathBuf {
        package_root.join(self.assets.as_deref().unwrap_or("assets"))
    }

    /// The project-wide catalog directory, or `None` when `[telar.i18n] root_dir = false` turns it off.
    pub fn locales_root(&self, package_root: &Path) -> Option<PathBuf> {
        CatalogDir::resolve(self.i18n.root_dir.as_ref(), "locales")
            .map(|root| package_root.join(root))
    }

    /// The directory name looked for under `src/` for co-located catalogs, or `None` when `[telar.i18n] scan_dir = false` turns the scan off.
    pub fn catalog_scan_dir(&self) -> Option<String> {
        CatalogDir::resolve(self.i18n.scan_dir.as_ref(), "i18n")
    }

    /// The locale a lookup falls back to, if the project names one.
    pub fn default_locale(&self) -> Option<LocaleTag> {
        self.i18n.default_locale.clone()
    }
}

#[cfg(test)]
#[path = "manifest.test.rs"]
mod tests;
