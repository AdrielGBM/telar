//! The `[view]` and preview zones, re-emitted from the AST at four spaces a level.

use telar_parser::{
    ArgKind, Attr, Element, NamedView, Preview, PreviewsMeta, QuotedText, StyleProp, TextPart,
    Value, ViewNode,
};

use super::logic::format_rust_zone;
use super::{INDENT, LeftZone};

pub(super) fn format_view_section(nodes: &[ViewNode]) -> String {
    view_under("[view]".to_string(), nodes)
}

/// A `[view "name"]` section, its body formatted as `[view]`'s is.
pub(super) fn format_named_view(view: &NamedView) -> String {
    let params: Vec<String> = view
        .params
        .iter()
        .map(|param| format!("{}: {}", param.name, param.ty))
        .collect();
    let with = match params.is_empty() {
        true => String::new(),
        false => format!(" with:({})", params.join(", ")),
    };
    view_under(format!("[view \"{}\"{with}]", view.name), &view.body)
}

fn view_under(header: String, nodes: &[ViewNode]) -> String {
    let mut body = String::new();
    for node in nodes {
        emit_node(node, 0, &mut body);
    }
    let body = body.trim_end();
    if body.is_empty() {
        header
    } else {
        format!("{header}\n{body}")
    }
}

pub(super) fn emit_node(node: &ViewNode, depth: usize, out: &mut String) {
    let pad = INDENT.repeat(depth);
    match node {
        ViewNode::Element(element) => {
            out.push_str(&pad);
            out.push_str(&format_element_header(element, depth));
            out.push('\n');
            for child in &element.children {
                emit_node(child, depth + 1, out);
            }
        }
        ViewNode::IfBlock(block) => {
            out.push_str(&pad);
            out.push_str(&format!("if {}\n", block.condition));
            for child in &block.then_branch {
                emit_node(child, depth + 1, out);
            }
            if let Some(else_branch) = &block.else_branch {
                // An else-branch holding exactly one `if` is what `else if` parses to, so it re-emits as the chain: formatting a file must not rewrite the spelling its author chose.
                if let ([ViewNode::IfBlock(chained)], None) =
                    (else_branch.as_slice(), &block.else_note)
                {
                    out.push_str(&pad);
                    out.push_str("else ");
                    let mut nested = String::new();
                    emit_node(&ViewNode::IfBlock(chained.clone()), depth, &mut nested);
                    out.push_str(nested.trim_start());
                } else {
                    out.push_str(&pad);
                    out.push_str("else");
                    if let Some(note) = &block.else_note {
                        out.push(' ');
                        out.push_str(note);
                    }
                    out.push('\n');
                    for child in else_branch {
                        emit_node(child, depth + 1, out);
                    }
                }
            }
        }
        ViewNode::MatchBlock(block) => {
            out.push_str(&pad);
            out.push_str(&format!("match {}", block.scrutinee));
            if let Some(binding) = &block.binding {
                out.push_str(&format!(" as {binding}"));
            }
            if let Some(key) = block
                .key_expr
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push_str(&format!(" key {key}"));
            }
            if block.swap {
                out.push_str(" swap");
            }
            out.push('\n');
            for arm in &block.arms {
                for note in &arm.notes {
                    out.push_str(&INDENT.repeat(depth + 1));
                    out.push_str(note);
                    out.push('\n');
                }
                out.push_str(&INDENT.repeat(depth + 1));
                out.push_str(&arm.pattern);
                out.push('\n');
                for child in &arm.body {
                    emit_node(child, depth + 2, out);
                }
            }
        }
        ViewNode::ForBlock(block) => {
            out.push_str(&pad);
            out.push_str(&format!("for {} in {}", block.pattern, block.iterable));
            // Both clauses are optional and must survive a round-trip: dropping `gap:N` silently changes a reactive row's spacing and, since the transpiler keys the transparent gap fragment off it, its whole layout path.
            if let Some(key) = block
                .key_expr
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push_str(&format!(" key {key}"));
            }
            if let Some(gap) = block
                .gap_expr
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push_str(&format!(" gap:{gap}"));
            }
            if let Some(clause) = &block.virtual_clause {
                out.push_str(" virtual");
                for (name, value) in [
                    ("row_height", &clause.row_height),
                    ("estimated_height", &clause.estimated_height),
                    ("over", &clause.over),
                    ("overscan", &clause.overscan),
                    ("rows", &clause.rows),
                    ("group", &clause.group),
                    ("keep", &clause.keep),
                    ("motion", &clause.motion),
                ] {
                    if let Some(value) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        out.push_str(&format!(" {name}:{value}"));
                    }
                }
                if let Some(copies) = &clause.copies {
                    out.push_str(&format!(" {}", format_key_value("copies", copies)));
                }
            }
            out.push('\n');
            for child in &block.body {
                emit_node(child, depth + 1, out);
            }
        }
        ViewNode::Placement(placement) => {
            for child in &placement.body {
                emit_node(child, depth, out);
            }
        }
        ViewNode::LetStmt(stmt) => {
            out.push_str(&pad);
            out.push_str(&stmt.source);
            out.push('\n');
        }
        ViewNode::Comment(text) => {
            out.push_str(&pad);
            out.push_str(text);
            out.push('\n');
        }
    }
}

