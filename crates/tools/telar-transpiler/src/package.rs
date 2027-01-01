//! Transpiling a whole package: the walk over `src/**/*.rsx`, and where the generated Rust lands.
//!
//! The loop itself is what this exists for. It was written three times — once inside the `app!` macro, once in the golden harness, and a third time in the editor's live mirror — and the copies drifted: which name a file is transpiled under, which theme it resolves, whether the hot-reload rewrite applies. All three now ask this module, so a disagreement is a compile error rather than a snapshot nobody re-reads.
//!
//! Writing is separate from transpiling ([`write_package`] from [`transpile_package`]) because the golden harness compares output it must never put on disk, and the macro needs the set of paths it wrote to tell live output from what a deleted `.rsx` left behind.

use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use telar_project::{BUILD_ARTIFACT_FORMAT, BuildEntry, BuildFlavor, BuildIndex, relative_slashed};

use crate::codegen::{TranspileInput, TranspiledSource, transpile};
use crate::error::TranspileError;
use crate::source_map::SourceMap;
use telar_project::{AssetContext, PreludeEntry};

/// Everything a package transpile needs to know, and nothing it can read behind the caller's back.
#[cfg(feature = "transpile")]
pub struct PackageOptions<'a> {
    /// The package's `src/`, which every `.rsx` under it is transpiled and every output path is mirrored from.
    pub src_dir: &'a Path,
    /// Concrete theme type path the package's `use_theme` resolves against — see [`crate::resolve_theme_type`], which is how a caller that did not parse the `app!` invocation itself gets one.
    pub theme_type: Option<&'a str>,
    /// The package's baked asset artifact, which static `svg`/`image` `src:"…"` references resolve against.
    pub assets: Option<&'a AssetContext>,
    /// The crates the package's `.rsx` glob-imports besides `telar` and itself — see [`telar_project::resolve_prelude`], which is how every caller reads the package's `[telar] prelude`.
    pub prelude: &'a [PreludeEntry],
    /// Whether the package is a `[telar] library`, whose `$theme` reads the shared `ThemeTokens` because it cannot name its application's theme type: the `library` key of [`telar_project::TelarManifest`], which every writer reads from the package's own `telar.toml`.
    pub library: bool,
    /// Which shape to produce: whether the build is hot-reloadable, which changes the Rust for the same source and so needs its own output directory.
    pub flavor: BuildFlavor,
}

/// One transpiled `.rsx`: where it came from, where it goes, and what it produced.
#[cfg(feature = "transpile")]
#[derive(Debug)]
pub struct GeneratedFile {
    /// The `.rsx` this was generated from.
    pub rsx_path: PathBuf,
    /// Content hash of the source this was produced from — recorded here rather than re-read later, so the artifact cannot claim an output belongs to a file it never saw.
    pub source_hash: String,
    /// Output path relative to the generated directory, mirroring the file's place under `src/`.
    pub rel_out: PathBuf,
    /// Where the source names a handle bare, as [`crate::handles::bare_handles`] finds them.
    pub handles: Vec<Range<usize>>,
    /// The generated Rust and its source map.
    pub source: TranspiledSource,
}

#[cfg(feature = "transpile")]
impl GeneratedFile {
    /// The `.rs` this file is written to under `generated_dir`.
    pub fn out_path(&self, generated_dir: &Path) -> PathBuf {
        generated_dir.join(&self.rel_out)
    }
}

#[cfg(feature = "transpile")]
/// What stopped a package transpile, with the file it happened in — the whole reason this is not a bare [`TranspileError`], which knows a line but not which file's.
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    /// Formatted as the compiler formats a location, so a macro relaying this as `compile_error!` already names the `.rsx` and the line rather than the generated Rust.
    #[error("{}:{line}: {message}", path.display())]
    Parse {
        /// The `.rsx` that did not parse.
        path: PathBuf,
        /// The 1-based `.rsx` line the parser stopped at.
        line: usize,
        /// What the parser objected to.
        message: String,
    },
    #[error("failed to read {}: {source}", path.display())]
    /// The `.rsx` file could not be read.
    Read {
        /// The `.rsx` that could not be read.
        path: PathBuf,
        /// Why the read failed.
        source: std::io::Error,
    },
    #[error("failed to transpile {}: {source}", path.display())]
    /// The `.rsx` parsed but could not be generated as Rust.
    Codegen {
        /// The `.rsx` that could not be transpiled.
        path: PathBuf,
        /// What stopped the transpile.
        source: TranspileError,
    },
    #[error("failed to write {}: {source}", path.display())]
    /// A generated file could not be written.
    Write {
        /// The generated file that could not be written.
        path: PathBuf,
        /// Why the write failed.
        source: std::io::Error,
    },
}

