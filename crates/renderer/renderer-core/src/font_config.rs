//! The fonts a renderer is built with: the faces it loads, and the families to prefer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::FontStyle;

/// Shared font configuration for both software and hardware renderers. Lets callers supply their own faces, a system fonts directory, and preferred sans-serif families without duplicating these fields across renderer-specific config structs.
#[derive(Clone, Default)]
pub struct FontConfig {
    /// The faces the application ships, loaded beside whatever the system provides.
    pub faces: Vec<FontAsset>,
    /// A directory to load system fonts from in place of the platform's own scan; `None` keeps the platform default.
    pub system_fonts_dir: Option<PathBuf>,
    /// Family names to try, in priority order, for the generic sans-serif family.
    pub sans_serif_family_candidates: Vec<String>,
}

/// What a shaper's font database was loaded from and the family each generic name resolves to in it, as plain data: what a second copy of the shaper, the one a hot-reloaded library links, loads to set text in the very faces the first draws in.
#[derive(Clone, Debug, PartialEq)]
pub struct FontSources {
    /// Whether the platform's own font directories were scanned.
    pub system_fonts: bool,
    /// The directories faces were loaded from.
    pub dirs: Vec<PathBuf>,
    /// The faces loaded from outside those directories.
    pub faces: Vec<FontAsset>,
    /// The sans-serif family names the database was configured to prefer, in priority order.
    pub sans_serif_family_candidates: Vec<String>,
    /// The family each generic name resolved to.
    pub generic_families: GenericFamilies,
}

/// The family each generic name resolves to. Two databases loaded from the same faces can disagree on it, depending on what read the platform's font configuration and in which order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenericFamilies {
    /// The family the generic `serif` resolves to.
    pub serif: String,
    /// The family the generic `sans-serif` resolves to.
    pub sans_serif: String,
    /// The family the generic `monospace` resolves to.
    pub monospace: String,
    /// The family the generic `cursive` resolves to.
    pub cursive: String,
    /// The family the generic `fantasy` resolves to.
    pub fantasy: String,
}

/// A face an application ships: where its bytes come from, and what it answers to.
///
/// The same concept on every target. A glyph shaper loads the bytes, a document hands them to the browser as an `@font-face`, and a terminal ignores the whole thing because a cell has no typeface to choose.
#[derive(Clone, Debug, PartialEq)]
pub struct FontAsset {
    /// Where the face's bytes come from.
    pub source: FontSource,
    /// The family text asks for this face by. `None` keeps the family the file declares; `Some` makes this name authoritative, as `font-family` in an `@font-face` is.
    pub family: Option<Arc<str>>,
    /// The weights the face covers. `None` for those its file has: every one along the `wght` axis of a variable file, the one it gives itself for any other. `Some` makes these the only ones it is drawn at, as `font-weight` in an `@font-face` does.
    pub weight: Option<FontWeight>,
    /// The slant the face is drawn with: upright, italic or oblique.
    pub style: FontStyle,
    /// The variation axes the face offers, as declared. Carried so a style can later animate them; nothing reads them to pick a face.
    pub axes: Vec<FontAxis>,
}

impl FontAsset {
    fn new(source: FontSource) -> Self {
        Self {
            source,
            family: None,
            weight: None,
            style: FontStyle::Normal,
            axes: Vec::new(),
        }
    }

    /// A face compiled into the binary, as `include_bytes!` gives it.
    pub fn embedded(bytes: &'static [u8]) -> Self {
        Self::new(FontSource::Static(bytes))
    }

    /// A face whose bytes arrived at run time.
    pub fn bytes(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::new(FontSource::Shared(bytes.into()))
    }

    /// A face read from disk when it is loaded. A relative path is resolved against the directory the executable is in, which is where a packaged application keeps the files it ships beside itself.
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::new(FontSource::File(path.into()))
    }

    /// Names the family text asks for this face by; see [`family`](Self::family).
    pub fn named(mut self, family: impl Into<Arc<str>>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// Sets the weights the face covers in place of those its file has; see [`weight`](Self::weight).
    pub fn with_weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight);
        self
    }

    /// Sets the slant the face is drawn with.
    pub fn with_style(mut self, style: FontStyle) -> Self {
        self.style = style;
        self
    }

    /// Adds a variation axis the face offers; see [`axes`](Self::axes).
    pub fn with_axis(mut self, axis: FontAxis) -> Self {
        self.axes.push(axis);
        self
    }
}