/// Re-emits an element header as `tag @class "content" key:value`, the canonical token order (the parser accepts these in any order but splits them apart). An attribute that opened a continuation line opens one again, two levels in from the element so its attributes stand apart from its children.
fn format_element_header(element: &Element, depth: usize) -> String {
    let mut head: Vec<String> = Vec::with_capacity(1 + element.classes.len());
    head.push(element.tag.clone());
    for class in &element.classes {
        head.push(format!("@{class}"));
    }
    if let Some(content) = &element.content {
        let lookup = if element.content_i18n { "t" } else { "" };
        head.push(format!("{lookup}{}", format_text(content)));
    }
    let mut lines = vec![head];
    for (index, attr) in element.attributes.iter().enumerate() {
        if element.continued_at.contains(&index) {
            lines.push(Vec::new());
        }
        if let Some(line) = lines.last_mut() {
            line.push(format_attr(attr));
        }
    }
    let break_line = format!("\n{}", INDENT.repeat(depth + 2));
    lines
        .iter()
        .map(|parts| parts.join(" "))
        .collect::<Vec<_>>()
        .join(&break_line)
}

/// Re-emits a quoted string: its words escaped, and the Rust in its braces as it was written.
fn format_text(text: &QuotedText) -> String {
    let inside: String = text
        .parts()
        .into_iter()
        .map(|part| match part {
            TextPart::Words(words) => escape_rsx_string(words),
            TextPart::Code { rust, .. } => format!("{{{rust}}}"),
        })
        .collect();
    format!("\"{inside}\"")
}

/// Escapes a string value for re-emission inside `"…"`. Parsed content is stored unescaped (the parser interprets `\n`/`\"`/… and raw `r"…"` keeps backslashes literal), so re-emitting verbatim would corrupt any value containing a quote, backslash, or control char on the next save. Always emits the escaped form; raw literals normalize to it (same content).
pub(super) fn escape_rsx_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            _ => out.push(c),
        }
    }
    out
}

/// Re-emits an attribute in the form it was written in.
pub(super) fn format_attr(attr: &Attr) -> String {
    format_key_value(&attr.key, &attr.value)
}

/// One arm per [`Value`] variant, because the variant is the whole of what decides the spelling: guessing it back from the text would turn a `t"…"` key into a plain literal and a `transition(…)` into a colon the parser reads as one token.
fn format_key_value(key: &str, value: &Value) -> String {
    match value {
        Value::Flag => key.to_string(),
        Value::Expr(text) => format!("{key}:{text}"),
        Value::Quoted(text) => format!("{key}:{}", format_text(text)),
        Value::Directive(text) => format!("{key}({text})"),
    }
}

/// Re-emits a `[previews "Group/Title" …]` meta section: its header, then its prose verbatim.
pub(super) fn format_previews_meta(meta: &PreviewsMeta) -> String {
    let mut header = String::from("[previews");
    if let Some(title) = &meta.title {
        header.push_str(&format!(" \"{}\"", escape_rsx_string(title)));
    }
    push_options(&mut header, &meta.options);
    header.push(']');
    match meta.body.is_empty() {
        true => header,
        false => format!("{header}\n{}", meta.body),
    }
}

/// Re-emits a `[preview "Name" signals(…) args(…) key:value flag …]` section: the header, its body formatted like a `[view]` tree, and its `[play]` zone.
pub(super) fn format_preview_section(preview: &Preview, left: &mut Vec<LeftZone>) -> String {
    let mut header = format!("[preview \"{}\"", escape_rsx_string(&preview.name));
    for (key, kind) in [("signals", ArgKind::Signal), ("args", ArgKind::Value)] {
        let declared: Vec<String> = preview
            .args
            .iter()
            .filter(|arg| arg.kind == kind)
            .map(|arg| format_key_value(&arg.name, &arg.default))
            .collect();
        if !declared.is_empty() {
            header.push_str(&format!(" {key}({})", declared.join(" ")));
        }
    }
    if !preview.controls.is_empty() {
        let refined: Vec<String> = preview
            .controls
            .iter()
            .map(|control| format!("{}:{}", control.name, control.refinement))
            .collect();
        header.push_str(&format!(" controls({})", refined.join(" ")));
    }
    push_options(&mut header, &preview.options);
    header.push(']');

    let mut body = String::new();
    for node in &preview.body {
        emit_node(node, 0, &mut body);
    }
    let body = body.trim_end();
    let mut out = match body.is_empty() {
        true => header,
        false => format!("{header}\n{body}"),
    };
    if let Some(play) = &preview.play {
        out.push_str("\n\n");
        out.push_str(&format_rust_zone(
            "[play]",
            &play.source,
            play.start_line,
            left,
        ));
    }
    out
}

fn push_options(header: &mut String, options: &[StyleProp]) {
    for opt in options {
        if opt.value.is_empty() {
            header.push_str(&format!(" {}", opt.key));
        } else {
            header.push_str(&format!(" {}:{}", opt.key, opt.value));
        }
    }
}
