//! Baking one package's `.rsx` asset references into its `.telar/` artifact.
//!
//! Lives here rather than in `cargo-telar` because two binaries need it and neither can depend on the other: the CLI bakes while building an app, and `telar-analyzer` bakes so the editor stops showing an error for a `src:"…"` that no build has reached yet. Two copies of this would drift, and a drift here means the IDE and the compiler disagree about what a project's assets are.
//!
//! What stays out is workspace layout — which directories are members, which package the user meant. That is the CLI's question; this module is told a package directory and answers for it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use renderer_assets::NoStrokes;
use telar_parser::{RsxDocument, ViewNode};
use telar_project::{
    ArtifactWriter, AssetIndex, AssetKind, BakedAsset, IconsSection, IdBaking, TelarManifest,
};

use crate::icon_dependencies::IconDependency;
use crate::icons::{Recording, read_icon_record, resolve_with};
use crate::ids::{IdRef, StrokeSetting, collect_id_refs};
use crate::macro_ids::{collect_macro_ids, rust_files};
use crate::problem::{AssetRef, BakeProblem, ProblemKind, Problems};

/// What baking one package turned up. Problems are collected rather than printed so each caller renders them where its user is looking — a terminal for the CLI, a buffer's diagnostics for the analyzer.
#[derive(Debug, Default)]
pub struct BakeReport {
    /// How many assets were baked.
    pub baked: usize,
    /// Whether the index differs from what was already on disk. `false` means nothing was rewritten, which is what keeps a bake from retriggering rustc or the editor's file watcher.
    pub changed: bool,
    /// What the bake found wrong.
    pub problems: Problems,
}

/// Bakes every asset `package_dir`'s `.rsx` files reference, writing `<package_dir>/.telar/assets.{json,rs}`. `None` when the package holds no `.rsx`, names no id from its Rust, has no artifact to empty and ships no icon of the crates it is built with, so a crate with nothing to bake never grows a `.telar/`.
///
/// That is every `src:"…"` file, and every literal id where the package bakes its kind: given to the kind's prop in `.rsx`, or named by the macro of the kind's component, `icon!("mdi:home")`, in any of the package's `.rs` files or in the Rust its `.rsx` writes. For icons, that is what `[telar.icons]` resolves, judged against its license policy and recorded beside the artifact.
///
/// The icon notice keeps the icons of the crates the package is built with as the last bake that knew them recorded; [`bake_package_with`] is the bake that is told them.
pub fn bake_package(package_dir: &Path, writer: &ArtifactWriter) -> Option<BakeReport> {
    bake_package_with(package_dir, writer, None)
}