#[cfg(feature = "transpile")]
impl PackageError {
    /// The file this stopped on.
    pub fn path(&self) -> &Path {
        match self {
            Self::Parse { path, .. }
            | Self::Read { path, .. }
            | Self::Codegen { path, .. }
            | Self::Write { path, .. } => path,
        }
    }

    fn broken_line(&self) -> Option<telar_project::BrokenLine> {
        match self {
            Self::Parse { line, message, .. } => Some(telar_project::BrokenLine {
                line: *line,
                reason: message.clone(),
            }),
            Self::Read { .. } | Self::Codegen { .. } | Self::Write { .. } => None,
        }
    }

    /// The record the macro reads when no artifact can be produced, taken against the source as it is now.
    fn to_refusal(&self, src_dir: &Path) -> telar_project::Refusal {
        let path = self.path();
        telar_project::Refusal {
            source: relative_slashed(path, src_dir).map(|relative| telar_project::FailedSource {
                path: relative,
                hash: std::fs::read(path)
                    .ok()
                    .map(|bytes| telar_project::content_hash(&bytes)),
                broke: self.broken_line(),
            }),
            message: self.to_string(),
        }
    }
}

/// Every file of a package its transpile refused, in the order the sources are walked; never empty.
#[cfg(feature = "transpile")]
#[derive(Debug)]
pub struct PackageErrors(Vec<PackageError>);

#[cfg(feature = "transpile")]
impl PackageErrors {
    /// One error per file refused.
    pub fn iter(&self) -> impl Iterator<Item = &PackageError> {
        self.0.iter()
    }

    /// The record the macro reads when no artifact can be produced, taken against the sources as they are now.
    pub fn to_build_failure(
        &self,
        src_dir: &Path,
        writer: &telar_project::ArtifactWriter,
    ) -> telar_project::BuildFailure {
        let refused = self.iter().map(|error| error.to_refusal(src_dir)).collect();
        telar_project::BuildFailure::new(writer, refused)
    }
}

#[cfg(feature = "transpile")]
impl std::fmt::Display for PackageErrors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (at, error) in self.iter().enumerate() {
            if at > 0 {
                f.write_str("\n")?;
            }
            error.fmt(f)?;
        }
        Ok(())
    }
}

#[cfg(feature = "transpile")]
impl std::error::Error for PackageErrors {}

#[cfg(feature = "transpile")]
/// Transpiles every `.rsx` under `options.src_dir`, in a stable order, touching no disk beyond reading the sources.
///
/// Each file is transpiled under its own stem and knows nothing of its siblings, so this is a plain walk: there is no cross-file pre-pass to keep in step, and adding one would be what makes a single-file edit re-read the whole package.
///
/// A file refused does not stop the ones after it: every one of them is in the error, so one run says all there is to fix.
pub fn transpile_package(
    options: &PackageOptions<'_>,
) -> Result<Vec<GeneratedFile>, PackageErrors> {
    let mut files = Vec::new();
    let mut refused = Vec::new();
    for rsx_path in telar_project::find_rsx_files(options.src_dir) {
        // Outside `src/` there is no place in the mirrored output tree, and `find_rsx_files` yields nothing outside it — so this drops nothing in practice and refuses to invent a path if it ever does.
        let Some(rel_out) = telar_project::relative_output_path(&rsx_path, options.src_dir) else {
            continue;
        };
        match transpile_one(rsx_path, rel_out, options) {
            Ok(file) => files.push(file),
            Err(error) => refused.push(error),
        }
    }
    match refused.is_empty() {
        true => Ok(files),
        false => Err(PackageErrors(refused)),
    }
}

