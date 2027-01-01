//! The Docs view: a page per component, written from what its previews carry.
//!
//! The page is the selected preview's component, as the sidebar lists it by package and title. It opens with the prose its previews carry and the props' own doc, or a built-in tag's, shows the component's first preview with its controls and source, lists the props or the tag's attributes, and then shows every other preview over its source, each mounted the first time it scrolls into view. The previews' callbacks log their calls in the workshop's one action log, which each page empties as it opens.

telar::rsx_modules!();

use std::collections::BTreeSet;
use std::rc::Rc;

use telar::preview::host::mount_preview;
use telar::preview::{Layout, PreviewContext, PreviewEntry};
use telar::{LayoutError, NestedCanvas, RwSignal, Template};
use telar_devtools::WORKBENCH_GRID;

use crate::canvas::env;
use crate::canvas::mount::failed;
use crate::canvas::states::Failure;
use crate::state::WorkshopState;

const PAGE_MARGIN: f32 = WORKBENCH_GRID * 3.0;
const PAGE_MAX_WIDTH: f32 = 960.0;
const TITLE_SIZE: f32 = 22.0;
const SECTION_SIZE: f32 = 16.0;

/// The columns the tables of a page share: a name, what it takes, and what it does over the room left.
const NAME_WIDTH: f32 = 140.0;
const TYPE_WIDTH: f32 = 200.0;
const DOC_COLUMN: f32 = 160.0;

/// The height a canvas has before what it draws is measured, and the least it is ever given.
const MIN_HEIGHT: f32 = WORKBENCH_GRID * 12.0;
/// A fullscreen preview fills whatever it is given, so it has no height of its own to measure.
const FULLSCREEN_HEIGHT: f32 = WORKBENCH_GRID * 45.0;

/// The previews of the component `package` lists under `title`, in order, the action log emptied for its page.
fn entries_of(
    state: &WorkshopState,
    package: Option<&'static str>,
    title: &'static str,
) -> Vec<PreviewEntry> {
    state.actions().clear();
    state
        .entries()
        .iter()
        .filter(|entry| entry.package == package && entry.title == title)
        .copied()
        .collect()
}

/// What `entry` is built against, its args as they were left and its calls in the workshop's log.
fn start(state: &WorkshopState, entry: &PreviewEntry) -> Result<PreviewContext, Failure> {
    let ctx = PreviewContext::for_entry_with(entry, state.args(entry))?;
    Ok(ctx.with_actions(state.actions()))
}

/// A canvas with `entry` mounted on it against `ctx`, which writes the height of what it draws into `drawn`, with what `failure` builds in place of a preview that fails.
fn canvas(
    state: &WorkshopState,
    entry: PreviewEntry,
    ctx: &PreviewContext,
    drawn: RwSignal<f32>,
    failure: Template<Failure>,
) -> Result<Rc<NestedCanvas>, LayoutError> {
    let mounted = ctx.clone();
    env::canvas_unframed(state, &entry.canvas_env(), ctx, move || {
        mount_preview(&entry, mounted, failed(failure, |_| {}), Some(drawn), None)
    })
}

/// The height of a preview that fills whatever it is given; `None` for one as tall as what it draws.
fn fixed_height(entry: &PreviewEntry) -> Option<f32> {
    (entry.layout == Layout::Fullscreen).then(|| {
        entry
            .canvas_env()
            .viewport
            .map_or(FULLSCREEN_HEIGHT, |size| size.height)
    })
}

/// A doc comment as Markdown. A name in brackets with no address, `[`Reactive`]`, is a link to an item, which the page has nowhere to lead to: it is given an empty address, so its words are drawn and its brackets are not.
fn prose(doc: &str) -> String {
    let lines: Vec<&str> = doc
        .lines()
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect();
    let mut prose = lines.join("\n");
    let items: BTreeSet<String> = prose
        .split("[`")
        .skip(1)
        .filter_map(|rest| rest.split_once("`]"))
        .filter(|(item, after)| !item.contains(['`', '\n']) && !after.starts_with(['(', '[']))
        .map(|(item, _)| format!("\n[`{item}`]: <>"))
        .collect();
    prose.push('\n');
    prose.extend(items);
    prose
}

#[cfg(test)]
#[path = "docs.test.rs"]
mod tests;
