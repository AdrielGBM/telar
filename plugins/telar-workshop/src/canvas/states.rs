//! What a canvas says of a preview it could not show, and where that preview is written.

use telar::backend::{BuildError, SourceExcerpt, SourceSpot};
use telar::preview::PreviewEntry;
use telar::{BuildFailure, UnknownMode, open_source};

use crate::strings::{BUILD_FAILED, PANICKED};

/// How many lines either side of where the preview is written its card shows.
const EXCERPT_AROUND: usize = 2;

/// Why a canvas shows a card in place of its preview.
#[derive(Clone, Debug)]
pub(crate) enum Failure {
    /// Building it failed, or the canvas could not be set up for it, such as for a preview asking for a mode the application has not registered.
    Failed(String),
    Panicked(String),
}

impl From<BuildFailure> for Failure {
    fn from(failure: BuildFailure) -> Self {
        match failure {
            BuildFailure::Failed(error) => Self::Failed(error.to_string()),
            BuildFailure::Panicked(message) => Self::Panicked(message),
        }
    }
}

impl From<UnknownMode> for Failure {
    fn from(error: UnknownMode) -> Self {
        Self::Failed(error.to_string())
    }
}

impl Failure {
    /// The [`crate::strings`] key of the card's title.
    pub(super) fn heading(&self) -> &'static str {
        match self {
            Self::Failed(_) => BUILD_FAILED,
            Self::Panicked(_) => PANICKED,
        }
    }

    pub(super) fn detail(&self) -> String {
        match self {
            Self::Failed(detail) | Self::Panicked(detail) => detail.clone(),
        }
    }

    pub(super) fn is_panic(&self) -> bool {
        matches!(self, Self::Panicked(_))
    }

    /// The failure as one error, placed where `entry` is written.
    pub(super) fn error(&self, entry: &PreviewEntry) -> BuildError {
        BuildError {
            message: self.detail(),
            at: spot(entry),
            excerpt: excerpt(entry),
            notes: Vec::new(),
        }
    }
}

/// Where the preview is written, when its file is known.
fn spot(entry: &PreviewEntry) -> Option<SourceSpot> {
    (!entry.file.is_empty()).then(|| SourceSpot {
        file: entry.file.to_owned(),
        line: entry.line,
        columns: None,
    })
}

/// The lines around where the preview is written, as its file reads now.
fn excerpt(entry: &PreviewEntry) -> Option<SourceExcerpt> {
    let line = usize::try_from(entry.line).ok().filter(|line| *line > 0)?;
    let text = std::fs::read_to_string(entry.file).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let first = line.saturating_sub(EXCERPT_AROUND).max(1);
    let last = (line + EXCERPT_AROUND).min(lines.len());
    (first <= last).then(|| SourceExcerpt {
        first_line: first as u32,
        lines: lines[first - 1..last]
            .iter()
            .map(|line| line.to_string())
            .collect(),
    })
}

/// Opens where a preview is written in the editor the person works in, through the tool running the workshop.
pub(crate) fn open_in_editor(file: &str, line: u32) -> bool {
    open_source(&SourceSpot {
        file: file.to_owned(),
        line,
        columns: None,
    })
}