#[cfg(feature = "transpile")]
fn transpile_one(
    rsx_path: PathBuf,
    rel_out: PathBuf,
    options: &PackageOptions<'_>,
) -> Result<GeneratedFile, PackageError> {
    let text = std::fs::read_to_string(&rsx_path).map_err(|source| PackageError::Read {
        path: rsx_path.clone(),
        source,
    })?;
    let document = telar_parser::parse(&text).map_err(|e| PackageError::Parse {
        path: rsx_path.clone(),
        line: e.line,
        message: e.message.clone(),
    })?;
    let source_hash = telar_project::content_hash(text.as_bytes());
    let source =
        generate(&rsx_path, &document, &text, options).map_err(|source| PackageError::Codegen {
            path: rsx_path.clone(),
            source,
        })?;
    Ok(GeneratedFile {
        rsx_path,
        source_hash,
        rel_out,
        handles: crate::handles::bare_handles(&text),
        source,
    })
}

#[cfg(feature = "transpile")]
/// Transpiles one `.rsx` of the package from `source` rather than from disk, exactly as [`transpile_package`] would transpile it were `source` saved at `rsx_path`.
///
/// For a writer holding text no file has yet: the editor's live mirror, which has to produce what the build will from the buffer being typed.
pub fn transpile_buffer(
    rsx_path: &Path,
    source: &str,
    options: &PackageOptions<'_>,
) -> Result<TranspiledSource, TranspileError> {
    generate(rsx_path, &telar_parser::parse(source)?, source, options)
}

#[cfg(feature = "transpile")]
fn generate(
    rsx_path: &Path,
    document: &telar_parser::RsxDocument,
    source: &str,
    options: &PackageOptions<'_>,
) -> Result<TranspiledSource, TranspileError> {
    if telar_project::is_module_root(rsx_path) {
        return crate::codegen::module_root(document, telar_project::MODULE_CHILDREN_FILENAME);
    }
    let imports = crate::style_import::resolve_style_imports(
        rsx_path,
        options.src_dir,
        &document.style,
        &|path| match path == rsx_path {
            true => Some(source.to_string()),
            false => std::fs::read_to_string(path).ok(),
        },
    );
    let package_path = options
        .src_dir
        .parent()
        .and_then(|package| relative_slashed(rsx_path, package));
    let input = TranspileInput {
        document,
        source,
        component_name: &telar_project::component_name(rsx_path)?,
        theme_type: options.theme_type,
        assets: options.assets,
        prelude: options.prelude,
        library: options.library,
        hot_reload: options.flavor.is_hot(),
        rsx_path: package_path.as_deref(),
        imports: &imports,
    };
    match telar_project::is_preview_file(rsx_path) {
        true => crate::codegen::preview_file(input),
        false => transpile(input),
    }
}

#[cfg(feature = "transpile")]
/// Writes each file's Rust and its `.rs.map` sidecar under `generated_dir`, returning every `.rs` path written.
///
/// The returned set is what tells live output from an orphan: anything else under the directory belongs to a `.rsx` that was renamed or deleted, which is [`telar_project::prune_stale_generated`]'s input.
pub fn write_package(
    files: &[GeneratedFile],
    generated_dir: &Path,
) -> Result<HashSet<PathBuf>, PackageError> {
    let mut written = HashSet::new();
    for file in files {
        let out_path = file.out_path(generated_dir);
        if let Some(parent) = out_path.parent() {
            write_error(&out_path, std::fs::create_dir_all(parent))?;
        }
        write_error(
            &out_path,
            telar_project::write_if_changed_atomic(&out_path, &file.source.rust_code),
        )?;
        // Beside the build file, so the editor extension and `cargo telar check` can put a diagnostic on the generated Rust back onto the `.rsx` line — and the column — the author wrote.
        let map = SourceMap::new(
            file.source.source_map.clone(),
            file.source.expr_spans.clone(),
        );
        let map_path = out_path.with_extension("rs.map");
        write_error(
            &map_path,
            telar_project::write_if_changed_atomic(&map_path, &map.to_json()),
        )?;
        written.insert(out_path);
    }
    Ok(written)
}

