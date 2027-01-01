//! Packaging for the browser: the wasm bundle, the page that loads it, and every other file the site serves.

use std::path::{Path, PathBuf};
use std::process::Command;

use i18n_core::{LocaleTag, locale_tag};
use telar_project::{FontDeclaration, WebHost, WebSection};
use telar_protocol::PageLocation;

use super::{package_dist_dir, tool_missing};
use crate::runner::artifacts::{self, build_with_diagnostics, with_json_messages};
use crate::runner::cli::{Target, WebRenderer};
use crate::runner::config::{
    TelarSection, WEB_PROFILE_TOML, find_package_dir, has_web_profile, resolve_package,
    split_android_flag,
};

mod addresses;
mod assets;
mod cloudflare;
mod fitting;
mod font_weights;
mod fonts;
mod images;
mod in_order;
mod media;
mod negotiation;
mod page;
mod prerender;
mod site;

use assets::{Assets, MANIFEST_FILE};
use page::{Bootstrap, DEFAULT_TEMPLATE, Page};
use site::{PageMeta, SITEMAP_FILE, Site, SitePages};

pub(crate) use media::{compressible, media_type};

/// The name `wasm-bindgen` gives its output, and what the generated page imports.
const BUNDLE: &str = "app";

/// The page every build writes at the output root.
const PAGE_FILE: &str = "index.html";

/// The target a browser module is built for, and what `wasm-bindgen` reads its output from.
pub(crate) const WASM_TARGET: &str = "wasm32-unknown-unknown";

/// The cargo profile a release web build uses, and the directory cargo then writes it to.
const WEB_PROFILE: &str = "web";

/// Builds the app for the browser: a wasm module, the JavaScript that instantiates it, and a page that starts it.
///
/// Three tools rather than one, because that is what the toolchain is: cargo produces a wasm module whose imports are `wasm-bindgen`'s ABI, `wasm-bindgen` writes the JavaScript that satisfies them, and `wasm-opt` shrinks the result. The first two are required; the third is skipped with a note if it is not installed.
pub(crate) fn build_web(
    cargo_args: Vec<String>,
    config: TelarSection,
    release: bool,
    renderer: WebRenderer,
    prerender: bool,
) -> ! {
    let out = match build_web_bundle(cargo_args, config, release, renderer, prerender) {
        Ok(out) => out,
        Err(e) => {
            eprintln!("[cargo-telar] {e}");
            std::process::exit(1);
        }
    };
    eprintln!("[cargo-telar] Packaged web build at {}", out.display());
    std::process::exit(0);
}

/// The same build, as a function that returns rather than exits — what `dev --target web` rebuilds with.
pub(crate) fn build_web_bundle(
    cargo_args: Vec<String>,
    config: TelarSection,
    release: bool,
    renderer: WebRenderer,
    prerender: bool,
) -> Result<PathBuf, String> {
    let pages = match prerender {
        true => SitePlan::Prerendered,
        false => SitePlan::Root,
    };
    build_web_site(
        cargo_args,
        config,
        &WebBuild {
            release,
            renderer,
            pages,
            out: None,
        },
    )
}

pub(crate) struct WebBuild<'a> {
    pub(crate) release: bool,
    pub(crate) renderer: WebRenderer,
    pub(crate) pages: SitePlan,
    /// Where the site is written; `telar-dist/<package>/web` under the workspace's target directory when `None`.
    pub(crate) out: Option<&'a Path>,
}

pub(crate) enum SitePlan {
    Root,
    /// Every page the app's routes list, written by the app itself; see `docs/prerender.md`.
    Prerendered,
    /// The plain page again at each of these addresses, and at `404.html`.
    Addresses(Vec<PageLocation>),
}

