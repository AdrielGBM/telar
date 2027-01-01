//! `host = "cloudflare-pages"` and `host = "cloudflare-workers"`: the files Cloudflare reads beside the site, written from what the build knows about it.
//!
//! - `_headers`: hashed files are cached for good, pages are revalidated, and `/` varies by `Accept-Language`.
//! - `_redirects`: an address naming no locale goes to the base locale's page.
//! - `_worker.js`: `/` answers with a redirect to the locale `Accept-Language` negotiates to, by the same rule as the page standing there. Only `/` is the worker's to answer; everything else is served as a file. Pages reads that from `_routes.json`, and Workers from the `wrangler` file of the project, where `.assetsignore` keeps the worker itself from being served.
//!
//! A `_headers`, `_redirects` or `.assetsignore` of the project's own, from the public directory, is kept, and what the build derives is written after it: Cloudflare applies every matching header rule, and the first matching redirect, so the project's own redirects win.

use std::collections::BTreeMap;
use std::path::Path;

use i18n_core::LocaleTag;
use telar_protocol::PageLocation;

use super::MANIFEST_FILE;
use super::assets::{files_under, write_new};
use super::negotiation::NEGOTIATE_JS;
use super::site::{Site, SitePages};

pub(crate) const HEADERS_FILE: &str = "_headers";
pub(crate) const REDIRECTS_FILE: &str = "_redirects";
pub(crate) const WORKER_FILE: &str = "_worker.js";
pub(crate) const ROUTES_FILE: &str = "_routes.json";
pub(crate) const IGNORE_FILE: &str = ".assetsignore";

/// Which of Cloudflare's hosts a site is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Product {
    Pages,
    Workers,
}

impl Product {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Pages => "Cloudflare Pages",
            Self::Workers => "Cloudflare Workers",
        }
    }

    /// The files the build writes for it that a public file may not stand in for.
    pub(crate) fn reserved(self) -> &'static [&'static str] {
        match self {
            Self::Pages => &[WORKER_FILE, ROUTES_FILE],
            Self::Workers => &[WORKER_FILE],
        }
    }
}

/// The largest file either serves.
pub(crate) const MAX_FILE_BYTES: u64 = 25 * 1024 * 1024;

const MAX_HEADER_RULES: usize = 100;
const MAX_REDIRECTS: usize = 2100;

const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const REVALIDATE: &str = "no-cache";

/// Writes the files `product` reads into `out`, the finished output.
pub(crate) fn write_host_files(
    out: &Path,
    site: &Site,
    pages: &SitePages,
    product: Product,
) -> Result<(), String> {
    let manifest: BTreeMap<String, String> = {
        let path = out.join(MANIFEST_FILE);
        let raw =
            std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
        serde_json::from_slice(&raw)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?
    };
    let images = out.join(telar_baker::WEB_IMAGES_DIR).is_dir();
    let headers = headers(site, pages, manifest.values(), images);
    let rules = extend(out, HEADERS_FILE, &headers)?;
    within(
        HEADERS_FILE,
        rules,
        MAX_HEADER_RULES,
        "header rules",
        product,
    )?;
    let rules = extend(out, REDIRECTS_FILE, &redirects(site, pages))?;
    within(REDIRECTS_FILE, rules, MAX_REDIRECTS, "redirects", product)?;
    if let Some(base_locale) = &pages.base_locale {
        write_new(
            &out.join(WORKER_FILE),
            worker(site, &pages.locales, base_locale).as_bytes(),
        )?;
        match product {
            Product::Pages => {
                let routes = format!(
                    "{{\"version\":1,\"include\":[{}],\"exclude\":[]}}\n",
                    serde_json::Value::from(site.base())
                );
                write_new(&out.join(ROUTES_FILE), routes.as_bytes())?;
            }
            Product::Workers => {
                extend(out, IGNORE_FILE, &format!("/{WORKER_FILE}\n"))?;
            }
        }
    }
    Ok(())
}

/// Every file of `out` larger than Cloudflare serves, with its size.
pub(crate) fn oversized(out: &Path) -> Result<Vec<(String, u64)>, String> {
    let mut found = Vec::new();
    for file in files_under(out)? {
        let len = std::fs::metadata(&file)
            .map_err(|e| format!("could not read {}: {e}", file.display()))?
            .len();
        if len > MAX_FILE_BYTES {
            let relative = file.strip_prefix(out).unwrap_or(&file);
            found.push((relative.display().to_string(), len));
        }
    }
    Ok(found)
}

