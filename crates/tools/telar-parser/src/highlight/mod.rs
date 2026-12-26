//! What each stretch of a `.rsx` is, for coloring it: the one classification behind the editor's tokens and a code block that shows a source at runtime.
//!
//! It reads the text alone, so it answers the same for a file that does not parse. What only the whole document can say is left to whoever holds it: whether a tag is a built-in or another component, and whether a bare name is a handle.

mod scan;

use std::cell::Cell;
use std::ops::{ControlFlow, Range};

use crate::lexer::{Section, line_sections, section_opened_by};
use crate::parser::match_arm_lines;
use scan::{Context, Scan, Until};

/// What a stretch of source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyntaxKind {
    /// A section's header line: `[view]`, `[preview "Name" …]`.
    Header,
    /// The tag a view line opens an element with.
    Tag,
    /// A view line's `if`, `else`, `for`, `match` or `let`.
    ControlFlow,
    /// A markup attribute's key or flag, a `[style]` property, or a Rust `#[…]`.
    Attribute,
    /// A string or character literal, the text of a markup string around what it interpolates.
    String,
    /// A number, with any unit markup writes after it, or a `#rrggbb` color.
    Number,
    /// A `$name` read, a prop's read whole with its field: `$props.label`.
    Read,
    /// A `@class`, defined or used.
    Class,
    /// A comment.
    Comment,
    /// A Rust keyword.
    Keyword,
    /// A Rust name capitalized as a type is.
    Type,
    /// A Rust function or macro, where it is called or declared.
    Function,
}

/// A stretch of one line and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    /// The 0-based line, as [`str::lines`] counts them.
    pub line: u32,
    /// The bytes of the line it covers.
    pub bytes: Range<usize>,
    /// What it is.
    pub kind: SyntaxKind,
}

/// Every stretch of the `.rsx` `source` that is something, by line and in order. Plain text, a name and punctuation among them, is left out.
pub fn highlight_rsx(source: &str) -> Vec<Highlight> {
    by_line(whole(source, read_rsx), &line_ranges(source))
}

/// Every stretch of the Rust `source` that is something, by line and in order: the classification a `.rsx` gives the Rust it holds.
pub fn highlight_rust(source: &str) -> Vec<Highlight> {
    by_line(whole(source, read_rust), &line_ranges(source))
}

/// What a reading tells as it goes: the stretches found since the last place it told, by their bytes in the source and in order, and the place it is at, where another reading may start to find the rest just the same. Breaking ends the reading there.
pub type SyntaxStep<'a> = dyn FnMut(&[(Range<usize>, SyntaxKind)], usize) -> ControlFlow<()> + 'a;

/// Reads the `.rsx` `source` from `from`, its start or a place an earlier reading told, telling `step` each section header it comes to and the end. What comes before a header changes nothing after it.
pub fn read_rsx(source: &str, from: usize, step: &mut SyntaxStep<'_>) -> ControlFlow<()> {
    let source = &source[from..];
    let mut step = |found: &[(Range<usize>, SyntaxKind)], at: usize| {
        let mut found: Vec<_> = found
            .iter()
            .map(|(range, kind)| (from + range.start..from + range.end, *kind))
            .collect();
        found.sort_by_key(|(range, _)| range.start);
        step(&found, from + at)
    };
    let lines = line_ranges(source);
    let sections = line_sections(source);
    let arms = match_arm_lines(source);
    let mut scan = Scan::new(source, &arms, lines.iter().map(|line| line.start).collect());
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at].clone();
        let text = &source[line.clone()];
        if section_opened_by(text.trim()).is_some() {
            if at > 0 {
                step(&std::mem::take(&mut scan.out), line.start)?;
            }
            let lead = text.len() - text.trim_start().len();
            scan.push(
                line.start + lead..line.start + text.trim_end().len(),
                SyntaxKind::Header,
            );
            at += 1;
            continue;
        }
        let zone = Zone::of(sections[at]);
        let run = at
            + lines[at..]
                .iter()
                .zip(&sections[at..])
                .take_while(|(line, section)| {
                    Zone::of(**section) == zone
                        && section_opened_by(source[(*line).clone()].trim()).is_none()
                })
                .count();
        let span = line.start..lines[run - 1].end;
        match zone {
            Zone::Rust => {
                scan.rust(span.start, span.end, Until::End, Context::Rust);
            }
            Zone::View => {
                let mut from = span.start;
                while from < span.end {
                    let stopped = scan.view_line(from, span.end);
                    from = next_line(&lines, stopped).min(span.end);
                }
            }
            Zone::Style => lines[at..run]
                .iter()
                .for_each(|line| scan.style_line(line.start)),
            Zone::Prose => {}
        }
        at = run;
    }
    step(&scan.out, source.len())
}

