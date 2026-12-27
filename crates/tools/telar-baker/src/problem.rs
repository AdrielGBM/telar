//! What a bake found wrong, as data: what went wrong, the file it is with and, where the bake knows it, the reference in a package's sources it came from. Each caller words and places it where its user is looking, a terminal line for the CLI, a diagnostic on a buffer's line for the analyzer.

use std::fmt;
use std::path::PathBuf;

use i18n_core::{LocaleTag, SourceProblem};
use icons_core::IconIdError;
use renderer_assets::NoStrokes;
use telar_project::{AssetContext, AssetKind, ManifestError, icon_id_message};

/// Whether a build may go on from a problem. An error leaves everything else baked, so an editor keeps answering for the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The bake went on and the result is usable.
    Warning,
    /// What the problem touches is left unbaked or out of date.
    Error,
}

/// One thing a bake found wrong, and the file it is with.
#[derive(Debug)]
pub struct BakeProblem {
    /// What went wrong.
    pub kind: ProblemKind,
    /// What the problem is with: the `telar.toml`, the asset or source file, the `.telar/` directory, or the package or dependency directory whose record is at fault.
    pub file: PathBuf,
}

/// A `src:"…"` reference to an asset file, its path as the bake keys it, with `/` separators.
#[derive(Debug, Clone)]
pub struct AssetRef {
    /// What kind of asset the `src` names.
    pub kind: AssetKind,
    /// The path as the bake keys it.
    pub path: String,
}

/// Where in a package's sources a problem came from.
#[derive(Debug, Clone, Copy)]
pub enum Origin<'a> {
    /// Every `src:"…"` naming this asset path, wherever in the package it is written.
    Asset(&'a AssetRef),
    /// A 1-based line of [`BakeProblem::file`].
    Line(usize),
}

