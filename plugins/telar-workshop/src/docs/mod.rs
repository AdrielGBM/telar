//! The Docs view: a page per component, written from what its previews carry.
//!
//! The page is the selected preview's component, as the sidebar lists it by package and title. It opens with the prose its previews carry and the props' own doc, or a built-in tag's, shows the component's first preview with its controls and source, lists the props or the tag's attributes, and then shows every other preview over its source, each mounted the first time it scrolls into view. The previews' callbacks log their calls in the workshop's one action log, which each page empties as it opens.

telar::rsx_modules!();

mod frame;

use std::collections::BTreeSet;

use telar::preview::PreviewEntry;
use telar::{
    AlignItems, Container, JustifyContent, LayoutError, LayoutItem, Region, Role, Text, box_item,
    children,
};
use telar_devtools::{WORKBENCH_GRID, workbench_fill, workbench_muted};

use crate::panels::arg_table::{ArgTableProps, arg_table};
use crate::state::WorkshopState;
use crate::strings::{self, NO_PREVIEWS};

const PAGE_MARGIN: f32 = WORKBENCH_GRID * 3.0;
const PAGE_MAX_WIDTH: f32 = 960.0;
const TITLE_SIZE: f32 = 22.0;
const SECTION_SIZE: f32 = 16.0;

/// The columns the tables of a page share: a name, what it takes, and what it does over the room left.
const NAME_WIDTH: f32 = 140.0;
const TYPE_WIDTH: f32 = 200.0;
const DOC_COLUMN: f32 = 160.0;

/// What fills the canvas area while the workshop shows docs.
pub(crate) fn docs(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    if state.entries().is_empty() {
        return message(NO_PREVIEWS);
    }
    let selected = state.clone();
    let building = state.clone();
    let docs = Region::when(
        workbench_fill(),
        move || {
            selected
                .selected()
                .map(|entry| (entry.package, entry.title))
        },
        move |(package, title)| page(&building, package, title),
    )?;
    Ok(box_item(docs))
}

/// The page of the component `package` lists under `title`, which empties the action log as it opens.
fn page(
    state: &WorkshopState,
    package: Option<&'static str>,
    title: &'static str,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let entries: Vec<PreviewEntry> = state
        .entries()
        .iter()
        .filter(|entry| entry.package == package && entry.title == title)
        .copied()
        .collect();
    if entries.is_empty() {
        return message(NO_PREVIEWS);
    }
    state.actions().clear();
    page::page(
        page::PageProps::props()
            .state(state.clone())
            .title(title)
            .entries(entries)
            .build(),
    )
}

#[telar::component]
fn preview_controls(
    state: WorkshopState,
    entry: PreviewEntry,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    arg_table(ArgTableProps::props().args(state.args(&entry)).build())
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

fn message(key: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let message = Text::declaring(
        move || strings::text(key),
        telar::LayoutStyle::new(),
        workbench_muted,
    )?;
    let centered = Container::new(
        workbench_fill()
            .align(AlignItems::CENTER)
            .justify(JustifyContent::CENTER),
        children![message],
    )?
    .role(Role::Status);
    Ok(box_item(centered))
}

#[cfg(test)]
#[path = "docs.test.rs"]
mod tests;