pub(crate) fn build_web_site(
    cargo_args: Vec<String>,
    config: TelarSection,
    build: &WebBuild,
) -> Result<PathBuf, String> {
    let WebBuild {
        release, renderer, ..
    } = *build;
    let (_android, rest) = split_android_flag(cargo_args);
    let resolved = resolve_package(&rest).unwrap_or_else(|error| error.exit());
    let package_root = find_package_dir(&rest);
    // Assembled beside the output and swapped in whole, so the output only ever holds one build: every name in it is either this build's or gone, and a server reading it mid-build sees the last build rather than half of this one.
    let (out, staging) = match build.out {
        Some(out) => (out.to_path_buf(), staging_beside(out)?),
        None => {
            let out = default_site_dir(&resolved.workspace_root, &resolved.name);
            let staging = staging_beside(&out)?;
            (out, staging)
        }
    };

    // Checked before cargo ever runs: `--profile web` below would otherwise fail with cargo's own "profile `web` is not defined" error, which names neither the file to fix nor what to put in it.
    if release && !has_web_profile(&resolved.workspace_root) {
        return Err(format!(
            "this project's Cargo.toml has no `[profile.web]`, which a release web build needs (`cargo telar build --target web` passes `--profile web`). Add this to {}:\n\n{WEB_PROFILE_TOML}",
            resolved.workspace_root.join("Cargo.toml").display(),
        ));
    }

    // The renderers a window needs are not target-gated, so a default left on brings wgpu and a glyph shaper into a page that calls neither.
    let mut frontend = Vec::new();
    resolved
        .frontend_feature(Target::Web.feature(renderer))
        .push_to(&mut frontend);
    let build_args = wasm_build_args(&rest, release, &frontend);

    eprintln!("[cargo-telar] Building the wasm module...");
    let (succeeded, report) = build_with_diagnostics(Command::new("cargo").args(&build_args));
    if !succeeded {
        return Err("the wasm build failed".to_string());
    }

    let module = artifacts::cdylib(report.artifacts(), &resolved.package_dir, "wasm").ok_or_else(|| {
        format!(
            "cargo reported no wasm module for the package in {}. Does it have a `[lib]` target with `crate-type = [\"cdylib\"]`?",
            resolved.package_dir.display()
        )
    })?;

    recreate_dir(&staging)?;

    let locale = page_locale(config.default_locale());
    let site = Site::new(&config.web, &package_root, &resolved.name.clone())?;
    let host = config.web.host();
    run_wasm_bindgen(&module, &staging)?;
    optimize(&staging.join(format!("{BUNDLE}_bg.wasm")), release);
    let (page, template) = assemble(
        &staging,
        &package_root,
        &config.web,
        &config.fonts,
        &Shell {
            app_name: &resolved.name.clone(),
            renderer,
            locale: &locale,
            site: &site,
            reserved: &reserved_paths(&build.pages, host),
        },
    )?;
    let pages = match &build.pages {
        SitePlan::Root => SitePages::root_only(),
        SitePlan::Prerendered => {
            let binary = prerender::build_host_binary(&rest, &frontend, &resolved)?;
            let pages = prerender::write_pages(
                &staging,
                &page,
                &template,
                &binary,
                &package_root,
                &config.web.prerender,
                &site,
            )?;
            eprintln!(
                "[cargo-telar] Prerendered {} page(s) and a 404 page",
                pages.pages.len()
            );
            write_sitemap(&staging, &site, &pages)?;
            pages
        }
        SitePlan::Addresses(addresses) => {
            let pages = addresses::write_pages(&staging, &page, &template, &site, addresses)?;
            eprintln!(
                "[cargo-telar] Wrote {} page(s) and a 404 page",
                pages.pages.len()
            );
            pages
        }
    };
    images::ship_images(
        &staging,
        &images::local_crates(&resolved.workspace_root, &resolved.name.clone())?,
    )?;
    ship_icon_notice(&staging, &package_root)?;
    match cloudflare_product(host) {
        None if release => assets::precompress(&staging)?,
        None => {}
        Some(product) => {
            cloudflare::write_host_files(&staging, &site, &pages, product)?;
            for (file, len) in cloudflare::oversized(&staging)? {
                eprintln!(
                    "[cargo-telar] warning: {file} is {:.1} MiB, and {} serves no file over {} MiB",
                    len as f64 / (1024.0 * 1024.0),
                    product.name(),
                    cloudflare::MAX_FILE_BYTES / (1024 * 1024)
                );
            }
        }
    }
    publish(&staging, &out)?;
    Ok(out)
}

/// The arguments of the cargo build that makes the module: `cargo_args` as given, then the target, the profile and the `frontend`.
fn wasm_build_args(cargo_args: &[String], release: bool, frontend: &[String]) -> Vec<String> {
    let mut args = vec![
        "build".to_string(),
        "--target".to_string(),
        WASM_TARGET.to_string(),
        // The browser loads a module, not an executable: the `[lib]` target is what carries the app.
        "--lib".to_string(),
    ];
    args.extend(cargo_args.iter().cloned());
    if release {
        // Not `--release`: a module travels a network before it runs, and `[profile.web]` is release tuned for that rather than for a machine that already has the code.
        args.push("--profile".to_string());
        args.push(WEB_PROFILE.to_string());
    }
    args.extend(frontend.iter().cloned());
    with_json_messages(&mut args);
    args
}