/// What went wrong in a bake; the variants that carry a `line` give a 1-based line of [`BakeProblem::file`].
#[derive(Debug)]
pub enum ProblemKind {
    /// The package's `telar.toml` could not be read or is invalid.
    Manifest(ManifestError),
    /// An asset file a `src:"…"` names is not there.
    AssetMissing {
        /// The asset that was asked for.
        asset: AssetRef,
        /// What reading the file reported.
        error: String,
    },
    /// An asset file exists but its bytes could not be baked.
    AssetUndecodable {
        /// The asset that failed.
        asset: AssetRef,
        /// Why the bytes were refused.
        reason: String,
    },
    /// An attribute says how to draw the strokes of artwork that has none, where it changes nothing, which only warns.
    StrokeIgnored {
        /// The line of the element.
        line: usize,
        /// The attribute, `stroke_width` or `stroke_in_pixels`.
        attr: String,
        /// The path of the SVG, or the id of the icon, as the bake keys it.
        path: String,
        /// Why the artwork has no stroke.
        reason: NoStrokes,
    },
    /// A prop that names an asset by id holds a signal or expression, which cannot be baked.
    IdNotLiteral {
        /// The line the prop is written on.
        line: usize,
        /// The kind of asset the prop names.
        kind: AssetKind,
        /// The component the prop was given to.
        tag: String,
        /// The prop the id was given to.
        prop: String,
        /// The value as written.
        written: String,
    },
    /// An icon id is not a valid `set:name` id.
    IconIdInvalid {
        /// The line the id is written on.
        line: usize,
        /// What is wrong with the id.
        error: IconIdError,
    },
    /// No configured icon source has the icon.
    IconNotFound {
        /// The line the id is written on.
        line: usize,
        /// The icon id.
        id: String,
        /// A description of the sources that were asked.
        searched: String,
    },
    /// A source that should know the icon is broken, so the id could not be resolved.
    IconUnresolvable {
        /// The line the id is written on.
        line: usize,
        /// The icon id.
        id: String,
        /// What the source reported.
        reason: String,
    },
    /// The icon was found but its SVG could not be baked.
    IconUndecodable {
        /// The line the id is written on.
        line: usize,
        /// The icon id.
        id: String,
        /// Why the SVG was refused.
        reason: String,
    },
    /// An icon set's license is not on the package's allow list, which only warns.
    IconSetUnlisted {
        /// The line of the first icon of the set.
        line: usize,
        /// The set's prefix.
        set: String,
        /// The finished message for the license problem.
        message: String,
    },
    /// Its icons are left unbaked, unlike a dependency's refused set, which already shipped.
    IconSetRefused {
        /// The line of the first icon of the set.
        line: usize,
        /// The set's prefix.
        set: String,
        /// The finished message for the license problem.
        message: String,
    },
    /// A dependency ships icons of a set whose license is not on this package's allow list, which only warns.
    DependencyIconSetUnlisted {
        /// The crate that baked the icons.
        dependency: String,
        /// The set's prefix.
        set: String,
        /// The finished message for the license problem.
        message: String,
    },
    /// Still ships, because the dependency already baked it.
    DependencyIconSetRefused {
        /// The crate that baked the icons.
        dependency: String,
        /// The set's prefix.
        set: String,
        /// The finished message for the license problem.
        message: String,
    },
    /// Its icons are left out of the package's license notice.
    DependencyIconsUnread {
        /// The crate whose icons could not be read.
        dependency: String,
        /// Whether the dependency is a `[telar] library`, read through the record it ships, rather than a local crate.
        library: bool,
        /// What is wrong with the record.
        problem: String,
    },
    /// The package's icon record cannot be read, and this bake replaces it.
    IconRecordUnreadable {
        /// What is wrong with the record.
        problem: String,
    },
    /// The package's icon record could not be written.
    IconRecordUnwritable {
        /// What the write reported.
        error: String,
    },
    /// The baked asset artifact could not be generated.
    ArtifactUngenerated {
        /// Why generation failed.
        reason: String,
    },
    /// A baked artifact could not be written.
    ArtifactUnwritable {
        /// What the write reported.
        error: String,
    },
    /// A catalog file could not be read.
    CatalogUnreadable {
        /// What the read reported.
        error: String,
    },
    /// A catalog file's contents are not a valid catalog.
    CatalogInvalid {
        /// What is wrong with it.
        problem: SourceProblem,
    },
    /// A locale file names a locale with more than one variant, which a baked catalog cannot hold.
    LocaleNotBakeable {
        /// The locale the file is for.
        locale: LocaleTag,
    },
    /// The file is still baked, but a change to it will not mark the catalog stale.
    CatalogNameNotUtf8,
}

/// Every problem one bake turned up, in the order it found them.
#[derive(Debug, Default)]
pub struct Problems(Vec<BakeProblem>);

impl Problems {
    pub(crate) fn push(&mut self, problem: BakeProblem) {
        self.0.push(problem);
    }

    /// The problems in the order they were found.
    pub fn as_slice(&self) -> &[BakeProblem] {
        &self.0
    }

    /// Iterates the problems in the order they were found.
    pub fn iter(&self) -> std::slice::Iter<'_, BakeProblem> {
        self.0.iter()
    }

    /// Whether the bake found nothing wrong.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The problems the bake went on from.
    pub fn warnings(&self) -> impl Iterator<Item = &BakeProblem> {
        self.with_severity(Severity::Warning)
    }

    /// The problems that left something unbaked or out of date.
    pub fn errors(&self) -> impl Iterator<Item = &BakeProblem> {
        self.with_severity(Severity::Error)
    }

    /// Whether any problem is an error.
    pub fn has_errors(&self) -> bool {
        self.errors().next().is_some()
    }

    fn with_severity(&self, severity: Severity) -> impl Iterator<Item = &BakeProblem> {
        self.0
            .iter()
            .filter(move |problem| problem.severity() == severity)
    }
}

impl Extend<BakeProblem> for Problems {
    fn extend<I: IntoIterator<Item = BakeProblem>>(&mut self, problems: I) {
        self.0.extend(problems);
    }
}

