//! `textDocument/codeAction`: quick fixes synthesized from the diagnostics the LSP already publishes (`telar-diagnostics`). Each matches a diagnostic message and builds the `WorkspaceEdit` that answers it.

use std::collections::HashMap;

use crate::text::utf16_len;

use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, Diagnostic, Position, Range, TextEdit, Uri,
    WorkspaceEdit,
};
use telar_parser::{
    ARM_ARROW_REFUSED, ESCAPED_CODE_REFUSED, header_section, is_preview_header, match_arm_lines,
    split_arm_arrow, with_plain_code,
};

/// The quick fixes offered at a position, such as creating a `[style]` class a view names but does not define, or writing the arms of a `match` or the code of a text as a view reads them.
pub fn code_actions(
    source: &str,
    uri: &Uri,
    diagnostics: &[Diagnostic],
) -> Vec<CodeActionOrCommand> {
    let mut actions = Vec::new();
    for diag in diagnostics {
        if let Some(class) = between(&diag.message, "Style class `@", "`")
            && let Some(edit) = insert_into_style(source, uri, &format!("@{class}\n    "))
        {
            actions.push(quick_fix(
                format!("Create style class `@{class}` in [style]"),
                edit,
                diag,
            ));
        }
        if diag.message.starts_with(ARM_ARROW_REFUSED)
            && let Some(edit) = arms_without_arrows(source)
        {
            actions.push(quick_fix(
                "Write every `match` arm as its pattern alone".to_string(),
                workspace_edit(uri, vec![edit]),
                diag,
            ));
        }
        if diag.message.starts_with(ESCAPED_CODE_REFUSED)
            && let Some(edit) = changed_lines(source, &with_plain_code(source))
        {
            actions.push(quick_fix(
                "Write the code in the braces of every text with no backslash before its quotes"
                    .to_string(),
                workspace_edit(uri, vec![edit]),
                diag,
            ));
        }
    }
    actions
}

/// The edit that leaves each `match` arm of `source` as its pattern alone, or `None` when no arm can be rewritten. Every arm at once, since the parser names one per run.
fn arms_without_arrows(source: &str) -> Option<TextEdit> {
    let mut after: Vec<String> = source.lines().map(str::to_string).collect();
    while let Some((lines, rewritten)) = first_arrow_rewritten(&after) {
        after.splice(lines, rewritten);
    }
    changed_lines(source, &after.join("\n"))
}

/// The edit that turns `before` into `after`, over the lines from the first that differs to the last, or `None` where none does.
fn changed_lines(before: &str, after: &str) -> Option<TextEdit> {
    let before: Vec<&str> = before.lines().collect();
    let after: Vec<&str> = after.lines().collect();
    let start = before
        .iter()
        .zip(&after)
        .position(|(old, new)| old != new)?;
    let longest_tail = before.len().min(after.len()) - start - 1;
    let tail = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take(longest_tail)
        .take_while(|(old, new)| old == new)
        .count();
    let last = before.len() - tail - 1;
    Some(TextEdit {
        range: Range {
            start: Position {
                line: start as u32,
                character: 0,
            },
            end: Position {
                line: last as u32,
                character: utf16_len(before[last]),
            },
        },
        new_text: after[start..after.len() - tail].join("\n"),
    })
}

/// The first arm of `lines` with an arrow that can be rewritten: the lines it takes, and those that replace them.
fn first_arrow_rewritten(lines: &[String]) -> Option<(std::ops::Range<usize>, Vec<String>)> {
    match_arm_lines(&lines.join("\n"))
        .into_iter()
        .enumerate()
        .filter(|(_, arm)| *arm)
        .find_map(|(at, _)| {
            let end = (at + 1..lines.len())
                .find(|&next| {
                    !lines[next].trim().is_empty() && indent(&lines[next]) <= indent(&lines[at])
                })
                .unwrap_or(lines.len());
            let closed = lines
                .get(end)
                .is_some_and(|line| matches!(line.trim(), "}" | "},"));
            let rewritten = arm_without_arrow(&lines[at], &lines[at + 1..end], closed)?;
            Some((at..end + usize::from(closed), rewritten))
        })
}