/// The paths a build writes itself, which a public file of the same name would collide with.
fn reserved_paths(pages: &SitePlan, host: WebHost) -> Vec<&'static str> {
    let mut reserved = vec![PAGE_FILE, MANIFEST_FILE, telar_baker::ICONS_NOTICE_FILENAME];
    match pages {
        SitePlan::Root => {}
        SitePlan::Prerendered => reserved.extend([prerender::NOT_FOUND_FILE, SITEMAP_FILE]),
        SitePlan::Addresses(_) => reserved.push(prerender::NOT_FOUND_FILE),
    }
    reserved.extend(
        cloudflare_product(host)
            .into_iter()
            .flat_map(cloudflare::Product::reserved),
    );
    reserved
}

fn cloudflare_product(host: WebHost) -> Option<cloudflare::Product> {
    match host {
        WebHost::Static => None,
        WebHost::CloudflarePages => Some(cloudflare::Product::Pages),
        WebHost::CloudflareWorkers => Some(cloudflare::Product::Workers),
    }
}

fn write_sitemap(out: &Path, site: &Site, pages: &SitePages) -> Result<(), String> {
    match site.sitemap(pages) {
        Some(sitemap) => assets::write_new(&out.join(SITEMAP_FILE), sitemap.as_bytes()),
        None => {
            eprintln!(
                "[cargo-telar] note: `[telar.web] origin` is not set, so the pages carry no canonical or alternate-language links and no sitemap is written"
            );
            Ok(())
        }
    }
}

/// The locale the plain page is written in: the project's default, `en` where it names none.
fn page_locale(default_locale: Option<LocaleTag>) -> LocaleTag {
    default_locale.unwrap_or(locale_tag!("en"))
}

/// What the page around the app is built from, beyond the project's own files.
struct Shell<'a> {
    app_name: &'a str,
    renderer: WebRenderer,
    /// The locale the plain page is written in.
    locale: &'a LocaleTag,
    site: &'a Site,
    /// The paths of the output a public file may not take.
    reserved: &'a [&'a str],
}

/// The license notice of the icons baked into the module, the application's and those of the crates it is built with, at the root of the site, where it is served beside what it describes.
fn ship_icon_notice(out: &Path, package_root: &Path) -> Result<(), String> {
    let Some(notice) = super::icon_notice(package_root) else {
        return Ok(());
    };
    std::fs::copy(&notice, out.join(telar_baker::ICONS_NOTICE_FILENAME))
        .map(|_| ())
        .map_err(|e| format!("could not copy {} into the site: {e}", notice.display()))
}

/// Everything after `wasm-bindgen`: the hashed bootstrap files, the public directory, the page and the manifest.
///
/// The module is hashed first and the glue after it is pointed at the module's new name, so the glue's own hash covers which module it loads: a new module is a new glue URL, and a page cached with the old one can never pair it with the new module.
fn assemble(
    out: &Path,
    package_root: &Path,
    web: &WebSection,
    fonts: &[FontDeclaration],
    shell: &Shell,
) -> Result<(Page, String), String> {
    let mut assets = Assets::new(out);
    let module = assets.adopt(&format!("{BUNDLE}_bg.wasm"))?;
    point_glue_at(&out.join(format!("{BUNDLE}.js")), &module)?;
    let glue = assets.adopt(&format!("{BUNDLE}.js"))?;

    let (public, named) = web.public_dir(package_root);
    if public.is_dir() {
        assets::copy_public(&public, out, shell.reserved)?;
    } else if named {
        return Err(format!(
            "`[telar.web] public` names {}, which is not a directory",
            public.display()
        ));
    }

    let mut page = Page::new(shell.app_name, Bootstrap { glue, module });
    page.lang = shell.locale.clone();
    page.dir = i18n_core::Direction::for_locale(shell.locale);
    page.renderer = shell.renderer;
    page.base = shell.site.base().to_string();
    page.meta = shell.site.head_tags(&PageMeta {
        title: shell.app_name,
        lang: shell.locale,
        location: Some(&PageLocation::root()),
        pages: &SitePages::root_only(),
    });
    fonts::declare_fonts(&mut page, &mut assets, package_root, fonts)?;
    let (template, origin) = read_template(web, package_root)?;
    let html = page
        .render(&template)
        .map_err(|e| format!("the page template ({origin}): {e}"))?;
    assets::write_new(&out.join(PAGE_FILE), html.as_bytes())?;
    assets.write_manifest()?;
    Ok((page, template))
}

