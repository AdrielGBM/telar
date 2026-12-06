//! Build-time i18n catalog baker: discovery, parsing, and the artifact both binaries write.
//!
//! Discovers translation files — a project-wide `locales/<tag>.toml` (or `locales/<tag>/*.toml`), and/or per-module `src/**/i18n/<tag>.toml` co-located with each module, all configurable via `[telar.i18n]` in `telar.toml` — parses each into a keyed set of messages, and serializes the merged catalog to a Rust source string of pure `&'static` data.
//!
//! The model and the TOML grammar are `i18n-core`'s, shared with the runtime loader an app without any `.rsx` file uses. What is baker-only is here: discovery, serialization, and the index that lets `t!` validate a key without any of this being linked into the macro.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use i18n_core::PluralCategory;
use i18n_core::{CatalogModel, LocaleTag, MessageModel, PartModel};
use telar_project::{
    CATALOG_ARTIFACT_FORMAT, CATALOG_INDEX_FILENAME, CATALOG_SOURCE_FILENAME, CatalogEntry,
    CatalogIndex, CatalogSourceFile, ManifestError, TelarManifest, content_hash,
    read_catalog_index, write_if_changed_atomic,
};

use crate::problem::{BakeProblem, ProblemKind, Problems};

/// What baking one package's catalog turned up, mirroring [`super::BakeReport`].
#[derive(Debug, Default)]
pub struct CatalogReport {
    /// How many translation keys the catalog holds.
    pub keys: usize,
    /// Whether the files on disk were rewritten; `false` means they already matched.
    pub changed: bool,
    /// An error leaves the previous catalog in place, which would otherwise ship as if it were this one.
    pub problems: Problems,
}

/// Bakes `package_dir`'s translation catalog, writing `<package_dir>/.telar/i18n.{json,rs}`. `None` when the package has neither `.rsx` files nor locale files, so a crate with no stake in either never grows a `.telar/`.
///
/// Note the `or`: `t!` is plain Rust and needs no `.rsx` to appear in — `crates/i18n/i18n-fixture` is exactly that shape — while a package with `.rsx` and no translations still gets an artifact, with no entries. That empty artifact is what lets `t!` tell "this project has no translations" from "nobody has run the baker", which a missing file cannot distinguish.
///
/// `Err` when the package's `telar.toml` does not load, since where the catalogs are is one of its settings.
pub fn bake_catalog(
    package_dir: &Path,
    producer: &str,
    telar_version: &str,
) -> Result<Option<CatalogReport>, ManifestError> {
    let config = I18nConfig::load(package_dir)?;
    let sources = catalog_sources(package_dir, &config);
    if sources.is_empty() && telar_project::find_rsx_files_in_tree(package_dir).is_empty() {
        return Ok(None);
    }

    let mut report = CatalogReport::default();
    let model = match parse_sources(
        &sources,
        config.default.as_ref(),
        &package_dir.join(telar_project::MANIFEST_FILENAME),
    ) {
        Ok(model) => model,
        Err(problem) => {
            report.problems.push(problem);
            return Ok(Some(report));
        }
    };

    let mut entries: Vec<CatalogEntry> = model
        .iter()
        .flat_map(|model| model.entries.keys())
        .map(|key| CatalogEntry {
            key: key.clone(),
            args: {
                let mut args = model
                    .as_ref()
                    .and_then(|m| m.arg_names(key))
                    .unwrap_or_default();
                args.sort();
                args.dedup();
                args
            },
        })
        .collect();
    entries.sort_by(|a, b| a.key.cmp(&b.key));

    let mut source_files: Vec<CatalogSourceFile> = Vec::new();
    for (_, path) in sources {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Some(relative) = telar_project::relative_slashed(&path, package_dir) else {
            report
                .problems
                .push(BakeProblem::new(ProblemKind::CatalogNameNotUtf8, &path));
            continue;
        };
        source_files.push(CatalogSourceFile {
            path: relative,
            hash: content_hash(&bytes),
        });
    }
    source_files.sort_by(|a, b| a.path.cmp(&b.path));

    let index = CatalogIndex {
        format: CATALOG_ARTIFACT_FORMAT,
        producer: producer.to_string(),
        telar_version: telar_version.to_string(),
        entries,
        sources: source_files,
    };
    let source = model.as_ref().map(to_source).unwrap_or_default();

    let telar_dir = package_dir.join(".telar");
    let previous = read_catalog_index(&telar_dir).ok().flatten();
    report.changed = previous.as_ref() != Some(&index);
    report.keys = index.entries.len();

    if let Err(e) = std::fs::create_dir_all(&telar_dir)
        .and_then(|()| write_if_changed_atomic(&telar_dir.join(CATALOG_SOURCE_FILENAME), &source))
        .and_then(|()| {
            write_if_changed_atomic(
                &telar_dir.join(CATALOG_INDEX_FILENAME),
                &format!("{}\n", index.to_json()),
            )
        })
    {
        report.problems.push(BakeProblem::new(
            ProblemKind::ArtifactUnwritable {
                error: e.to_string(),
            },
            &telar_dir,
        ));
        report.changed = false;
    }
    Ok(Some(report))
}

