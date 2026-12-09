//! `textDocument/semanticTokens/full`: parse-aware highlighting that TextMate (regex) can't do — it distinguishes **component** tags from **built-in** tags, marks `@class` references, reactive values (a `$x` read, and a handle named bare where it is handed on) and the option keys and arg names of a preview header, so the semantics of the `.rsx` read at a glance. Coexists with the TextMate grammar (which stays the fallback for everything else).

use lsp_types::{SemanticToken, SemanticTokenModifier, SemanticTokenType};
use serde_json::Value;
use telar_parser::{ControlFlowKeyword, Section, line_sections, match_arm_lines};
use telar_transpiler::is_builtin_tag;

use crate::analysis::handles::{self, Holds, Spelling};
use crate::analysis::preview_header::{self, TokenKind};
use crate::text::{byte_to_utf16, leading_token};

/// A token type of the legend, in legend order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenType {
    /// A built-in tag (`col`, `text`, `box`, …).
    Keyword,
    /// A component tag: another `.rsx`.
    Function,
    /// A `@class`, defined or referenced.
    Class,
    /// A name of the markup or of a preview header that stands for a value.
    Variable,
    /// A preview header's option key or matrix axis.
    Property,
}

impl TokenType {
    const ALL: [Self; 5] = [
        Self::Keyword,
        Self::Function,
        Self::Class,
        Self::Variable,
        Self::Property,
    ];

    fn legend(self) -> SemanticTokenType {
        match self {
            Self::Keyword => SemanticTokenType::KEYWORD,
            Self::Function => SemanticTokenType::FUNCTION,
            Self::Class => SemanticTokenType::CLASS,
            Self::Variable => SemanticTokenType::VARIABLE,
            Self::Property => SemanticTokenType::PROPERTY,
        }
    }
}

/// A token modifier of the legend, in legend order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenModifier {
    /// The value follows state: a `$x` read, a handle, a signal `args(…)` declares.
    Reactive,
    /// A reactive value named bare, handed on or written to rather than read.
    Handle,
}

impl TokenModifier {
    const ALL: [Self; 2] = [Self::Reactive, Self::Handle];

    /// The modifier's name in the legend, which an editor's theme selects it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Reactive => "reactive",
            Self::Handle => "handle",
        }
    }

    fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// The legend's token types, in index order. The `token_type` field of each emitted token indexes into this.
pub fn token_types() -> Vec<SemanticTokenType> {
    TokenType::ALL.map(TokenType::legend).to_vec()
}

/// The legend's token modifiers, in bit order. Bit `i` of a token's `token_modifiers_bitset` is the `i`th of these.
pub fn token_modifiers() -> Vec<SemanticTokenModifier> {
    TokenModifier::ALL
        .map(|modifier| SemanticTokenModifier::new(modifier.name()))
        .to_vec()
}

/// What a classified span is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    BuiltinTag,
    ComponentTag,
    Class,
    Read,
    Handle,
    SignalArg,
    ValueArg,
    HeaderKey,
}

impl Role {
    fn token_type(self) -> TokenType {
        match self {
            Self::BuiltinTag => TokenType::Keyword,
            Self::ComponentTag => TokenType::Function,
            Self::Class => TokenType::Class,
            Self::Read | Self::Handle | Self::SignalArg | Self::ValueArg => TokenType::Variable,
            Self::HeaderKey => TokenType::Property,
        }
    }

    fn modifiers(self) -> &'static [TokenModifier] {
        match self {
            Self::Read | Self::SignalArg => &[TokenModifier::Reactive],
            Self::Handle => &[TokenModifier::Reactive, TokenModifier::Handle],
            Self::BuiltinTag
            | Self::ComponentTag
            | Self::Class
            | Self::ValueArg
            | Self::HeaderKey => &[],
        }
    }
}

/// A classified span, in UTF-16 columns.
#[derive(Debug, Clone, Copy)]
struct Raw {
    line: u32,
    start: u32,
    len: u32,
    role: Role,
}

/// The document's tokens, delta-encoded as the LSP wants them.
pub fn semantic_tokens(source: &str) -> Vec<SemanticToken> {
    let mut out = Vec::new();
    let (mut prev_line, mut prev_start) = (0u32, 0u32);
    for raw in raw_tokens(source) {
        let delta_line = raw.line - prev_line;
        let delta_start = match delta_line {
            0 => raw.start - prev_start,
            _ => raw.start,
        };
        out.push(SemanticToken {
            delta_line,
            delta_start,
            length: raw.len,
            token_type: raw.role.token_type() as u32,
            token_modifiers_bitset: raw
                .role
                .modifiers()
                .iter()
                .fold(0, |bits, modifier| bits | modifier.bit()),
        });
        prev_line = raw.line;
        prev_start = raw.start;
    }
    out
}

/// Where our legend's entries sit in the legend actually advertised, which the editor decodes every token against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedLegend {
    types: Vec<u32>,
    modifiers: Vec<u32>,
}