/// Reads the Rust `source` from `from`, its start or a place an earlier reading told, telling `step` each line start that is inside no token and no attribute, and the end.
pub fn read_rust(source: &str, from: usize, step: &mut SyntaxStep<'_>) -> ControlFlow<()> {
    let stopped = Cell::new(false);
    let mut step = |found: &[(Range<usize>, SyntaxKind)], at: usize| {
        let answer = step(found, at);
        stopped.set(answer.is_break());
        answer
    };
    let mut scan = Scan::new(source, &[], Vec::new()).stepping(&mut step);
    scan.rust(from, source.len(), Until::End, Context::Rust);
    match stopped.get() {
        true => ControlFlow::Break(()),
        false => scan.pause(source.len()),
    }
}

/// Everything `read` finds in `source`.
fn whole(
    source: &str,
    read: impl Fn(&str, usize, &mut SyntaxStep<'_>) -> ControlFlow<()>,
) -> Vec<(Range<usize>, SyntaxKind)> {
    let mut all = Vec::new();
    let _ = read(source, 0, &mut |found, _| {
        all.extend_from_slice(found);
        ControlFlow::Continue(())
    });
    all
}

/// The bytes of every attribute and comment of the Rust `source`, in order, each with which of the two it is.
pub(crate) fn rust_attributes_and_comments(source: &str) -> Vec<(Range<usize>, SyntaxKind)> {
    let mut found = whole(source, read_rust);
    found.retain(|(_, kind)| matches!(kind, SyntaxKind::Attribute | SyntaxKind::Comment));
    found
}

/// The bytes of every string and character literal of the Rust `source`, quotes and prefix included, in order: those of its attributes as well, which are colored whole.
pub(crate) fn rust_strings(source: &str) -> Vec<Range<usize>> {
    let mut scan = Scan::new(source, &[], Vec::new());
    scan.rust(0, source.len(), Until::End, Context::Rust);
    let mut strings = Vec::new();
    while let Some((found, kind)) = scan.out.pop() {
        match kind {
            SyntaxKind::String => strings.push(found),
            SyntaxKind::Attribute => {
                let within = found.start + "#[".len();
                scan.rust(within, found.end, Until::End, Context::Rust);
            }
            _ => {}
        }
    }
    strings.sort_unstable_by_key(|string| string.start);
    strings
}

/// How a run of lines is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Rust,
    View,
    Style,
    Prose,
}

impl Zone {
    fn of(section: Section) -> Self {
        match section {
            Section::Unknown | Section::Logic | Section::Play => Self::Rust,
            Section::Style => Self::Style,
            Section::View | Section::Preview | Section::NamedView => Self::View,
            Section::Previews | Section::Prose => Self::Prose,
        }
    }
}

/// The bytes of each line of `source`, as [`str::lines`] splits it: without its newline or a carriage return before one.
pub(crate) fn line_ranges(source: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    source
        .split_inclusive('\n')
        .map(|chunk| {
            let text = chunk.strip_suffix('\n').unwrap_or(chunk);
            let text = text.strip_suffix('\r').unwrap_or(text);
            let line = start..start + text.len();
            start += chunk.len();
            line
        })
        .collect()
}

/// Where the line after the one holding `at` starts.
fn next_line(lines: &[Range<usize>], at: usize) -> usize {
    let line = lines.partition_point(|line| line.start <= at) - 1;
    lines.get(line + 1).map_or(usize::MAX, |next| next.start)
}

/// Each stretch cut at the ends of the lines it crosses, by line.
fn by_line(mut found: Vec<(Range<usize>, SyntaxKind)>, lines: &[Range<usize>]) -> Vec<Highlight> {
    found.sort_by_key(|(range, _)| range.start);
    let mut out = Vec::with_capacity(found.len());
    for (range, kind) in found {
        let first = lines
            .partition_point(|line| line.start <= range.start)
            .saturating_sub(1);
        for (index, line) in lines.iter().enumerate().skip(first) {
            if line.start >= range.end {
                break;
            }
            let start = range.start.max(line.start);
            let end = range.end.min(line.end);
            if start < end {
                out.push(Highlight {
                    line: index as u32,
                    bytes: start - line.start..end - line.start,
                    kind,
                });
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "highlight.test.rs"]
mod tests;