/// An arm written as `line`, with `under` indented below it, as its pattern alone with what it draws under it. `closed` says a brace alone follows. `None` when it has no arrow, or when its braces do not say where its body starts and ends.
fn arm_without_arrow(line: &str, under: &[String], closed: bool) -> Option<Vec<String>> {
    let (pattern, drawn) = split_arm_arrow(line)?;
    let drawn = drawn.trim_end_matches(',').trim_end();
    let beside = match (drawn.strip_prefix('{').map(str::trim), closed) {
        (None, false) => drawn,
        (Some(note), true) if note.is_empty() || note.starts_with("//") => note,
        (Some(braced), false) => braced.strip_suffix('}')?.trim_end(),
        _ => return None,
    };
    let margin = " ".repeat(indent(line));
    let mut rewritten = vec![format!("{margin}{pattern}")];
    if !beside.is_empty() {
        rewritten.push(format!("{margin}    {beside}"));
    }
    let draws_an_element = !beside.is_empty() && !beside.starts_with("//");
    rewritten.extend(under.iter().map(|line| {
        if draws_an_element && !line.trim().is_empty() {
            format!("    {line}")
        } else {
            line.clone()
        }
    }));
    Some(rewritten)
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The substring of `s` between the first `start` and the next `end` after it.
fn between(s: &str, start: &str, end: &str) -> Option<String> {
    let i = s.find(start)? + start.len();
    let j = s[i..].find(end)? + i;
    Some(s[i..j].to_string())
}

fn is_header(line: &str) -> bool {
    let t = line.trim();
    header_section(t).is_some() || is_preview_header(t)
}

/// A single-edit `WorkspaceEdit` that drops `snippet` into `[style]`: at the end of an existing section, or by creating one before `[view]` (or at end of file) when there is none.
fn insert_into_style(source: &str, uri: &Uri, snippet: &str) -> Option<WorkspaceEdit> {
    let lines: Vec<&str> = source.lines().collect();

    let (pos, text) = if let Some(style_idx) = lines.iter().position(|l| l.trim() == "[style]") {
        let next = lines
            .iter()
            .enumerate()
            .skip(style_idx + 1)
            .find(|(_, l)| is_header(l))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());
        let last = (style_idx + 1..next)
            .rev()
            .find(|&j| !lines[j].trim().is_empty())
            .unwrap_or(style_idx);
        (
            Position {
                line: last as u32,
                character: utf16_len(lines[last]),
            },
            format!("\n{snippet}"),
        )
    } else if let Some(view_idx) = lines.iter().position(|l| l.trim() == "[view]") {
        (
            Position {
                line: view_idx as u32,
                character: 0,
            },
            format!("[style]\n{snippet}\n\n"),
        )
    } else {
        let last = lines.len().saturating_sub(1);
        (
            Position {
                line: last as u32,
                character: lines.get(last).map(|l| utf16_len(l)).unwrap_or(0),
            },
            format!("\n[style]\n{snippet}\n"),
        )
    };

    let edit = TextEdit {
        range: Range {
            start: pos,
            end: pos,
        },
        new_text: text,
    };
    Some(workspace_edit(uri, vec![edit]))
}

fn workspace_edit(uri: &Uri, edits: Vec<TextEdit>) -> WorkspaceEdit {
    // `lsp_types::Uri` hashes and compares by `as_str()` alone; the `Cell` inside fluent-uri's parse data is an authority offset that takes no part in either.
    #[allow(clippy::mutable_key_type)]
    let changes = HashMap::from([(uri.clone(), edits)]);
    WorkspaceEdit {
        changes: Some(changes),
        document_changes: None,
        change_annotations: None,
    }
}

fn quick_fix(title: String, edit: WorkspaceEdit, diag: &Diagnostic) -> CodeActionOrCommand {
    CodeActionOrCommand::CodeAction(CodeAction {
        title,
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(vec![diag.clone()]),
        edit: Some(edit),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    })
}

#[cfg(test)]
#[path = "code_action.test.rs"]
mod tests;
