//! The Snapshot panel: what the workspace's last `cargo telar test` found of the selected preview's snapshot, or of the focused matrix cell's, at the end of its play or at either end where it keeps both, against its golden — side by side, one over the other or swiped between, with the line diff of its draw text — and accepting a drift, which writes both goldens the way `cargo telar test --update-snapshots` does.
//!
//! A preview with a snapshot the run failed carries a badge in the sidebar, and the panel's tab counts the selected preview's.

telar::rsx_modules!();

mod pictures;
mod review;

use telar::preview::snapshot::{FileStatus, Moment, SnapshotResult, SnapshotStatus};
use telar_components::{CodeSpan, LineMark, TokenKind};

pub(crate) use review::SnapshotReview;

use self::review::Loaded;
use crate::state::{ViewMode, WorkshopState};
use crate::strings::{
    self, SNAPSHOT_DRAW_CHANGED, SNAPSHOT_FAILED, SNAPSHOT_MATCHES, SNAPSHOT_NO_GOLDEN,
    SNAPSHOT_PIXELS, SNAPSHOT_RESIZED, SNAPSHOT_WRITTEN,
};

/// The id of the canvas whose snapshots are under review: the focused matrix cell's while the Matrix view shows one of the selected preview's cells, else the selected preview's own. Tracked.
pub(crate) fn subject(state: &WorkshopState) -> Option<String> {
    let entry = state.selected()?;
    let focused = match state.view().get() {
        ViewMode::Matrix => state
            .matrix_focus()
            .get()
            .filter(|cell| cell.starts_with(entry.id)),
        ViewMode::Canvas | ViewMode::Docs => None,
    };
    Some(focused.unwrap_or_else(|| entry.id.to_string()))
}

/// What the panel shows for the snapshot under review.
#[derive(Clone, PartialEq)]
enum Shown {
    NothingSelected,
    NoReport,
    Unreadable(String),
    NotTaken,
    Found(Box<Reviewed>),
}

/// The snapshot of the canvas under review at the moment chosen, and every moment the run snapshotted it at.
#[derive(Clone, PartialEq)]
struct Reviewed {
    result: SnapshotResult,
    moments: Vec<Moment>,
}

fn shown(state: &WorkshopState) -> Shown {
    let Some(id) = subject(state) else {
        return Shown::NothingSelected;
    };
    let review = state.snapshots();
    match review.loaded() {
        Loaded::Absent => Shown::NoReport,
        Loaded::Unreadable(error) => Shown::Unreadable(error),
        Loaded::Read(_) => {
            let mut results = review.results(&id);
            let moments: Vec<Moment> = results.iter().map(|result| result.moment).collect();
            let chosen = review.moment().get();
            let at = results
                .iter()
                .position(|result| result.moment == chosen)
                .unwrap_or(results.len().saturating_sub(1));
            match results.is_empty() {
                true => Shown::NotTaken,
                false => Shown::Found(Box::new(Reviewed {
                    result: results.swap_remove(at),
                    moments,
                })),
            }
        }
    }
}

/// What the run found of the snapshot, in words.
fn found(result: &SnapshotResult) -> String {
    match result.status {
        SnapshotStatus::Matched => strings::text(SNAPSHOT_MATCHES),
        SnapshotStatus::Updated => strings::text(SNAPSHOT_WRITTEN),
        SnapshotStatus::Missing => strings::text(SNAPSHOT_NO_GOLDEN),
        SnapshotStatus::Failed => {
            strings::text_with(SNAPSHOT_FAILED, result.error.as_deref().unwrap_or_default())
        }
        SnapshotStatus::Changed => {
            let mut parts = Vec::new();
            if let Some(png) = result
                .png
                .as_ref()
                .filter(|png| png.status == FileStatus::Changed)
            {
                parts.push(match png.golden_size {
                    Some(golden) if golden != png.size => strings::text_with_values(
                        SNAPSHOT_RESIZED,
                        &[
                            ("size", &format!("{}×{}", png.size[0], png.size[1])),
                            ("golden", &format!("{}×{}", golden[0], golden[1])),
                        ],
                    ),
                    _ => strings::text_with_values(
                        SNAPSHOT_PIXELS,
                        &[
                            ("count", &png.differing_pixels.to_string()),
                            ("delta", &png.max_channel_delta.to_string()),
                        ],
                    ),
                });
            }
            if result
                .draw
                .as_ref()
                .is_some_and(|draw| draw.status == FileStatus::Changed)
            {
                parts.push(strings::text(SNAPSHOT_DRAW_CHANGED));
            }
            parts.join(" · ")
        }
    }
}

/// The line diff of the draw text against its golden, where the run wrote one.
fn draw_diff(result: &SnapshotResult) -> Option<ShownDiff> {
    let path = result.draw.as_ref()?.diff.as_deref()?;
    Some(shown_diff(&std::fs::read_to_string(path).ok()?))
}

/// A unified diff as the code view shows it.
#[derive(Clone)]
struct ShownDiff {
    pub code: String,
    pub spans: Vec<CodeSpan>,
    pub line_marks: Vec<(u32, LineMark)>,
}

/// A unified diff with each body line's leading sign taken off and said by the line's mark instead, removed or added, and each hunk header as a comment.
fn shown_diff(diff: &str) -> ShownDiff {
    let mut shown = ShownDiff {
        code: String::with_capacity(diff.len()),
        spans: Vec::new(),
        line_marks: Vec::new(),
    };
    for (index, line) in diff.split_inclusive('\n').enumerate() {
        let number = index as u32 + 1;
        let (body, mark) = match line.as_bytes() {
            [b'-', b'-', b'-', ..] | [b'+', b'+', b'+', ..] => (line, None),
            [b'@', b'@', ..] => {
                let start = shown.code.len();
                let end = start + line.trim_end_matches('\n').len();
                shown
                    .spans
                    .push(CodeSpan::new(start..end, TokenKind::Comment));
                (line, None)
            }
            [b'-', ..] => (&line[1..], Some(LineMark::Removed)),
            [b'+', ..] => (&line[1..], Some(LineMark::Added)),
            [b' ', ..] => (&line[1..], None),
            _ => (line, None),
        };
        if let Some(mark) = mark {
            shown.line_marks.push((number, mark));
        }
        shown.code.push_str(body);
    }
    shown
}

#[cfg(test)]
#[path = "snapshot.test.rs"]
mod tests;