impl IntoIterator for Problems {
    type Item = BakeProblem;
    type IntoIter = std::vec::IntoIter<BakeProblem>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a Problems {
    type Item = &'a BakeProblem;
    type IntoIter = std::slice::Iter<'a, BakeProblem>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl BakeProblem {
    /// A problem of `kind` with `file`.
    pub fn new(kind: ProblemKind, file: impl Into<PathBuf>) -> Self {
        Self {
            kind,
            file: file.into(),
        }
    }

    /// Whether a build may go on from this problem.
    pub fn severity(&self) -> Severity {
        match self.kind {
            ProblemKind::StrokeIgnored { .. }
            | ProblemKind::IconSetUnlisted { .. }
            | ProblemKind::DependencyIconSetUnlisted { .. }
            | ProblemKind::DependencyIconsUnread { .. }
            | ProblemKind::IconRecordUnreadable { .. }
            | ProblemKind::IconRecordUnwritable { .. }
            | ProblemKind::CatalogNameNotUtf8 => Severity::Warning,
            ProblemKind::Manifest(_)
            | ProblemKind::AssetMissing { .. }
            | ProblemKind::AssetUndecodable { .. }
            | ProblemKind::IdNotLiteral { .. }
            | ProblemKind::IconIdInvalid { .. }
            | ProblemKind::IconNotFound { .. }
            | ProblemKind::IconUnresolvable { .. }
            | ProblemKind::IconUndecodable { .. }
            | ProblemKind::IconSetRefused { .. }
            | ProblemKind::DependencyIconSetRefused { .. }
            | ProblemKind::ArtifactUngenerated { .. }
            | ProblemKind::ArtifactUnwritable { .. }
            | ProblemKind::CatalogUnreadable { .. }
            | ProblemKind::CatalogInvalid { .. }
            | ProblemKind::LocaleNotBakeable { .. } => Severity::Error,
        }
    }

    /// `None` where the bake knows no line or `src:"…"` it came from: the package's `telar.toml`, a dependency's icons, its artifacts or records, or a catalog file as a whole.
    pub fn origin(&self) -> Option<Origin<'_>> {
        match &self.kind {
            ProblemKind::AssetMissing { asset, .. }
            | ProblemKind::AssetUndecodable { asset, .. } => Some(Origin::Asset(asset)),
            ProblemKind::StrokeIgnored { line, .. }
            | ProblemKind::IdNotLiteral { line, .. }
            | ProblemKind::IconIdInvalid { line, .. }
            | ProblemKind::IconNotFound { line, .. }
            | ProblemKind::IconUnresolvable { line, .. }
            | ProblemKind::IconUndecodable { line, .. }
            | ProblemKind::IconSetUnlisted { line, .. }
            | ProblemKind::IconSetRefused { line, .. } => Some(Origin::Line(*line)),
            ProblemKind::CatalogInvalid { problem } => problem.line().map(Origin::Line),
            ProblemKind::Manifest(_)
            | ProblemKind::DependencyIconSetUnlisted { .. }
            | ProblemKind::DependencyIconSetRefused { .. }
            | ProblemKind::DependencyIconsUnread { .. }
            | ProblemKind::IconRecordUnreadable { .. }
            | ProblemKind::IconRecordUnwritable { .. }
            | ProblemKind::ArtifactUngenerated { .. }
            | ProblemKind::ArtifactUnwritable { .. }
            | ProblemKind::CatalogUnreadable { .. }
            | ProblemKind::LocaleNotBakeable { .. }
            | ProblemKind::CatalogNameNotUtf8 => None,
        }
    }
}

