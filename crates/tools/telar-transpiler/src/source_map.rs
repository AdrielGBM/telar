//! The map from generated Rust back to the `.rsx` that produced it, and the single place that reads it.
//!
//! The editor holds the map in memory and the CLI reads it from a sidecar, both with columns, so `cargo telar check` underlines the exact expression rustc complained about just as the editor does; the mapping itself lives here so the two cannot drift into two answers for the same question.

use serde::{Deserialize, Serialize};
use telar_parser::{Section, find_section_at};

/// A `[view]` Rust expression copied byte-for-byte from the `.rsx` into the generated Rust, so `gen_start + (offset - rsx_start)` maps a generated offset onto the source on a UTF-8 char boundary.
///
/// Only verbatim fragments get one — interpolation `{expr}`, `if`/`let` expressions, verbatim closure and pass-through attribute values. A fragment the transpiler rewrote into something else (a `for` pattern it re-tokenized, a numeric or color attribute it converted) produces none, and that absence is the signal that its columns mean nothing.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ExprSpan {
    /// Byte offset of the fragment's start in the `.rsx` source.
    pub rsx_start: u32,
    /// Byte length of the fragment (identical in source and generated).
    pub len: u32,
    /// Byte offset of the fragment's start in the generated Rust.
    pub gen_start: u32,
}

/// A binding the transpiler introduced that stands for one the `.rsx` declares: the `let x = x.clone();` the clone pass writes so a `move` closure captures without consuming.
///
/// rust-analyzer sees two bindings and is right to — the shadow's uses are references to *it*, not to the source symbol. Only the transpiler knows they are the same thing, so it says so here rather than leaving the analyzer to infer it from the text. A rename that skipped this would edit the declaration and leave every use inside the closure behind.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowBinding {
    /// Byte offset, in the generated Rust, of the name the shadow declares.
    pub gen_decl: u32,
    /// The `.rsx` binding it stands for. A name is enough to identify it: the clone pass shadows only captures that are not loop variables, so within one generated file the name resolves to the `[logic]` binding or prop of that name and nothing else.
    pub name: String,
}

/// Everything the generated Rust knows about where it came from.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct SourceMap {
    /// Per generated line (0-based), the 0-based `.rsx` line it originated from, or `None` for boilerplate and transpiler-injected lines.
    pub lines: Vec<Option<u32>>,
    /// The verbatim fragments, which are what make a *column* trustworthy rather than just a line.
    pub exprs: Vec<ExprSpan>,
    /// The bindings the transpiler introduced that stand for source ones, which a rename has to reach through.
    #[serde(default)]
    pub shadows: Vec<ShadowBinding>,
}

/// Where a span of generated Rust belongs in the `.rsx` that produced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsxSpan {
    /// A byte range in the `.rsx`, trustworthy down to the column.
    Exact {
        /// Byte offset of the start of the range.
        start: u32,
        /// Byte offset of the end of the range, exclusive.
        end: u32,
    },
    /// A 0-based `.rsx` line and nothing narrower. The transpiler rewrote this line into something with no column correspondence, and a narrow range would underline text that has nothing to do with the error — which is worse than underlining the line.
    Line(u32),
}

impl ExprSpan {
    /// Whether `generated` holds at this span the very text `rsx` holds, which is all a span promises. One that does not names text written elsewhere, a class property read where an element names it, and would underline whatever happens to sit at its offset here.
    pub(crate) fn is_verbatim(&self, generated: &str, rsx: &str) -> bool {
        let (start, len) = (self.rsx_start as usize, self.len as usize);
        let gen_start = self.gen_start as usize;
        let written = rsx.get(start..start + len);
        written.is_some() && written == generated.get(gen_start..gen_start + len)
    }
}

impl SourceMap {
    /// Without shadows: the `.rs.map` on disk is read by editors that only ask about positions, and a rename resolves against the in-memory map instead.
    pub fn new(lines: Vec<Option<u32>>, exprs: Vec<ExprSpan>) -> Self {
        Self {
            lines,
            exprs,
            shadows: Vec::new(),
        }
    }

