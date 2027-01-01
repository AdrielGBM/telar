[logic]
use telar::preview::PreviewEntry;
use telar::preview::host::title_path;
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};
use telar_markdown::{MarkdownProps, markdown};

use super::attributes_table::{AttributesTableProps, attributes_table};
use super::preview_frame::{PreviewFrameProps, preview_frame};
use super::preview_section::{PreviewSectionProps, preview_section};
use super::preview_source::{PreviewSourceProps, preview_source};
use super::props_table::{PropsTableProps, props_table};
use super::{PAGE_MARGIN, PAGE_MAX_WIDTH, SECTION_SIZE, TITLE_SIZE, prose};
use crate::panels::arg_table::{ArgTableProps, arg_table};
use crate::state::WorkshopState;
use crate::strings::{self, ATTRIBUTES, PREVIEWS, PROPS, VIEW_DOCS};

/// The page of one component: its name over the group it is listed under, the prose its previews carry and the props' own doc or the built-in tag's, its first preview with the controls of its args and its source, the props or the attributes, and every other preview.
pub struct Props {
    pub state: WorkshopState,
    pub title: &'static str,
    /// The previews listed under the title, in order, of which there is at least one.
    pub entries: Vec<PreviewEntry>,
}

fn heading(title: &'static str) -> (String, &'static str) {
    let mut path: Vec<&str> = title_path(title).collect();
    let name = path.pop().unwrap_or(title);
    (path.join(" / "), name)
}

let state = props.state;
let primary = props.entries[0];
let others = props.entries[1..].to_vec();
let schema = props
    .entries
    .iter()
    .find_map(|entry| entry.props)
    .map(|props| props());
let builtin = props.entries.iter().find_map(|entry| entry.builtin);
let (group, name) = heading(props.title);
let docs = props
    .entries
    .iter()
    .map(|entry| entry.docs)
    .find(|docs| !docs.is_empty());
let written: Vec<String> = docs
    .into_iter()
    .chain(schema.map(|schema| schema.doc))
    .chain(builtin.map(|tag| tag.doc))
    .map(prose)
    .collect();

[view]
scroll grow:1 min_width:0 min_height:0 a11y_label:(strings::text(VIEW_DOCS))
    col gap:(WORKBENCH_GRID * 2.0) pad:PAGE_MARGIN max_width:PAGE_MAX_WIDTH
        col gap:(WORKBENCH_GRID * 2.0) selectable
            if !group.is_empty()
                text "{group}" color:(use_workbench_tokens().text_muted)
            col role:h1
                text "{name}" font_size:TITLE_SIZE font_weight:semibold
            for doc in written
                markdown source:doc
        preview_frame state:state entry:primary
        arg_table args:(state.args(&primary))
        if !primary.source.trim().is_empty()
            preview_source entry:primary
        if let Some(schema) = schema.filter(|schema| !schema.fields.is_empty())
            col pad_top:WORKBENCH_GRID role:h2 selectable
                text "{strings::text(PROPS)}" font_size:SECTION_SIZE font_weight:semibold
            props_table schema:schema
        if let Some(tag) = builtin.filter(|tag| !tag.attributes.is_empty())
            col pad_top:WORKBENCH_GRID role:h2 selectable
                text "{strings::text(ATTRIBUTES)}" font_size:SECTION_SIZE font_weight:semibold
            attributes_table tag:tag
        if !others.is_empty()
            col pad_top:WORKBENCH_GRID role:h2 selectable
                text "{strings::text(PREVIEWS)}" font_size:SECTION_SIZE font_weight:semibold
            for entry in others
                preview_section state:state entry:entry