/// How the catalog is discovered, read from the one `telar.toml` schema. Both sources may be active at once; either turned off with `false` in `telar.toml`.
struct I18nConfig {
    root: Option<PathBuf>,
    scan: Option<String>,
    default: Option<LocaleTag>,
}

impl I18nConfig {
    fn load(package_root: &Path) -> Result<Self, ManifestError> {
        let telar = TelarManifest::load(package_root)?.telar;
        Ok(Self {
            root: telar.locales_root(package_root),
            scan: telar.catalog_scan_dir(),
            default: telar.default_locale(),
        })
    }
}

/// The locale files that feed the catalog, sorted: the files [`bake_catalog`] records as the index's `sources`, which the macro turns into rerun triggers.
#[cfg(test)]
fn catalog_files(package_root: &Path) -> Result<Vec<PathBuf>, ManifestError> {
    let config = I18nConfig::load(package_root)?;
    Ok(catalog_sources(package_root, &config)
        .into_iter()
        .map(|(_, path)| path)
        .collect())
}

/// Every `(locale tag, file)` that feeds the catalog, sorted and de-duplicated. Collected from two places (either configurable in `telar.toml`, both on by default): the project-wide `locales/` directory (a `<tag>.toml` per language, or a `<tag>/` subdir of per-module files), and — scanned recursively under `src/` — every `i18n/<tag>.toml` co-located with a module (`src/modules/battery/i18n/en.toml`). A locale is its file stem; all files for a tag merge into one keyspace.
fn catalog_sources(package_root: &Path, cfg: &I18nConfig) -> Vec<(String, PathBuf)> {
    let mut sources = Vec::new();

    if let Some(root) = &cfg.root {
        discover_root_dir(root, &mut sources);
    }
    if let Some(scan) = &cfg.scan {
        for file in
            telar_project::collect_files_by_ext(&package_root.join("src"), &["toml"], &|_| true)
        {
            let in_scan_dir = file
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                == Some(scan.as_str());
            if in_scan_dir && let Some(tag) = file.file_stem().and_then(|s| s.to_str()) {
                sources.push((tag.to_string(), file));
            }
        }
    }

    sources.sort();
    sources.dedup();
    sources
}