/// The rules, as `_headers` spells them. A page rule never matches a hashed file, since Cloudflare joins every matching rule's values and `no-cache, …, immutable` would mean neither.
fn headers<'a>(
    site: &Site,
    pages: &SitePages,
    hashed: impl IntoIterator<Item = &'a String>,
    images: bool,
) -> String {
    let mut rules: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    let mut root = vec![("Cache-Control", REVALIDATE)];
    if pages.base_locale.is_some() {
        root.push(("Vary", "Accept-Language"));
    }
    rules.push((site.base().to_string(), root));
    if pages.not_found {
        rules.push((
            format!("{}404.html", site.base()),
            vec![("Cache-Control", REVALIDATE)],
        ));
    }
    if pages.locales.is_empty() {
        for dir in &pages.page_dirs {
            let dir = site.path_of(&PageLocation {
                segments: vec![dir.clone()],
                locale: None,
            });
            rules.push((format!("{dir}*"), vec![("Cache-Control", REVALIDATE)]));
        }
        let in_page_dir = |page: &PageLocation| {
            page.segments.len() > 1
                && page
                    .segments
                    .first()
                    .is_some_and(|first| pages.page_dirs.contains(first))
        };
        for page in pages
            .pages
            .iter()
            .filter(|page| **page != PageLocation::root() && !in_page_dir(page))
        {
            rules.push((site.path_of(page), vec![("Cache-Control", REVALIDATE)]));
        }
    } else {
        for locale in &pages.locales {
            let root = site.path_of(&PageLocation::root().in_locale(locale));
            rules.push((format!("{root}*"), vec![("Cache-Control", REVALIDATE)]));
        }
    }
    for path in hashed {
        rules.push((
            format!("{}{path}", site.base()),
            vec![("Cache-Control", IMMUTABLE)],
        ));
    }
    if images {
        rules.push((
            format!("{}{}/*", site.base(), telar_baker::WEB_IMAGES_DIR),
            vec![("Cache-Control", IMMUTABLE)],
        ));
    }
    rules
        .into_iter()
        .map(|(path, headers)| {
            let lines: Vec<String> = headers
                .into_iter()
                .map(|(name, value)| format!("  {name}: {value}"))
                .collect();
            format!("{path}\n{}\n", lines.join("\n"))
        })
        .collect()
}

/// A redirect from every page's address without a locale to the same page in the base locale, with and without its closing `/`. `/` itself is the worker's; a site whose addresses carry no locale has nothing to redirect.
fn redirects(site: &Site, pages: &SitePages) -> String {
    let Some(base_locale) = &pages.base_locale else {
        return String::new();
    };
    let mut lines = Vec::new();
    for page in pages
        .pages
        .iter()
        .filter(|page| page.locale.as_ref() == Some(base_locale) && !page.segments.is_empty())
    {
        let unlocalized = site.path_of(&PageLocation {
            segments: page.segments.clone(),
            locale: None,
        });
        let target = site.path_of(page);
        lines.push(format!(
            "{} {target} 302",
            unlocalized.trim_end_matches('/')
        ));
        lines.push(format!("{unlocalized} {target} 302"));
    }
    lines.into_iter().map(|line| format!("{line}\n")).collect()
}

/// The worker answering `/`: a `302` to the root of the locale `Accept-Language` negotiates to, varying by that header; every other request is the files'.
fn worker(site: &Site, locales: &[LocaleTag], base_locale: &LocaleTag) -> String {
    let json = |value: serde_json::Value| value.to_string();
    format!(
        r#"{NEGOTIATE_JS}

function acceptedLocales(header) {{
  return header
    .split(",")
    .map((part, order) => {{
      const [tag, ...parameters] = part.trim().split(";");
      const quality = parameters
        .map((parameter) => parameter.trim().toLowerCase())
        .find((parameter) => parameter.startsWith("q="));
      return {{ tag: tag.trim(), quality: quality === undefined ? 1 : Number(quality.slice(2)), order }};
    }})
    .filter(({{ tag, quality }}) => tag !== "" && tag !== "*" && quality > 0)
    .sort((a, b) => b.quality - a.quality || a.order - b.order)
    .map(({{ tag }}) => tag);
}}

const AVAILABLE = {available};
const FALLBACK = {fallback};
const BASE = {base};

export default {{
  async fetch(request, env) {{
    const url = new URL(request.url);
    if (url.pathname !== BASE) return env.ASSETS.fetch(request);
    const locale = negotiateLocale(acceptedLocales(request.headers.get("Accept-Language") ?? ""), AVAILABLE, FALLBACK);
    return new Response(null, {{
      status: 302,
      headers: {{
        Location: BASE + locale + "/" + url.search,
        Vary: "Accept-Language",
        "Cache-Control": "{REVALIDATE}",
      }},
    }});
  }},
}};
"#,
        available = json(serde_json::Value::from(
            locales.iter().map(ToString::to_string).collect::<Vec<_>>()
        )),
        fallback = json(serde_json::Value::from(base_locale.to_string())),
        base = json(serde_json::Value::from(site.base())),
    )
}

/// Writes `derived` into `out/<name>` after whatever the public directory put there, and says how many rules the file holds.
fn extend(out: &Path, name: &str, derived: &str) -> Result<usize, String> {
    let path = out.join(name);
    let mut content = match std::fs::read_to_string(&path) {
        Ok(own) => own,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    if content.is_empty() && derived.is_empty() {
        return Ok(0);
    }
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(derived);
    std::fs::write(&path, &content)
        .map_err(|e| format!("could not write {}: {e}", path.display()))?;
    let rules = content.lines().map(str::trim_end);
    Ok(rules
        .filter(|line| !line.is_empty() && !line.starts_with([' ', '\t', '#']))
        .count())
}

/// Refuses a file `product` would cut short.
fn within(
    name: &str,
    count: usize,
    limit: usize,
    what: &str,
    product: Product,
) -> Result<(), String> {
    match count > limit {
        true => Err(format!(
            "{name} would hold {count} {what}, and {} reads at most {limit}",
            product.name()
        )),
        false => Ok(()),
    }
}

#[cfg(test)]
#[path = "cloudflare.test.rs"]
mod tests;