    /// The map as the JSON the `.rs.map` file holds.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// The map a `.rs.map` file holds, or `None` when the text is not one.
    pub fn from_json(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// Maps a byte range in the generated Rust back onto the `.rsx`.
    ///
    /// Three outcomes, and the difference between the last two is the whole point. A verbatim `[view]` fragment maps byte for byte through its [`ExprSpan`]. A `[logic]` line is copied under an indentation or an attribute, with a call or a name of it rewritten, so what a span covers there is found by its text and what surrounds it, and one covering text the author did not write widens to its line. Anything else in `[view]` widens to its line. A generated line with no origin at all — boilerplate — maps to nothing.
    pub fn locate(
        &self,
        generated: &str,
        gen_start: u32,
        gen_end: u32,
        rsx: &str,
    ) -> Option<RsxSpan> {
        if let Some(span) = self
            .exprs
            .iter()
            .find(|s| gen_start >= s.gen_start && gen_start < s.gen_start + s.len)
        {
            let span_end = span.gen_start + span.len;
            return Some(RsxSpan::Exact {
                start: span.rsx_start + (gen_start - span.gen_start),
                end: span.rsx_start + (gen_end.clamp(gen_start, span_end) - span.gen_start),
            });
        }

        let (gen_line, gen_line_start) = line_at(generated, gen_start)?;
        let rsx_line = (*self.lines.get(gen_line)?)?;
        if !matches!(
            find_section_at(rsx, rsx_line),
            Section::Logic | Section::Play
        ) {
            return Some(RsxSpan::Line(rsx_line));
        }

        let exact = || {
            let rsx_line_start = line_start(rsx, rsx_line as usize)?;
            let line = nth_line(generated, gen_line)?;
            let within = |offset: u32| (offset as usize - gen_line_start).min(line.len());
            let copied = copy_of(
                line,
                within(gen_start)..within(gen_end.max(gen_start)),
                nth_line(rsx, rsx_line as usize)?,
            )?;
            Some(RsxSpan::Exact {
                start: (rsx_line_start + copied.at) as u32,
                end: (rsx_line_start + copied.at + copied.len) as u32,
            })
        };
        Some(exact().unwrap_or(RsxSpan::Line(rsx_line)))
    }

    /// Where byte `offset` of a `[logic]` or `[play]` line of the `.rsx` stands in the generated Rust: on the line, of those that came from it, that holds the most of what is written around it. `None` for a line that generated none.
    pub fn generated_offset(&self, generated: &str, rsx: &str, offset: usize) -> Option<usize> {
        let (rsx_line, rsx_line_start) = line_at(rsx, offset as u32)?;
        let written = nth_line(rsx, rsx_line)?;
        let at = (offset - rsx_line_start).min(written.len());
        let mut best: Option<(Copied, usize)> = None;
        let mut line_start = 0;
        for (index, line) in generated.split_inclusive('\n').enumerate() {
            let text = line.strip_suffix('\n').unwrap_or(line);
            if self.lines.get(index).copied().flatten() == Some(rsx_line as u32)
                && let Some(copied) = copy_of(written, at..at, text)
                && best
                    .as_ref()
                    .is_none_or(|(held, _)| copied.context > held.context)
            {
                best = Some((copied, line_start));
            }
            line_start += line.len();
        }
        best.map(|(copied, line_start)| line_start + copied.at)
    }
}

/// Where a line holds text of the line it was copied from or to, and how much of what surrounds it there it holds too.
struct Copied {
    at: usize,
    len: usize,
    context: usize,
}

/// `line[range]` in `other`, the line it was copied from or to. The transpiler writes attributes and indentation before a line of `[logic]` and rewrites a call or a name inside one, so the text is found by what stands around it rather than at an offset. `None` when `other` does not hold it, or holds it twice with as much around each.
fn copy_of(line: &str, range: std::ops::Range<usize>, other: &str) -> Option<Copied> {
    let text = line.get(range.clone())?;
    let (before, after) = (&line[..range.start], &line[range.end..]);
    let shared = |at: usize| {
        let ahead = before.bytes().rev().zip(other[..at].bytes().rev());
        let behind = after.bytes().zip(other[at + text.len()..].bytes());
        ahead.take_while(|(a, b)| a == b).count() + behind.take_while(|(a, b)| a == b).count()
    };
    let mut best: Option<Copied> = None;
    let mut is_one = false;
    for (at, _) in other.match_indices(text) {
        let context = shared(at);
        let held = best.as_ref().map(|copied| copied.context);
        // A caret among spaces is as far from the text after it on either line.
        if held.is_none_or(|held| context > held || text.is_empty() && context == held) {
            is_one = true;
            best = Some(Copied {
                at,
                len: text.len(),
                context,
            });
        } else if held == Some(context) {
            is_one = false;
        }
    }
    best.filter(|_| is_one)
}

/// The 0-based line containing `offset`, and that line's own byte start. `None` past the end of `text`.
fn line_at(text: &str, offset: u32) -> Option<(usize, usize)> {
    let offset = offset as usize;
    if offset > text.len() {
        return None;
    }
    let start = text[..offset].rfind('\n').map_or(0, |at| at + 1);
    Some((text[..start].matches('\n').count(), start))
}

/// Byte offset where the 0-based line `n` begins.
fn line_start(text: &str, n: usize) -> Option<usize> {
    let mut offset = 0;
    for (i, chunk) in text.split_inclusive('\n').enumerate() {
        if i == n {
            return Some(offset);
        }
        offset += chunk.len();
    }
    (n == 0).then_some(0)
}

/// The 0-based `n`-th line of `text`, without its trailing newline.
pub fn nth_line(text: &str, n: usize) -> Option<&str> {
    text.split_inclusive('\n')
        .nth(n)
        .map(|line| line.strip_suffix('\n').unwrap_or(line))
}

#[cfg(test)]
#[path = "source_map.test.rs"]
mod tests;