impl AdoptedLegend {
    /// Finds each of our types and modifiers in an advertised `legend` (`{ tokenTypes, tokenModifiers }`), appending to it the ones it lacks rather than guessing at a stand-in. `None` when `legend` is no legend.
    pub fn adopt(legend: &mut Value) -> Option<Self> {
        let legend = legend.as_object_mut()?;
        let types = positions(
            legend.get_mut("tokenTypes")?.as_array_mut()?,
            token_types().iter().map(SemanticTokenType::as_str),
        );
        let modifiers = positions(
            legend
                .entry("tokenModifiers")
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()?,
            TokenModifier::ALL.map(TokenModifier::name),
        );
        Some(Self { types, modifiers })
    }

    /// Rewrites a token encoded against our legend into the advertised one. A modifier past the 32 a bitset holds is dropped.
    pub fn translate(&self, token: &mut SemanticToken) {
        if let Some(&at) = self.types.get(token.token_type as usize) {
            token.token_type = at;
        }
        token.token_modifiers_bitset = self
            .modifiers
            .iter()
            .enumerate()
            .filter(|&(ours, _)| token.token_modifiers_bitset & (1 << ours) != 0)
            .filter_map(|(_, &at)| 1u32.checked_shl(at))
            .fold(0, |bits, bit| bits | bit);
    }
}

/// Where each of `ours` sits in `names`, appended when it is missing.
fn positions<'a>(names: &mut Vec<Value>, ours: impl IntoIterator<Item = &'a str>) -> Vec<u32> {
    ours.into_iter()
        .map(|name| {
            let at = names
                .iter()
                .position(|known| known.as_str() == Some(name))
                .unwrap_or_else(|| {
                    names.push(Value::from(name));
                    names.len() - 1
                });
            at as u32
        })
        .collect()
}

/// Every classified span, sorted by position.
fn raw_tokens(source: &str) -> Vec<Raw> {
    let mut raw = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let arms = match_arm_lines(source);
    for (i, (line, section)) in lines.iter().zip(line_sections(source)).enumerate() {
        let li = i as u32;
        match section {
            Section::View => view_tokens(line, li, arms[i], &mut raw),
            Section::Style => style_tokens(line, li, &mut raw),
            Section::Preview | Section::Previews => header_tokens(line, li, &mut raw),
            _ => {}
        }
    }
    for occurrence in handles::occurrences(source) {
        let role = match (occurrence.spelling, occurrence.binding.holds) {
            (Spelling::Bare, Holds::Handle) => Role::Handle,
            (Spelling::Header, Holds::Handle) => Role::SignalArg,
            (Spelling::Header, Holds::Value) => Role::ValueArg,
            _ => continue,
        };
        let token = occurrence.token();
        let line = lines[occurrence.line as usize];
        push(
            &mut raw,
            occurrence.line,
            line,
            token.start,
            token.len(),
            role,
        );
    }
    raw.sort_by_key(|t| (t.line, t.start));
    raw
}

fn view_tokens(line: &str, li: u32, arm: bool, raw: &mut Vec<Raw>) {
    // The element tag is the first token, on a line that opens an element rather than continuing the attributes of the one above or matching an arm.
    if !arm
        && !telar_parser::continues_element(line.trim_start())
        && let Some((lead, tag)) = leading_token(line)
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && ControlFlowKeyword::of(tag).is_none()
    {
        let role = match is_builtin_tag(tag) {
            true => Role::BuiltinTag,
            false => Role::ComponentTag,
        };
        push(raw, li, line, lead, tag.len(), role);
    }
    for (start, len) in sigil_tokens(line, b'@') {
        push(raw, li, line, start, len, Role::Class);
    }
    for (start, len) in reads(line) {
        push(raw, li, line, start, len, Role::Read);
    }
}

fn header_tokens(line: &str, li: u32, raw: &mut Vec<Raw>) {
    for token in preview_header::header_tokens(line) {
        if matches!(token.kind, TokenKind::OptionKey | TokenKind::MatrixAxis) {
            push(raw, li, line, token.start, token.len, Role::HeaderKey);
        }
    }
}

fn style_tokens(line: &str, li: u32, raw: &mut Vec<Raw>) {
    for (start, len) in sigil_tokens(line, b'@') {
        push(raw, li, line, start, len, Role::Class);
    }
}

/// Byte spans of the `$` reads in `line`: `$name`, and `$props.field` whole, since a prop's read is of the field.
fn reads(line: &str) -> Vec<(usize, usize)> {
    sigil_tokens(line, b'$')
        .into_iter()
        .map(|(start, len)| {
            let end = start + len;
            match (&line[start + 1..end], handles::field_after(&line[end..])) {
                ("props", Some(field)) => (start, len + 1 + field.len()),
                _ => (start, len),
            }
        })
        .collect()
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
    raw: &mut Vec<Raw>,
    line_idx: u32,
    line: &str,
    byte_start: usize,
    byte_len: usize,
    role: Role,
) {
    let start = byte_to_utf16(line, byte_start);
    let end = byte_to_utf16(line, byte_start + byte_len);
    raw.push(Raw {
        line: line_idx,
        start,
        len: end - start,
        role,
    });
}

#[cfg(test)]
#[path = "semantic_tokens.test.rs"]
mod tests;
