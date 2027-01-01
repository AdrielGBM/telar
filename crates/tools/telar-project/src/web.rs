//! The keys of `[telar.web]` that describe the site rather than the build: where it is served, what it says about itself to a crawler or a link preview, and which host its output is shaped for.

use std::collections::BTreeMap;

use semantics_core::LocaleTag;
use serde::Deserialize;

use crate::manifest::WebSection;

/// The static host a browser build is shaped for: the files it writes beside the site, and whether it precompresses.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WebHost {
    /// Any server that maps paths to files. Release builds carry `.br`/`.gz` copies for one that serves them.
    #[default]
    Static,
    /// Cloudflare Pages: `_headers`, `_redirects`, and a worker answering `/`; no precompressed copies, since the edge compresses.
    CloudflarePages,
    /// Cloudflare Workers with static assets: what Pages reads, but for how the worker is told apart from the files, which the project's `wrangler` file says.
    CloudflareWorkers,
}

impl WebHost {
    /// The word `host` is written as.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::CloudflarePages => "cloudflare-pages",
            Self::CloudflareWorkers => "cloudflare-workers",
        }
    }

    /// Whether the host serves a site at the root of its domain and nowhere else.
    fn serves_at_root(self) -> bool {
        match self {
            Self::Static => false,
            Self::CloudflarePages | Self::CloudflareWorkers => true,
        }
    }
}

/// The picture a link preview shows: one for every locale, or one per locale.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(untagged)]
pub enum OgImage {
    /// One picture for every locale.
    Shared(String),
    /// A picture for each locale, by its tag.
    PerLocale(BTreeMap<LocaleTag, String>),
}

impl OgImage {
    /// The picture for a page in `locale`; a locale the table leaves out shows `base`'s.
    pub fn for_locale(&self, locale: &LocaleTag, base: &LocaleTag) -> Option<&str> {
        match self {
            Self::Shared(image) => Some(image),
            Self::PerLocale(images) => images
                .get(locale)
                .or_else(|| images.get(base))
                .map(String::as_str),
        }
    }

    fn sources(&self) -> Vec<&str> {
        match self {
            Self::Shared(image) => vec![image],
            Self::PerLocale(images) => images.values().map(String::as_str).collect(),
        }
    }
}

/// The color a browser paints its own interface in before the app has drawn: one, or one per color scheme.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(untagged)]
pub enum ThemeColor {
    /// One color for every scheme.
    One(String),
    /// A color for each scheme.
    Schemes(SchemeColors),
}

/// The colors of the two color schemes.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SchemeColors {
    /// The color in a light scheme.
    pub light: String,
    /// The color in a dark scheme.
    pub dark: String,
}

/// Whether `source` names a picture by a full URL rather than a file the site serves.
pub fn is_absolute_url(source: &str) -> bool {
    source.starts_with("https://") || source.starts_with("http://")
}

impl WebSection {
    /// The path the site is served under, with a leading and a closing `/`: `/` unless `base` names another.
    pub fn base_path(&self) -> String {
        let trimmed = self.base.as_deref().unwrap_or("/").trim().trim_matches('/');
        if trimmed.is_empty() {
            "/".to_string()
        } else {
            format!("/{trimmed}/")
        }
    }

    /// The scheme and host the site is served at, with no closing `/`.
    pub fn origin(&self) -> Option<&str> {
        self.origin
            .as_deref()
            .map(|origin| origin.trim().trim_end_matches('/'))
    }

    /// The hosting target, [`WebHost::Static`] when unset.
    pub fn host(&self) -> WebHost {
        self.host.unwrap_or_default()
    }

    /// Everything wrong with the table that the schema alone cannot see, one message each.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if let Some(origin) = self.origin()
            && !is_origin(origin)
        {
            problems.push(format!(
                "`[telar.web] origin = \"{origin}\"` is not a scheme and a host, like \"https://example.com\""
            ));
        }
        if let Some(base) = &self.base
            && !is_base_path(base)
        {
            problems.push(format!(
                "`[telar.web] base = \"{base}\"` is not a path, like \"/\" or \"/docs/\""
            ));
        }
        let relative_image = self
            .og_image
            .iter()
            .flat_map(OgImage::sources)
            .find(|source| !is_absolute_url(source));
        if let Some(image) = relative_image
            && self.origin.is_none()
        {
            problems.push(format!(
                "`[telar.web] og_image` names \"{image}\", a file of the site, but a link preview needs its full URL; set `origin`"
            ));
        }
        if self.host().serves_at_root() && self.base_path() != "/" {
            problems.push(format!(
                "`[telar.web] host = \"{}\"` serves the site at the root of its domain, so `base = \"{}\"` cannot be where it is",
                self.host().as_str(),
                self.base.as_deref().unwrap_or_default()
            ));
        }
        problems.extend(self.prerender.problems());
        problems
    }
}

fn is_origin(origin: &str) -> bool {
    let Some(authority) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    !authority.is_empty()
        && !authority.contains(['/', '?', '#', '@', '\\'])
        && !authority.chars().any(char::is_whitespace)
}

fn is_base_path(base: &str) -> bool {
    let trimmed = base.trim().trim_matches('/');
    trimmed.is_empty()
        || trimmed.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && !segment.contains(['?', '#', '\\', '%'])
                && !segment.chars().any(char::is_whitespace)
        })
}

#[cfg(test)]
#[path = "web.test.rs"]
mod tests;