/// [`bake_package`], told the crates the package is built with, as [`DependencyGraph::icon_dependencies`](crate::DependencyGraph::icon_dependencies) finds them, so its notice lists their icons beside its own. `None` keeps the ones the last bake recorded, for a caller that cannot ask cargo every time it bakes, such as the editor.
///
/// A package that names no asset of its own still writes the notice of what the crates it is built with baked, since it ships their icons.
pub fn bake_package_with(
    package_dir: &Path,
    writer: &ArtifactWriter,
    dependencies: Option<&[IconDependency]>,
) -> Option<BakeReport> {
    let rsx_files = telar_project::find_rsx_files_in_tree(package_dir);
    let manifest = match TelarManifest::load(package_dir) {
        Ok(manifest) => manifest,
        Err(e) => {
            let mut report = BakeReport::default();
            report.problems.push(BakeProblem::new(
                ProblemKind::Manifest(e),
                package_dir.join(telar_project::MANIFEST_FILENAME),
            ));
            return Some(report);
        }
    };
    let recording = Recording {
        library: manifest.telar.library,
        dependencies,
    };
    let id_kinds: Vec<(AssetKind, IdBaking)> = AssetKind::ALL
        .into_iter()
        .map(|kind| (kind, manifest.telar.id_baking(kind)))
        .filter(|(_, baking)| *baking != IdBaking::Off)
        .collect();
    let id_kind_list: Vec<AssetKind> = id_kinds.iter().map(|(kind, _)| *kind).collect();
    let mut id_refs: Vec<IdRef> = Vec::new();
    if !id_kind_list.is_empty() {
        for file in rust_files(package_dir) {
            if let Ok(source) = std::fs::read_to_string(&file) {
                collect_macro_ids(&source, &file, 1, &id_kind_list, &mut id_refs);
            }
        }
    }
    let telar_dir = package_dir.join(".telar");
    let previous_index = telar_project::read_index(&telar_dir).ok().flatten();
    if rsx_files.is_empty() && id_refs.is_empty() && previous_index.is_none() {
        if dependencies.is_none_or(<[IconDependency]>::is_empty)
            && matches!(read_icon_record(package_dir), Ok(None))
        {
            return None;
        }
        let icons = resolve_with(
            package_dir,
            &icons_section(&manifest, false),
            &[],
            recording,
        );
        if icons.problems.is_empty() && matches!(read_icon_record(package_dir), Ok(None)) {
            return None;
        }
        return Some(BakeReport {
            problems: icons.problems,
            ..BakeReport::default()
        });
    }

    let mut report = BakeReport::default();
    let mut refs: Vec<(PathBuf, AssetUse)> = Vec::new();
    for rsx in &rsx_files {
        let Ok(source) = std::fs::read_to_string(rsx) else {
            continue;
        };
        let Ok(doc) = telar_parser::parse(&source) else {
            continue;
        };
        let uses = asset_uses(&doc).into_iter();
        refs.extend(uses.map(|found| (rsx.clone(), found)));
        collect_id_refs(&doc, &source, rsx, &id_kind_list, &mut id_refs);
    }

    let assets_root = manifest.telar.assets_root(package_dir);
    let previous = Previous {
        // An entry baked in another format is not an expression this one can reuse, however unchanged its file.
        index: previous_index
            .as_ref()
            .filter(|index| index.format == telar_project::ASSET_ARTIFACT_FORMAT),
        source: std::fs::read_to_string(telar_dir.join(telar_project::ASSETS_SOURCE_FILENAME)).ok(),
    };

    let mut baked: Vec<BakedAsset> = Vec::new();
    // Keyed on path alone, matching `generate_assets`'s own uniqueness rule: two tags naming one file resolve to one entry rather than failing the whole package.
    let mut seen_paths = BTreeSet::new();
    for (_, AssetUse { kind, path, .. }) in &refs {
        let (kind, path) = (*kind, path.clone());
        if !seen_paths.insert(path.clone()) {
            continue;
        }
        let file_path = assets_root.join(&path);
        let bytes = match std::fs::read(&file_path) {
            Ok(bytes) => bytes,
            Err(e) => {
                report.problems.push(BakeProblem::new(
                    ProblemKind::AssetMissing {
                        asset: AssetRef { kind, path },
                        error: e.to_string(),
                    },
                    file_path,
                ));
                continue;
            }
        };
        match bake_one(kind, path.clone(), bytes, false, &previous) {
            Ok(asset) => baked.push(asset),
            Err(reason) => report.problems.push(BakeProblem::new(
                ProblemKind::AssetUndecodable {
                    asset: AssetRef { kind, path },
                    reason,
                },
                file_path,
            )),
        }
    }

    for (kind, baking) in &id_kinds {
        if *baking == IdBaking::Required {
            for reference in id_refs
                .iter()
                .filter(|reference| reference.kind == *kind && reference.literal.is_none())
            {
                report.problems.push(BakeProblem::new(
                    ProblemKind::IdNotLiteral {
                        line: reference.line,
                        kind: *kind,
                        tag: reference.tag.clone(),
                        prop: reference.prop.clone(),
                        written: reference.written.clone(),
                    },
                    &reference.file,
                ));
            }
        }
    }
    let icon_refs: Vec<IdRef> = id_refs
        .into_iter()
        .filter(|reference| reference.kind == AssetKind::Icon)
        .collect();
    let bakes_icons = id_kinds.iter().any(|(kind, _)| *kind == AssetKind::Icon);
    let icons = resolve_with(
        package_dir,
        &icons_section(&manifest, bakes_icons),
        &icon_refs,
        recording,
    );
    report.problems.extend(icons.problems);
    for icon in icons.icons {
        let id = icon.id.to_string();
        match bake_one(
            AssetKind::Icon,
            id.clone(),
            icon.svg,
            icon.monochrome,
            &previous,
        ) {
            Ok(asset) => baked.push(asset),
            Err(reason) => report.problems.push(BakeProblem::new(
                ProblemKind::IconUndecodable {
                    line: icon.line,
                    id,
                    reason,
                },
                icon.file,
            )),
        }
    }

    let mut strokes: Vec<(&Path, &StrokeSetting, String)> = Vec::new();
    for (file, AssetUse { path, stroke, .. }) in &refs {
        strokes.extend(stroke.as_ref().map(|set| (&**file, set, path.clone())));
    }
    let section = icons_section(&manifest, bakes_icons);
    for IdRef {
        literal,
        stroke,
        file,
        ..
    } in &icon_refs
    {
        if let (Some(set), Some(id)) = (stroke, literal)
            && let Ok(id) = section.icon_id(id)
        {
            strokes.push((file, set, id.to_string()));
        }
    }
    report.problems.extend(ignored_strokes(&strokes, &baked));

    let generated = match telar_project::generate_assets(&baked, writer) {
        Ok(generated) => generated,
        Err(reason) => {
            report.problems.push(BakeProblem::new(
                ProblemKind::ArtifactUngenerated { reason },
                package_dir,
            ));
            return Some(report);
        }
    };

    report.baked = generated.index.entries.len();
    match telar_project::write_generated(&telar_dir, &generated) {
        Ok(changed) => report.changed = changed,
        Err(e) => report.problems.push(BakeProblem::new(
            ProblemKind::ArtifactUnwritable {
                error: e.to_string(),
            },
            &telar_dir,
        )),
    }
    Some(report)
}

