//! What the canvas shows in place of a preview: that there are none, or the card for one that failed.

use telar::preview::PreviewEntry;
use telar::{
    BuildFailure, LayoutError, LayoutItem, UnknownMode, Uri, UriError, UriSchemes, open_uri,
};

use super::no_previews::{NoPreviewsProps, no_previews};
use crate::state::WorkshopState;
use crate::strings::{self, BUILD_FAILED, PANICKED, REMOUNT};
use telar::{BuildError, Children, Reactive, SourceExcerpt, SourceSpot, Tone, Variant};
use telar_components::{ButtonProps, button};
use telar_devtools::{FailurePanelProps, failure_panel};

/// How wide a failed preview's panel may get.
const PANEL_MAX_WIDTH: f32 = 560.0;
/// How many lines either side of where the preview is written its panel shows.
const EXCERPT_AROUND: usize = 2;

pub(crate) fn empty() -> Result<Box<dyn LayoutItem>, LayoutError> {
    no_previews(NoPreviewsProps::props().build())
}

/// The card a preview's canvas shows when building it failed, in the workbench theme rather than the application's.
pub(crate) fn failure(
    state: &WorkshopState,
    entry: &PreviewEntry,
    failure: BuildFailure,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (heading, detail, panicked) = match failure {
        BuildFailure::Failed(err) => (BUILD_FAILED, err.to_string(), false),
        BuildFailure::Panicked(message) => (PANICKED, message, true),
    };
    card(state, entry, heading, detail, panicked)
}

/// The card a preview's canvas shows when the canvas could not be set up for it, such as for a preview asking for a mode the application has not registered.
pub(crate) fn unready(
    state: &WorkshopState,
    entry: &PreviewEntry,
    error: UnknownMode,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    card(state, entry, BUILD_FAILED, error.to_string(), false)
}

/// The panel a failed preview's canvas shows: what failed, as one error placed where the preview is written with the lines around it, and after a panic a way to mount it afresh.
fn card(
    state: &WorkshopState,
    entry: &PreviewEntry,
    heading: &'static str,
    detail: String,
    panicked: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let error = BuildError {
        message: detail.clone(),
        at: spot(entry),
        excerpt: excerpt(entry),
        notes: Vec::new(),
    };
    let state = state.clone();
    let props = FailurePanelProps::props()
        .title(Reactive::of(move || strings::text(heading)))
        .errors(vec![error])
        .text(detail)
        .on_open(|spot: SourceSpot| {
            open_in_editor(&spot.file, spot.line);
        });
    let props = match panicked {
        true => props.actions(Children::one(move || {
            let state = state.clone();
            button(
                ButtonProps::props()
                    .label(strings::reactive(REMOUNT))
                    .variant(Variant::Ghost)
                    .tone(Tone::Ink)
                    .on_press(move || state.remount())
                    .build(),
            )
        })),
        false => props,
    };
    let panel = failure_panel(props.build())?;
    telar::place_item(panel.layout_node(), |style| {
        style.max_width(PANEL_MAX_WIDTH)
    });
    Ok(panel)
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

const EDITOR_SCHEME: &str = "vscode";

/// The schemes the workshop opens [`editor_uri`]s under: the editor's own on top of the defaults. Stated where the workshop opens one rather than by the app it shows, since only the workshop builds an editor URI.
fn editor_schemes() -> UriSchemes {
    UriSchemes::default()
        .allowing(EDITOR_SCHEME)
        .expect("the editor's scheme is one an app may allow")
}

/// The URI that opens `file` at `line` in the editor the system hands it to, the path percent-encoded and with forward slashes on every platform.
pub(crate) fn editor_uri(file: &str, line: u32) -> Result<Uri, UriError> {
    let path = file.replace('\\', "/");
    let mut encoded = String::with_capacity(path.len());
    for byte in path.trim_start_matches('/').bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    let uri = match line {
        0 => format!("{EDITOR_SCHEME}://file/{encoded}"),
        line => format!("{EDITOR_SCHEME}://file/{encoded}:{line}"),
    };
    Uri::parse(&uri)
}

pub(crate) fn open_in_editor(file: &str, line: u32) -> bool {
    editor_uri(file, line).is_ok_and(|uri| open_uri(&uri, &editor_schemes()))
}
