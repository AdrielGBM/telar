//! Shared `@class` and component-tag occurrence finders, powering document-highlight, references and rename; the names that hold a value are resolved in [`super::handles`]. Style classes are file-scoped, so a single source scan is complete. `[logic]`, `[play]` and the `[previews]` prose are skipped for `@class` (a `@` there is Rust or prose, not a class). Returned ranges cover the name (after any sigil), so a rename replaces the name and leaves the sigil.

use lsp_types::Range;
use telar_parser::{ControlFlowKeyword, match_arm_lines};
use telar_transpiler::is_builtin_tag;

use crate::position::{Section, find_section_at};
use crate::text::{leading_token, name_range, utf16_to_byte};

/// The class name under the cursor, if it sits on a `@name` token (on the `@` or anywhere in `name`).
pub fn class_at(source: &str, line: u32, character: u32) -> Option<String> {
    if find_section_at(source, line).is_verbatim() {
        return None;
    }
    let line_text = source.lines().nth(line as usize)?;
    let cursor = utf16_to_byte(line_text, character);
    for (name_start, name) in scan_class_tokens(line_text) {
        // Inclusive of the trailing edge so the cursor just past the name still counts.
        if cursor >= name_start - 1 && cursor <= name_start + name.len() {
            return Some(name.to_string());
        }
    }
    None
}

/// Every `@name` occurrence's name-range across the document (skipping `[logic]`, `[play]` and prose).
pub fn class_occurrences(source: &str, name: &str) -> Vec<Range> {
    let mut out = Vec::new();
    for (line_idx, line_text) in source.lines().enumerate() {
        if find_section_at(source, line_idx as u32).is_verbatim() {
            continue;
        }
        for (name_start, token) in scan_class_tokens(line_text) {
            if token == name {
                out.push(name_range(
                    line_idx as u32,
                    line_text,
                    name_start,
                    token.len(),
                ));
            }
        }
    }
    out
}

/// The name-range of the specific `@name` token under the cursor (for `prepareRename`).
pub fn occurrence_at(source: &str, line: u32, character: u32) -> Option<Range> {
    let line_text = source.lines().nth(line as usize)?;
    let cursor = utf16_to_byte(line_text, character);
    for (name_start, name) in scan_class_tokens(line_text) {
        if cursor >= name_start - 1 && cursor <= name_start + name.len() {
            return Some(name_range(line, line_text, name_start, name.len()));
        }
    }
    None
}

/// The component tag under the cursor and its byte start: the leading token of a `[view]`/`[preview]` line, when it is a plain identifier that is neither a built-in tag nor a control-flow keyword, on a line that is no `match` arm's pattern (i.e. a reference to another `.rsx`). `None` for built-ins, keywords and attribute positions.
fn component_token(source: &str, line: u32, character: u32) -> Option<(usize, &str)> {
    if !matches!(
        find_section_at(source, line),
        Section::View | Section::Preview
    ) || match_arm_lines(source).get(line as usize) == Some(&true)
    {
        return None;
    }
    let line_text = source.lines().nth(line as usize)?;
    let (lead, token) = leading_token(line_text)?;
    let cursor = utf16_to_byte(line_text, character);
    if cursor < lead || cursor > lead + token.len() {
        return None;
    }
    if !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || ControlFlowKeyword::of(token).is_some()
        || is_builtin_tag(token)
    {
        return None;
    }
    Some((lead, token))
}

/// The component tag under the cursor, if it is on one.
pub fn component_at(source: &str, line: u32, character: u32) -> Option<String> {
    component_token(source, line, character).map(|(_, token)| token.to_string())
}

/// The name-range of the component tag under the cursor, for `prepareRename`.
pub fn component_at_range(source: &str, line: u32, character: u32) -> Option<Range> {
    let line_text = source.lines().nth(line as usize)?;
    let (lead, token) = component_token(source, line, character)?;
    Some(name_range(line, line_text, lead, token.len()))
}

/// Each `@ident` token in a line: the byte offset of `ident` (past the `@`) and its text. Class names match the parser's permissive set: alphanumerics, `_` and `-`.
fn scan_class_tokens(line: &str) -> Vec<(usize, &str)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'-')
            {
                j += 1;
            }
            if j > start {
                out.push((start, &line[start..j]));
            }
            i = j.max(start);
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
#[path = "occurrences.test.rs"]
mod tests;