/// Discovers `<tag>.toml` (single file per locale) and `<tag>/*.toml` (a subdir of per-module files, merged) directly under `root`, appending each as `(tag, file)`.
fn discover_root_dir(root: &Path, sources: &mut Vec<(String, PathBuf)>) {
    let Ok(dir) = std::fs::read_dir(root) else {
        return;
    };
    for entry in dir.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_dir() {
            for file in telar_project::collect_files_by_ext(&path, &["toml"], &|_| true) {
                sources.push((name.to_string(), file));
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("toml")
            && let Some(tag) = path.file_stem().and_then(|s| s.to_str())
        {
            sources.push((tag.to_string(), path));
        }
    }
}

/// Parses the catalog for `package_root`. Returns `Ok(None)` when no translation files are found (i18n unused), and `Err` for a malformed catalog (bad TOML, non-string message, a key defined twice for one locale) or a `telar.toml` that does not load.
pub fn parse_catalog(package_root: &Path) -> Result<Option<CatalogModel>, BakeProblem> {
    let config = I18nConfig::load(package_root).map_err(|error| {
        BakeProblem::new(
            ProblemKind::Manifest(error),
            package_root.join(telar_project::MANIFEST_FILENAME),
        )
    })?;
    parse_sources(
        &catalog_sources(package_root, &config),
        config.default.as_ref(),
        &package_root.join(telar_project::MANIFEST_FILENAME),
    )
}

/// Every key the catalog of `package_root` defines, or empty when it has none. A malformed catalog reads as empty: the bake reports that, and refusing to run the other checks over it would hide a class error behind a translation one.
pub fn catalog_keys(package_root: &Path) -> HashSet<String> {
    parse_catalog(package_root)
        .ok()
        .flatten()
        .map(|catalog| catalog.keys().cloned().collect())
        .unwrap_or_default()
}

fn parse_sources(
    sources: &[(String, PathBuf)],
    default: Option<&LocaleTag>,
    manifest: &Path,
) -> Result<Option<CatalogModel>, BakeProblem> {
    let mut files: Vec<(&str, String, &Path)> = Vec::new();
    for (tag, path) in sources {
        let content = std::fs::read_to_string(path).map_err(|e| {
            BakeProblem::new(
                ProblemKind::CatalogUnreadable {
                    error: e.to_string(),
                },
                path,
            )
        })?;
        files.push((tag.as_str(), content, path));
    }
    let borrowed: Vec<(&str, &str, &Path)> = files
        .iter()
        .map(|(tag, content, path)| (*tag, content.as_str(), *path))
        .collect();

    let model = CatalogModel::from_sources(&borrowed, default).map_err(|error| {
        BakeProblem::new(
            ProblemKind::CatalogInvalid {
                problem: error.problem,
            },
            error.source,
        )
    })?;
    if let Some(model) = &model {
        reject_unbakeable_locales(model, sources, manifest)?;
    }
    Ok(model)
}

fn reject_unbakeable_locales(
    model: &CatalogModel,
    sources: &[(String, PathBuf)],
    manifest: &Path,
) -> Result<(), BakeProblem> {
    let Some(locale) = model
        .locales
        .iter()
        .find(|locale| locale.variants().len() > 1)
    else {
        return Ok(());
    };
    let file = sources
        .iter()
        .find(|(tag, _)| LocaleTag::parse(tag).as_ref() == Ok(locale))
        .map_or(manifest, |(_, path)| path.as_path());
    Err(BakeProblem::new(
        ProblemKind::LocaleNotBakeable {
            locale: locale.clone(),
        },
        file,
    ))
}

/// Serializes the catalog to a Rust source module. Types are referenced through the `telar::i18n` facade so the generated file compiles with the same `rsx` dependency every generated `.rsx` file has.
pub fn to_source(model: &CatalogModel) -> String {
    let mut s = String::new();
    s.push_str("pub static CATALOG: Catalog = Catalog {\n");
    let locales: Vec<String> = model.locales.iter().map(ser_locale).collect();
    s.push_str(&format!("    locales: &[{}],\n", locales.join(", ")));
    s.push_str(&format!(
        "    default_locale: {},\n",
        ser_locale(&model.default_locale)
    ));
    s.push_str("    entries: &[\n");
    for (key, per_locale) in &model.entries {
        s.push_str(&format!("        Entry {{ key: {key:?}, messages: &["));
        for (locale, message) in per_locale {
            s.push_str(&format!(
                "({}, {}), ",
                ser_locale(locale),
                ser_message(message)
            ));
        }
        s.push_str("] },\n");
    }
    s.push_str("    ],\n};\n");

    // Imported by what the body mentions: a catalog with no interpolation and no plurals would otherwise warn on two unused names, in a file its author cannot edit.
    let mut names = vec!["Catalog", "Entry", "Message"];
    names.extend(
        ["Part", "PluralCategory"]
            .into_iter()
            .filter(|name| s.contains(&format!("{name}::"))),
    );
    names.push("locale_tag");
    format!("use telar::i18n::{{{}}};\n\n{s}", names.join(", "))
}

fn ser_locale(locale: &LocaleTag) -> String {
    format!("locale_tag!({:?})", locale.to_string())
}

fn ser_message(message: &MessageModel) -> String {
    match message {
        MessageModel::Plain(text) => format!("Message::Plain({text:?})"),
        MessageModel::Format(parts) => {
            let inner: Vec<String> = parts
                .iter()
                .map(|p| match p {
                    PartModel::Lit(s) => format!("Part::Lit({s:?})"),
                    PartModel::Arg(s) => format!("Part::Arg({s:?})"),
                })
                .collect();
            format!("Message::Format(&[{}])", inner.join(", "))
        }
        MessageModel::Plural(branches) => {
            let inner: Vec<String> = branches
                .iter()
                .map(|(category, message)| {
                    format!(
                        "(PluralCategory::{}, {})",
                        ser_category(category),
                        ser_message(message)
                    )
                })
                .collect();
            format!("Message::Plural(&[{}])", inner.join(", "))
        }
    }
}

/// The Rust variant name for a category written in a catalog. Which *category* a name spells is [`PluralCategory::parse`]'s decision, shared with the runtime loader; only the spelling of the emitted variant is the baker's.
fn ser_category(name: &str) -> &'static str {
    match PluralCategory::parse(name).unwrap_or(PluralCategory::Other) {
        PluralCategory::Zero => "Zero",
        PluralCategory::One => "One",
        PluralCategory::Two => "Two",
        PluralCategory::Few => "Few",
        PluralCategory::Many => "Many",
        PluralCategory::Other => "Other",
    }
}

#[cfg(test)]
#[path = "catalog.test.rs"]
mod tests;

#[cfg(test)]
#[path = "catalog.plural.test.rs"]
mod plural_tests;