/// The project's template, or the built-in page where the project has none at the default path. A path the project named that cannot be read is an error, never a quiet fallback.
fn read_template(web: &WebSection, package_root: &Path) -> Result<(String, String), String> {
    let (path, named) = web.template_path(package_root);
    match std::fs::read_to_string(&path) {
        Ok(template) => Ok((template, path.display().to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !named => Ok((
            DEFAULT_TEMPLATE.to_string(),
            "the built-in page".to_string(),
        )),
        Err(e) => Err(format!(
            "could not read the page template {}: {e}",
            path.display()
        )),
    }
}

/// Rewrites the glue's reference to the module `wasm-bindgen` named, so it fetches the hashed file instead.
fn point_glue_at(glue: &Path, module: &str) -> Result<(), String> {
    let plain = format!("'{BUNDLE}_bg.wasm'");
    let source = std::fs::read_to_string(glue)
        .map_err(|e| format!("could not read {}: {e}", glue.display()))?;
    let patched = source.replace(&plain, &format!("'{module}'"));
    if patched == source {
        return Err(format!(
            "the generated glue does not name {plain}, so the hashed module would never be fetched"
        ));
    }
    std::fs::write(glue, patched).map_err(|e| format!("could not write {}: {e}", glue.display()))
}

/// Where a package's site is written when no output is named, apart from every other package's so two servers in one workspace never share a build.
pub(crate) fn default_site_dir(workspace_root: &Path, package_name: &str) -> PathBuf {
    package_dist_dir(workspace_root, package_name).join("web")
}

/// Where a build into `out` is assembled: beside it, so swapping it in is a rename.
fn staging_beside(out: &Path) -> Result<PathBuf, String> {
    check_site_dir(out)?;
    let mut staging = out.file_name().unwrap_or_default().to_os_string();
    staging.push(".staging");
    Ok(out.with_file_name(staging))
}

/// Whether a build may be written into `out`, which it replaces whole: a new or empty directory, or an earlier web build. Anything else is refused, since the swap would delete it.
pub(crate) fn check_site_dir(out: &Path) -> Result<(), String> {
    if out.file_name().is_none() {
        return Err(format!(
            "{} names no directory to write the site into",
            out.display()
        ));
    }
    if out.exists() && !holds_web_build_or_nothing(out)? {
        return Err(format!(
            "{} already holds files that are not a web build (it has no {MANIFEST_FILE}), and writing the site there would delete them; name a new or empty directory",
            out.display()
        ));
    }
    Ok(())
}

fn holds_web_build_or_nothing(dir: &Path) -> Result<bool, String> {
    if !dir.is_dir() {
        return Ok(false);
    }
    let mut entries =
        std::fs::read_dir(dir).map_err(|e| format!("could not read {}: {e}", dir.display()))?;
    Ok(entries.next().is_none() || dir.join(MANIFEST_FILE).is_file())
}

fn recreate_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)
            .map_err(|e| format!("could not clear {}: {e}", dir.display()))?;
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))
}

fn publish(staging: &Path, out: &Path) -> Result<(), String> {
    if out.exists() {
        std::fs::remove_dir_all(out)
            .map_err(|e| format!("could not replace {}: {e}", out.display()))?;
    }
    std::fs::rename(staging, out).map_err(|e| {
        format!(
            "could not move {} to {}: {e}",
            staging.display(),
            out.display()
        )
    })
}

fn run_wasm_bindgen(module: &Path, out: &Path) -> Result<(), String> {
    let status = Command::new("wasm-bindgen")
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(out)
        .arg("--out-name")
        .arg(BUNDLE)
        .arg(module)
        .status()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                tool_missing(
                    "wasm-bindgen",
                    "cargo install wasm-bindgen-cli --version <the version in your Cargo.lock>",
                )
            } else {
                format!("failed to invoke wasm-bindgen: {e}")
            }
        })?;
    if !status.success() {
        return Err("wasm-bindgen failed".to_string());
    }
    Ok(())
}

/// Shrinks the module in place. Optional: a build that skips it works, it is just larger.
fn optimize(module: &Path, release: bool) {
    if !release {
        return;
    }
    let tmp = module.with_extension("opt.wasm");
    let status = Command::new("wasm-opt")
        .args([
            "-Oz",
            "--enable-bulk-memory",
            "--enable-nontrapping-float-to-int",
        ])
        .arg("-o")
        .arg(&tmp)
        .arg(module)
        .status();
    match status {
        Ok(status) if status.success() => {
            let _ = std::fs::rename(&tmp, module);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(&tmp);
            eprintln!("[cargo-telar] wasm-opt failed; shipping the unoptimized module.");
        }
        Err(_) => eprintln!(
            "[cargo-telar] wasm-opt is not installed, so the module is shipped unoptimized (install `binaryen` for a smaller one)."
        ),
    }
}

#[cfg(test)]
#[path = "web.test.rs"]
mod tests;