#[cfg(feature = "transpile")]
/// The index describing what a transpile produced, for a reader that would rather wire the output than produce it again.
///
/// Written by `cargo telar transpile` beside the generated directory; read by the macro, which compares it against the sources on disk before trusting a line of it.
///
/// **A project that will not install the CLI produces its own**, from a `build.rs` with this crate as a build-dependency — which cargo re-runs on a `.rsx` edit for real, rather than through the `include_str!` a proc macro has to fake it with:
///
/// ```no_run
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let package = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
/// let src_dir = package.join("src");
/// let telar = telar_project::TelarManifest::load(&package)?.telar;
/// let theme = telar_transpiler::resolve_theme_type(&package, &telar);
/// let prelude = telar.prelude();
/// // What the macro compares the index against: the `telar` this project resolves, not this crate's own. One that does not read what this crate writes is an error here.
/// let workspace = telar_project::find_workspace_root(&package).unwrap_or_else(|| package.clone());
/// let resolved = telar_project::ResolvedTelar::resolve(&workspace).ok_or("no telar dependency")?;
/// let writer = telar_project::ArtifactWriter::new("build.rs", &resolved)?;
/// let assets = telar_project::AssetContext::load(&package, &telar, writer.telar_version());
///
/// let flavor = telar_project::BuildFlavor::Plain;
/// let files = telar_transpiler::transpile_package(&telar_transpiler::PackageOptions {
///     src_dir: &src_dir,
///     theme_type: theme.as_deref(),
///     assets: Some(&assets),
///     prelude,
///     library: telar.library,
///     flavor,
/// })?;
/// telar_transpiler::write_package(&files, &telar_project::generated_dir(&package, flavor))?;
/// let index = telar_transpiler::build_index(&files, &src_dir, theme.as_deref(), prelude, &writer);
/// telar_project::write_build_index(&package, flavor, &index)?;
///
/// for file in &files {
///     println!("cargo:rerun-if-changed={}", file.rsx_path.display());
/// }
/// for manifest in telar_project::TelarManifest::files(&package) {
///     println!("cargo:rerun-if-changed={}", manifest.display());
/// }
/// # Ok(())
/// # }
/// ```
pub fn build_index(
    files: &[GeneratedFile],
    src_dir: &Path,
    theme_type: Option<&str>,
    prelude: &[PreludeEntry],
    writer: &telar_project::ArtifactWriter,
) -> BuildIndex {
    BuildIndex {
        format: BUILD_ARTIFACT_FORMAT,
        producer: writer.producer().to_string(),
        telar_version: writer.telar_version().to_string(),
        theme: theme_type.map(str::to_string),
        prelude: prelude
            .iter()
            .map(|entry| entry.path().to_string())
            .collect(),
        uses_assets: files
            .iter()
            .any(|file| file.source.rust_code.contains(telar_project::ASSETS_MODULE)),
        entries: files
            .iter()
            .filter_map(|file| {
                Some(BuildEntry {
                    source: relative_slashed(&file.rsx_path, src_dir)?,
                    hash: file.source_hash.clone(),
                    output_hash: telar_project::content_hash(file.source.rust_code.as_bytes()),
                    previews: !file.source.preview_names.is_empty(),
                    handles: file.handles.clone(),
                })
            })
            .collect(),
    }
}

#[cfg(feature = "transpile")]
fn write_error(path: &Path, result: std::io::Result<()>) -> Result<(), PackageError> {
    result.map_err(|source| PackageError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(all(test, feature = "transpile"))]
#[path = "package.test.rs"]
mod tests;

/// The artifact's own tests live here rather than beside [`BuildIndex`](telar_project::BuildIndex): what they assert is whether an index still answers for sources it was written from, and producing one means running a real transpile.
#[cfg(test)]
#[path = "build_artifact.test.rs"]
mod artifact_tests;