/// Where a face's bytes come from.
#[derive(Clone, Debug)]
pub enum FontSource {
    /// Bytes compiled into the binary.
    Static(&'static [u8]),
    /// Bytes held in shared memory, which arrived at run time.
    Shared(Arc<[u8]>),
    /// A file read when the face is loaded; a relative path is resolved by [`resolved_path`](FontSource::resolved_path).
    File(PathBuf),
}

impl FontSource {
    /// The path this source reads, resolved: absolute as given, relative against `executable_dir`.
    pub fn resolved_path(&self, executable_dir: Option<&Path>) -> Option<PathBuf> {
        let FontSource::File(path) = self else {
            return None;
        };
        match (path.is_relative(), executable_dir) {
            (true, Some(dir)) => Some(dir.join(path)),
            _ => Some(path.clone()),
        }
    }
}

// By identity first: a face is megabytes, and the common comparison is a configuration against the one it was cloned from.
impl PartialEq for FontSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Static(a), Self::Static(b)) => std::ptr::eq(*a, *b) || a == b,
            (Self::Shared(a), Self::Shared(b)) => Arc::ptr_eq(a, b) || a == b,
            (Self::File(a), Self::File(b)) => a == b,
            _ => false,
        }
    }
}

/// The weights a face covers: one for a static face, a range for a variable one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontWeight {
    min: u16,
    max: u16,
}

/// A weight range outside `1..=1000` or running from high to low.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the weight must be between 1 and 1000, low to high; it is {min}..{max}")]
pub struct WeightRangeError {
    /// The lower bound that was given.
    pub min: u16,
    /// The upper bound that was given.
    pub max: u16,
}

impl FontWeight {
    const VALID: std::ops::RangeInclusive<u16> = 1..=1000;

    /// A face of exactly one weight, from 1 to 1000.
    pub fn fixed(weight: u16) -> Result<Self, WeightRangeError> {
        Self::range(weight, weight)
    }

    /// A face covering the weights from `min` to `max`, each in 1 to 1000 and `min` no higher than `max`.
    pub fn range(min: u16, max: u16) -> Result<Self, WeightRangeError> {
        if Self::VALID.contains(&min) && Self::VALID.contains(&max) && min <= max {
            Ok(Self { min, max })
        } else {
            Err(WeightRangeError { min, max })
        }
    }

    /// The lowest weight covered.
    pub const fn min(self) -> u16 {
        self.min
    }

    /// The highest weight covered.
    pub const fn max(self) -> u16 {
        self.max
    }

    /// The weights as `font-weight` in an `@font-face` spells them: `700`, or `100 900` for a range.
    pub fn to_css(self) -> String {
        match self.min == self.max {
            true => self.min.to_string(),
            false => format!("{} {}", self.min, self.max),
        }
    }

    /// The weights `css` spells, as [`to_css`](Self::to_css) writes them; `None` for anything else.
    pub fn from_css(css: &str) -> Option<Self> {
        let mut bounds = css.split_ascii_whitespace().map(str::parse);
        let min = bounds.next()?.ok()?;
        let max = bounds.next().unwrap_or(Ok(min)).ok()?;
        match bounds.next() {
            Some(_) => None,
            None => Self::range(min, max).ok(),
        }
    }
}

/// One variation axis a face offers: its four-letter tag and the range it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontAxis {
    /// The four-letter axis tag, such as `*b"wght"`.
    pub tag: [u8; 4],
    /// The lowest value on the axis.
    pub min: f32,
    /// The highest value on the axis.
    pub max: f32,
}

impl FontAxis {
    /// An axis with `tag` running from `min` to `max`.
    pub const fn new(tag: [u8; 4], min: f32, max: f32) -> Self {
        Self { tag, min, max }
    }
}

/// The font database a copy of the shaper defers to when another copy draws the text it lays out: the host's, for a hot-reloaded or embedded library that links a shaper of its own.
///
/// Two copies of the shaper cannot share one database, so the library keeps a copy of the host's, loaded from what it was loaded from. Every face it adds goes through here rather than into its copy alone, where the host, which draws the frames, would never see it: the host loads it, and the library loads what the host then holds. Each method answers with what the host holds after it, or `None` when the host could not answer, which leaves both as they were.
pub trait FontHost: Send + Sync {
    /// Adds the faces `config` names, as installing a shaper configured with it does.
    fn install(&self, config: FontConfig) -> Option<FontSources>;

    /// Adds faces that arrived while the app runs, keeping the family the default face is routed to.
    fn add_faces(&self, faces: Vec<FontAsset>) -> Option<FontSources>;

    /// Makes `faces` the only faces text sets in, routing the default face to the first of `families` that resolves.
    fn install_only(
        &self,
        faces: Vec<FontAsset>,
        families: Vec<String>,
    ) -> Option<Result<FontSources, ExclusiveFontsError>>;
}

/// Why a shaper could not make the faces it was given the only ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExclusiveFontsError {
    /// It was given no face, or none it could read.
    NoFaces,
    /// The process already loaded a face it was not given.
    OtherFacesLoaded,
}

impl std::fmt::Display for ExclusiveFontsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoFaces => "no font face to set text in: declare one",
            Self::OtherFacesLoaded => {
                "this process already loaded fonts beyond the declared ones, so text would not set in those alone"
            }
        })
    }
}

impl std::error::Error for ExclusiveFontsError {}

#[cfg(test)]
#[path = "font_config.test.rs"]
mod tests;
