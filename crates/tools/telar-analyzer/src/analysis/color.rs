//! `textDocument/documentColor` + `colorPresentation`: inline swatches and a color picker for the `.rsx` styling DSL.
//!
//! v1 scope is **color literals** — hex (`#rgb`/`#rrggbb`/`#rrggbbaa`) and the one keyword color (`transparent`) — at the two places they appear with position info: `[style]` class property values and `[view]` attribute values. These are unambiguously editable, so the picker can write a hex back without clobbering a theme binding. Theme-token references (`color:primary` where `primary` is a theme field) are intentionally skipped: resolving them to RGBA would require evaluating the theme's Rust, and rewriting them to a hex would drop the reactive binding.

use lsp_types::{Color, ColorInformation, ColorPresentation, Range};
use telar_parser::{RsxDocument, ViewNode};
use telar_transpiler::color_attr_keys;

use crate::position::{Section, find_section_at};
use crate::text::offset_to_position;

/// Collects every editable color literal in the document, with its source range and resolved RGBA.
pub fn document_colors(doc: &RsxDocument, source: &str) -> Vec<ColorInformation> {
    let mut out = Vec::new();

    // `[style]` class paint props (`fill: #hex`). Scanned from the source line-by-line because the AST carries no per-prop position.
    collect_style_colors(source, &mut out);

    for nodes in doc.views() {
        collect_view_colors(nodes, source, &mut out);
    }
    for preview in &doc.previews {
        collect_view_colors(&preview.body, source, &mut out);
    }

    out
}

/// Scans the `[style]` section for `key: <color>` lines and emits a swatch on the value when it is a color literal.
fn collect_style_colors(source: &str, out: &mut Vec<ColorInformation>) {
    for (line_idx, line_text) in source.lines().enumerate() {
        if find_section_at(source, line_idx as u32) != Section::Style {
            continue;
        }
        let Some(colon) = line_text.find(':') else {
            continue;
        };
        // An inline class header (`@badge: pad_x:6 …`) has a `:` but its value is props, not color.
        if line_text[..colon].trim_start().starts_with('@') {
            continue;
        }
        let after = &line_text[colon + 1..];
        let value = after.trim();
        let color = if value.starts_with('#') {
            parse_hex(value)
        } else {
            keyword_color(value)
        };
        if let Some(color) = color {
            let value_col = colon + 1 + (after.len() - after.trim_start().len());
            if let Some(line_start) = line_start_byte(source, line_idx)
                && let Some(range) = byte_range(source, line_start + value_col, value.len())
            {
                out.push(ColorInformation { range, color });
            }
        }
    }
}

/// The picker write-back: the chosen RGBA as a hex string, applied over the swatch's range.
pub fn color_presentations(color: Color) -> Vec<ColorPresentation> {
    vec![ColorPresentation {
        label: hex_string(color),
        text_edit: None,
        additional_text_edits: None,
    }]
}

fn collect_view_colors(nodes: &[ViewNode], source: &str, out: &mut Vec<ColorInformation>) {
    for node in nodes {
        match node {
            ViewNode::Element(el) => {
                for attr in &el.attributes {
                    if attr.value.is_quoted() {
                        continue;
                    }
                    if let Some(color) = literal_color(&attr.key, attr.value.text())
                        && let Some(range) =
                            byte_range(source, attr.value_start, attr.value.text().len())
                    {
                        out.push(ColorInformation { range, color });
                    }
                }
                collect_view_colors(&el.children, source, out);
            }
            ViewNode::IfBlock(block) => {
                collect_view_colors(&block.then_branch, source, out);
                if let Some(else_branch) = &block.else_branch {
                    collect_view_colors(else_branch, source, out);
                }
            }
            ViewNode::ForBlock(block) => collect_view_colors(&block.body, source, out),
            ViewNode::MatchBlock(block) => {
                for arm in &block.arms {
                    collect_view_colors(&arm.body, source, out);
                }
            }
            ViewNode::Placement(placement) => collect_view_colors(&placement.body, source, out),
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => {}
        }
    }
}

/// Resolves an attribute value to a color *literal* (hex anywhere; keyword only under a color key).
fn literal_color(key: &str, value: &str) -> Option<Color> {
    let v = value.trim();
    if v.starts_with('#') {
        return parse_hex(v);
    }
    if color_attr_keys().contains(&key) {
        return keyword_color(v);
    }
    None
}

/// The keyword colors the transpiler recognizes (`color_expr`); other names are theme tokens.
fn keyword_color(value: &str) -> Option<Color> {
    let [r, g, b, a] = telar_transpiler::keyword_color_rgba(value)?;
    Some(rgba(r, g, b, a))
}

/// The swatch for a `#`-prefixed value, at any length [`geometry_core::parse_hex`] accepts. The `#` is required here: a bare `ff0000` in a `.rsx` is a word, not a color.
pub(crate) fn parse_hex(hex: &str) -> Option<Color> {
    let [r, g, b, a] = hex
        .starts_with('#')
        .then(|| geometry_core::parse_hex(hex))??;
    Some(rgba(r, g, b, a))
}

pub(crate) fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color {
        red: r as f32 / 255.0,
        green: g as f32 / 255.0,
        blue: b as f32 / 255.0,
        alpha: a as f32 / 255.0,
    }
}

/// Formats an LSP `Color` as `#rrggbb` (or `#rrggbbaa` when not fully opaque).
pub(crate) fn hex_string(color: Color) -> String {
    let to_u8 = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (r, g, b, a) = (
        to_u8(color.red),
        to_u8(color.green),
        to_u8(color.blue),
        to_u8(color.alpha),
    );
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

/// The LSP range for an `(offset, len)` byte span in `source`, with UTF-16 columns per LSP.
fn byte_range(source: &str, start: usize, len: usize) -> Option<Range> {
    if start + len > source.len() {
        return None;
    }
    Some(Range {
        start: offset_to_position(source, start),
        end: offset_to_position(source, start + len),
    })
}

/// Byte offset where 0-based `line0` begins.
fn line_start_byte(source: &str, line0: usize) -> Option<usize> {
    if line0 == 0 {
        return Some(0);
    }
    let mut seen = 0usize;
    for (i, ch) in source.char_indices() {
        if ch == '\n' {
            seen += 1;
            if seen == line0 {
                return Some(i + 1);
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "color.test.rs"]
mod tests;