/// The problem without its [`Origin::Line`], which each caller states in its own terms.
impl fmt::Display for BakeProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = self.file.display();
        match &self.kind {
            ProblemKind::Manifest(error) => write!(f, "{error}"),
            ProblemKind::AssetMissing { asset, error } => write!(
                f,
                "cannot bake {} asset `{}`: not found at {file} ({error})",
                asset.kind.label(),
                asset.path
            ),
            ProblemKind::AssetUndecodable { asset, reason } => write!(
                f,
                "cannot bake {} asset `{}` from {file}: {reason}",
                asset.kind.label(),
                asset.path
            ),
            ProblemKind::StrokeIgnored {
                attr, path, reason, ..
            } => match reason {
                NoStrokes::Filled => write!(
                    f,
                    "`{attr}` changes nothing on `{path}`: every shape of it is filled, so it has no stroke; it takes artwork drawn in strokes"
                ),
                NoStrokes::Pixels => write!(
                    f,
                    "`{attr}` changes nothing on `{path}`: it uses a filter, a mask, a pattern or another feature that is drawn as pixels, so its strokes keep the width they were drawn with"
                ),
            },
            ProblemKind::IdNotLiteral {
                kind,
                tag,
                prop,
                written,
                ..
            } => {
                let message = AssetContext::dynamic_id_message(*kind, tag, prop);
                write!(
                    f,
                    "`{prop}:{written}` — {}",
                    message.trim_start_matches("rsx: ")
                )
            }
            ProblemKind::IconIdInvalid { error, .. } => f.write_str(&icon_id_message(error)),
            ProblemKind::IconNotFound { id, searched, .. } => {
                write!(f, "no icon source has `{id}`: it is in none of {searched}")
            }
            ProblemKind::IconUnresolvable { id, reason, .. } => {
                write!(f, "could not resolve `{id}`: {reason}")
            }
            ProblemKind::IconUndecodable { id, reason, .. } => {
                write!(f, "cannot bake icon `{id}`: {reason}")
            }
            ProblemKind::IconSetUnlisted { message, .. }
            | ProblemKind::IconSetRefused { message, .. } => write!(f, "{message}"),
            ProblemKind::DependencyIconSetUnlisted {
                dependency,
                message,
                ..
            }
            | ProblemKind::DependencyIconSetRefused {
                dependency,
                message,
                ..
            } => write!(
                f,
                "`{dependency}`, which this package is built with, ships icons this package's license policy has not accepted: {message}"
            ),
            ProblemKind::DependencyIconsUnread {
                dependency,
                library,
                problem,
            } => write!(
                f,
                "the icons `{dependency}` draws are left out of this package's license notice: in {file}, {problem}. {}",
                if *library {
                    "A library has to be packaged with a `cargo telar` that ships its icon record"
                } else {
                    "Bake it again to rewrite its record"
                }
            ),
            ProblemKind::IconRecordUnreadable { problem } => write!(
                f,
                "in {file}, {problem}; this bake replaces it with only what it resolves itself"
            ),
            ProblemKind::IconRecordUnwritable { error } => {
                write!(f, "could not write the icon record in {file}: {error}")
            }
            ProblemKind::ArtifactUngenerated { reason } => {
                write!(f, "could not bake assets for {file}: {reason}")
            }
            ProblemKind::ArtifactUnwritable { error } => {
                write!(f, "could not write {file}: {error}")
            }
            ProblemKind::CatalogUnreadable { error } => {
                write!(f, "catalog: reading {file}: {error}")
            }
            ProblemKind::CatalogInvalid { problem } => match problem {
                _ if problem.line().is_some() => write!(f, "catalog: {problem}"),
                SourceProblem::Syntax { .. } => write!(f, "catalog: parsing {file}: {problem}"),
                SourceProblem::PluralNotString { .. }
                | SourceProblem::UnsupportedType { .. }
                | SourceProblem::DuplicateKey { .. }
                | SourceProblem::NotALocale(_) => write!(f, "catalog: {file}: {problem}"),
            },
            ProblemKind::LocaleNotBakeable { locale } => write!(
                f,
                "catalog: {file} is the locale `{locale}`, which has {} variants; a baked catalog holds a locale with at most one, so name it with one variant or none",
                locale.variants().len()
            ),
            ProblemKind::CatalogNameNotUtf8 => write!(
                f,
                "catalog: {file} has a name that is not valid UTF-8, so a change to it will not mark the baked catalog stale"
            ),
        }
    }
}