/// The `[telar.icons]` the bake resolves the package's own ids through, which names no source unless the package bakes icons. Its license policy holds either way, since it also judges the icons of the crates the package is built with.
fn icons_section(manifest: &TelarManifest, bakes_icons: bool) -> IconsSection {
    match manifest.telar.icons.clone() {
        Some(section) if bakes_icons => section,
        Some(section) => IconsSection {
            licenses: section.licenses,
            ..IconsSection::default()
        },
        None => IconsSection::default(),
    }
}

/// The artifact a previous bake left, consulted so an asset whose content is unchanged keeps the expression already written for it.
struct Previous<'a> {
    index: Option<&'a AssetIndex>,
    source: Option<String>,
}

/// One asset as the artifact will hold it: the expression a previous bake wrote for these exact bytes, or a fresh bake of them. `Err` says why the bytes do not bake.
fn bake_one(
    kind: AssetKind,
    path: String,
    bytes: Vec<u8>,
    monochrome: bool,
    previous: &Previous<'_>,
) -> Result<BakedAsset, String> {
    let hash = telar_project::content_hash(&bytes);
    let cached_expr = previous
        .index
        .zip(previous.source.as_deref())
        .and_then(|(index, source)| {
            let entry = index
                .entries
                .iter()
                .find(|e| e.path == path && e.kind == kind && e.hash == hash)?;
            telar_project::baked_init_expr(source, &entry.static_name)
        });

    let init_expr = match cached_expr {
        Some(expr) => expr,
        None => super::baker_for(kind).bake(&bytes)?,
    };

    Ok(BakedAsset {
        kind,
        path,
        content: bytes,
        init_expr,
        monochrome,
    })
}

/// Each of `settings`, the file it is written in, what it says and the path or id of the artwork it says it of, whose artwork was baked with no stroke for it to change.
fn ignored_strokes(
    settings: &[(&Path, &StrokeSetting, String)],
    baked: &[BakedAsset],
) -> Vec<BakeProblem> {
    let mut reasons: BTreeMap<&str, Option<NoStrokes>> = BTreeMap::new();
    let mut found = Vec::new();
    for (file, StrokeSetting { attr, line }, path) in settings {
        let reason = *reasons.entry(path).or_insert_with(|| {
            let asset = baked.iter().find(|asset| asset.path == *path)?;
            let svg = std::str::from_utf8(&asset.content).ok()?;
            renderer_assets::no_strokes(svg).ok().flatten()
        });
        if let Some(reason) = reason {
            found.push(BakeProblem::new(
                ProblemKind::StrokeIgnored {
                    line: *line,
                    attr: attr.clone(),
                    path: path.clone(),
                    reason,
                },
                *file,
            ));
        }
    }
    found
}

/// A static, quoted asset path a view names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetUse {
    /// What kind of asset the element draws.
    pub kind: AssetKind,
    /// The path as the bake keys it, with `/` separators.
    pub path: String,
    /// What the element says of the strokes of its artwork, for an `svg`.
    pub stroke: Option<StrokeSetting>,
}

/// Every `kind.attr` reference an `.rsx` document's view (and its `[preview]` bodies) makes to a static, quoted asset path. Mirrors `telar-analyzer`'s `document_links` walk, minus the LSP-only concerns: a dynamic `src:$signal`/`src:expr` names no file to bake, so only `Value::Quoted` is collected.
pub fn asset_uses(doc: &RsxDocument) -> Vec<AssetUse> {
    let mut found = Vec::new();
    for nodes in doc.views() {
        collect_nodes(nodes, &mut found);
    }
    for preview in &doc.previews {
        collect_nodes(&preview.body, &mut found);
    }
    found
}

fn collect_nodes(nodes: &[ViewNode], out: &mut Vec<AssetUse>) {
    for node in nodes {
        match node {
            ViewNode::Element(el) => {
                if let Some(kind) = AssetKind::for_tag(&el.tag) {
                    let stroke = (kind == AssetKind::Svg)
                        .then(|| StrokeSetting::of(el))
                        .flatten();
                    for attr in &el.attributes {
                        if attr.key == kind.attr() && attr.value.is_quoted() {
                            let text = attr.value.text().trim();
                            if !text.is_empty() {
                                out.push(AssetUse {
                                    kind,
                                    path: text.replace('\\', "/"),
                                    stroke: stroke.clone(),
                                });
                            }
                        }
                    }
                }
                collect_nodes(&el.children, out);
            }
            ViewNode::IfBlock(block) => {
                collect_nodes(&block.then_branch, out);
                if let Some(else_branch) = &block.else_branch {
                    collect_nodes(else_branch, out);
                }
            }
            ViewNode::ForBlock(block) => collect_nodes(&block.body, out),
            ViewNode::MatchBlock(block) => {
                for arm in &block.arms {
                    collect_nodes(&arm.body, out);
                }
            }
            ViewNode::Placement(placement) => collect_nodes(&placement.body, out),
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => {}
        }
    }
}

#[cfg(test)]
#[path = "package.test.rs"]
mod tests;
