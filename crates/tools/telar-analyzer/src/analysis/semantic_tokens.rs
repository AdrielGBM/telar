//! `textDocument/semanticTokens/full`: parse-aware highlighting that TextMate (regex) can't do — it distinguishes **component** tags from **built-in** tags, marks `@class` references, `$signal` reads and the option keys and `args(…)` names of a preview header, so the semantics of the `.rsx` read at a glance. Coexists with the TextMate grammar (which stays the fallback for everything else).

use lsp_types::{SemanticToken, SemanticTokenType};
use telar_transpiler::{is_builtin_tag, is_control_flow_keyword};

use crate::analysis::preview_header::{self, TokenKind};
use crate::position::{Section, find_section_at};
use crate::text::{byte_to_utf16, leading_token};

/// The legend, in index order. The `token_type` field of each emitted token indexes into this.
pub fn token_types() -> Vec<SemanticTokenType> {
    vec![
        SemanticTokenType::KEYWORD,  // 0 — built-in tag (col, text, box, …)
        SemanticTokenType::FUNCTION, // 1 — component tag (another .rsx)
        SemanticTokenType::CLASS,    // 2 — @class (def or ref)
        SemanticTokenType::VARIABLE, // 3 — a signal, read as `$name` or handed on bare, or a name `args(…)` declares
        SemanticTokenType::PROPERTY, // 4 — a preview header's option key or matrix axis
    ]
}

const TAG_BUILTIN: u32 = 0;
const TAG_COMPONENT: u32 = 1;
const CLASS: u32 = 2;
const SIGNAL: u32 = 3;
const OPTION: u32 = 4;

/// The document's tokens, delta-encoded as the LSP wants them.
pub fn semantic_tokens(source: &str) -> Vec<SemanticToken> {
    let raw = raw_tokens(source);
    // LSP wants position-sorted, delta-encoded 5-tuples.
    let mut out = Vec::with_capacity(raw.len());
    let (mut prev_line, mut prev_start) = (0u32, 0u32);
    for &(line, start, len, ty) in &raw {
        let delta_line = line - prev_line;
        let delta_start = if delta_line == 0 {
            start - prev_start
        } else {
            start
        };
        out.push(SemanticToken {
            delta_line,
            delta_start,
            length: len,
            token_type: ty,
            token_modifiers_bitset: 0,
        });
        prev_line = line;
        prev_start = start;
    }
    out
}

/// `(line, start_utf16, len_utf16, token_type)` for every classified token, sorted by position.
fn raw_tokens(source: &str) -> Vec<(u32, u32, u32, u32)> {
    let mut raw = Vec::new();
    let signals = super::occurrences::declared_signals(source);
    for (i, line) in source.lines().enumerate() {
        let li = i as u32;
        match find_section_at(source, li) {
            // `find_section_at` reports `[preview]` bodies as `View`, so they're covered here too.
            Section::View => view_tokens(line, li, &signals, &mut raw),
            Section::Style => style_tokens(line, li, &mut raw),
            Section::Preview | Section::Previews => header_tokens(line, li, &mut raw),
            _ => {}
        }
    }
    raw.sort_by_key(|t| (t.0, t.1));
    raw
}

fn view_tokens(line: &str, li: u32, signals: &[String], raw: &mut Vec<(u32, u32, u32, u32)>) {
    // The element tag is the first token, on a line that opens an element rather than continuing the attributes of the one above.
    if !telar_parser::continues_element(line.trim_start())
        && let Some((lead, tag)) = leading_token(line)
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !is_control_flow_keyword(tag)
    {
        let ty = if is_builtin_tag(tag) {
            TAG_BUILTIN
        } else {
            TAG_COMPONENT
        };
        push(raw, li, line, lead, tag.len(), ty);
    }
    for (start, len) in sigil_tokens(line, b'@') {
        push(raw, li, line, start, len, CLASS);
    }
    for (start, len) in sigil_tokens(line, b'$') {
        push(raw, li, line, start, len, SIGNAL);
    }
    for (start, len) in super::occurrences::bare_handles(line, signals) {
        push(raw, li, line, start, len, SIGNAL);
    }
}

fn header_tokens(line: &str, li: u32, raw: &mut Vec<(u32, u32, u32, u32)>) {
    for token in preview_header::header_tokens(line) {
        let ty = match token.kind {
            TokenKind::ArgName => SIGNAL,
            TokenKind::OptionKey | TokenKind::MatrixAxis => OPTION,
        };
        push(raw, li, line, token.start, token.len, ty);
    }
}

fn style_tokens(line: &str, li: u32, raw: &mut Vec<(u32, u32, u32, u32)>) {
    for (start, len) in sigil_tokens(line, b'@') {
        push(raw, li, line, start, len, CLASS);
    }
}

/// Byte spans of `<sigil><ident>` tokens in `line` (the span includes the sigil). `@` names allow `-`.
fn sigil_tokens(line: &str, sigil: u8) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == sigil {
            let mut j = i + 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric()
                    || bytes[j] == b'_'
                    || (sigil == b'@' && bytes[j] == b'-'))
            {
                j += 1;
            }
            if j > i + 1 {
                out.push((i, j - i));
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// Pushes a token, converting the `[byte_start, byte_start+byte_len)` span to UTF-16 columns.
fn push(
    raw: &mut Vec<(u32, u32, u32, u32)>,
    line_idx: u32,
    line: &str,
    byte_start: usize,
    byte_len: usize,
    ty: u32,
) {
    let start = byte_to_utf16(line, byte_start);
    let end = byte_to_utf16(line, byte_start + byte_len);
    raw.push((line_idx, start, end - start, ty));
}

#[cfg(test)]
#[path = "semantic_tokens.test.rs"]
mod tests;
