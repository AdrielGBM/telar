//! The names of a `.rsx` that hold a value, as [`telar_transpiler::handles`] resolves them, asked and answered in the editor's own positions.

use lsp_types::Range;
use telar_transpiler::handles::{self, Binding, Occurrence};

use crate::text::{name_range, utf16_to_byte};

/// The binding named at the cursor.
pub fn binding_at(source: &str, line: u32, character: u32) -> Option<Binding> {
    occurrence_at(source, line, character).map(|occurrence| occurrence.binding)
}

/// Every place `binding` is named, as the range of its name, past any `$` or `props.`.
pub fn binding_ranges(source: &str, binding: &Binding) -> Vec<Range> {
    let lines: Vec<&str> = source.lines().collect();
    handles::occurrences_of(source, binding)
        .iter()
        .map(|occurrence| range_of(lines[occurrence.line as usize], occurrence))
        .collect()
}

/// The range of the name at the cursor, for `prepareRename`.
pub fn name_range_at(source: &str, line: u32, character: u32) -> Option<Range> {
    let occurrence = occurrence_at(source, line, character)?;
    Some(range_of(source.lines().nth(line as usize)?, &occurrence))
}

fn occurrence_at(source: &str, line: u32, character: u32) -> Option<Occurrence> {
    let text = source.lines().nth(line as usize)?;
    handles::occurrence_at(source, line, utf16_to_byte(text, character))
}

fn range_of(line_text: &str, occurrence: &Occurrence) -> Range {
    let name = occurrence.name();
    name_range(occurrence.line, line_text, name.start, name.len())
}

#[cfg(test)]
#[path = "handles.test.rs"]
mod tests;
