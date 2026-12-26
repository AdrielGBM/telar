//! Free helper functions shared across the view emitters: `$signal` substitution, interpolation parsing, and the paint/rect-style/gradient builders.

use std::fmt::Write;

use telar_parser::{Attr, Element, StyleClass, Value, ViewNode};

use crate::lexer::contains_ident;
use crate::theme_access::{ThemeAccess, TokensRead};

use super::{ViewGen, expr_marker};

pub(super) enum Segment {
    Literal(String),
    /// An interpolated `{expr}`: the raw inner text plus the byte offset (within `content`) where it begins, used to map the verbatim expression back to the `.rsx` source.
    Expr {
        text: String,
        byte_offset: usize,
    },
}

/// Splits a string into literal and `{expr}` segments. Escaped braces `{{`/`}}` are treated as literal single braces.
pub(super) fn parse_interpolation(content: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut literal = String::new();
    let mut chars = content.char_indices().peekable();

    while let Some((idx, c)) = chars.next() {
        match c {
            '{' if chars.peek().map(|&(_, c)| c) == Some('{') => {
                chars.next();
                literal.push('{');
            }
            '}' if chars.peek().map(|&(_, c)| c) == Some('}') => {
                chars.next();
                literal.push('}');
            }
            '{' => {
                if !literal.is_empty() {
                    segments.push(Segment::Literal(std::mem::take(&mut literal)));
                }
                let mut expr = String::new();
                let byte_offset = idx + c.len_utf8();
                for (_, ec) in chars.by_ref() {
                    if ec == '}' {
                        break;
                    }
                    expr.push(ec);
                }
                segments.push(Segment::Expr {
                    text: expr,
                    byte_offset,
                });
            }
            _ => literal.push(c),
        }
    }
    if !literal.is_empty() {
        segments.push(Segment::Literal(literal));
    }
    segments
}

/// Extracts the binding identifiers from a `for` pattern, ignoring tuple punctuation and the `_` wildcard. `(i, item)` -> `["i", "item"]`.
pub(super) fn pattern_idents(pattern: &str) -> Vec<String> {
    let mut idents = Vec::new();
    let mut current = String::new();
    for c in pattern.chars() {
        if c == '_' || c.is_ascii_alphanumeric() {
            current.push(c);
        } else if !current.is_empty() {
            idents.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        idents.push(current);
    }
    idents
        .into_iter()
        .filter(|i| {
            i != "_"
                && i.chars()
                    .next()
                    .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        })
        .collect()
}

/// An [`expr_marker`] for a verbatim closure attribute value (one beginning with `|`), or an empty string otherwise. The value is emitted byte-for-byte after `move `, so the span maps directly.
pub(super) fn closure_marker(attr: Option<&Attr>) -> String {
    let Some(attr) = attr else {
        return String::new();
    };
    // The span covers the closure, not the markup's delimiting parens: a diagnostic should underline `|| toggle()`, not `(|| toggle())`.
    let text = attr.value.text();
    let trimmed = text.trim_start();
    let (trimmed, delimiters) = match super::redundant_parens(trimmed) {
        Some(inner) => (inner, 1),
        None => (trimmed, 0),
    };
    if !trimmed.starts_with('|') {
        return String::new();
    }
    let lead = text.len() - text.trim_start().len() + delimiters;
    expr_marker(attr.value_start + lead, trimmed.trim().len())
}

/// The parser strips `on_press:` leaving `|| expr` or `|ev| expr`. Ensure the value is a closure; wrap bare expressions in a zero-arg closure. Then desugar a lone compound-assignment on a signal.
pub(super) fn normalize_closure(value: &str) -> String {
    // The markup's delimiting parens are not part of the closure: `on_press:(|| f())` and `|| f()` are the same.
    let v = value.trim();
    let v = super::redundant_parens(v).unwrap_or(v);
    let closure = if telar_parser::starts_closure(v) {
        // The emitter prefixes `move` itself, so the two spellings `is_closure` accepts have to arrive here as one: keeping the author's `move` produced `move move ||`, and wrapping it as a body produced `move || { move || … }` — a closure returning a closure, which compiles and never runs.
        v.strip_prefix("move")
            .map_or(v, str::trim_start)
            .to_string()
    } else {
        format!("|| {{ {v} }}")
    };
    rewrite_compound_assign(&closure)
}

/// Sugar: a closure whose body is a single compound assignment on a signal read (`|| $count += 1`, and the single-statement block form `|| { $count += 1 }`) writes it: `|| count.update(|__v| *__v += 1)`, the handle bare, so what reads it is not a read of it. The raw value keeps the `$`, so the closure still clones the handle in. Anything more complex (multiple statements, no compound operator, not a signal target) is returned unchanged.
fn rewrite_compound_assign(closure: &str) -> String {
    // `closure` starts with `|` (guaranteed by `normalize_closure`); split off its `||` / `|args|` head.
    let Some(bar) = closure[1..].find('|') else {
        return closure.to_string();
    };
    let params_end = bar + 2;
    let params = &closure[..params_end];
    let mut body = closure[params_end..].trim();
    if body.starts_with('{') && body.ends_with('}') && body.len() >= 2 {
        body = body[1..body.len() - 1].trim();
        body = body.strip_suffix(';').unwrap_or(body).trim();
    }
    if body.contains(';') {
        return closure.to_string();
    }
    let Some(rest) = body.strip_prefix('$') else {
        return closure.to_string();
    };
    let ident_len = rest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    if ident_len == 0 {
        return closure.to_string();
    }
    let (ident, tail) = rest.split_at(ident_len);
    let tail = tail.trim_start();
    let Some(op) = ["+=", "-=", "*=", "/=", "%="]
        .into_iter()
        .find(|o| tail.starts_with(o))
    else {
        return closure.to_string();
    };
    let rhs = tail[op.len()..].trim();
    if rhs.is_empty() {
        return closure.to_string();
    }
    // Compound assignment is Rust's lowest precedence, so `*__v *= a + b` already binds correctly and parens would only trip `unused_parens`.
    format!("{params} {ident}.update(|__v| *__v {op} {rhs})")
}

/// Replaces every `$ident` in `s` with `ident.get()`, a reading of it, each `$props.field` with that field's reading, and each library `$theme` read with its token; everything else is copied through unchanged. A `$` is a read wherever it is written.
pub(crate) fn substitute_reads(s: &str, theme: ThemeAccess) -> String {
    let mut out = String::with_capacity(s.len());
    let mut copied = 0;
    for (marker, end) in dollar_spans(s) {
        let ident = &s[marker + 1..end];
        out.push_str(&s[copied..marker]);
        if let Some(field) = prop_read(ident, &s[end..]) {
            let _ = write!(out, "props.{field}.get()");
            copied = end + 1 + field.len();
            continue;
        }
        if let Some(tokens) = tokens_read(ident, &s[end..], theme) {
            out.push_str(&tokens.emit(""));
            copied = end + tokens.consumed();
            continue;
        }
        out.push_str(box_text_binding(ident));
        out.push_str(".get()");
        copied = end;
    }
    out.push_str(&s[copied..]);
    out
}

/// The marker a box reads its own text through, and a path the text it is drawn in: what it holds and the ink it sits in, as a `BoxText`.
pub(crate) const BOX_TEXT: &str = "text";

/// The binding `$ident` names: `$text` is the `BoxText` a box keeps, or a path is handed each paint, under [`crate::style::BOX_TEXT_BINDING`], every other identifier itself.
fn box_text_binding(ident: &str) -> &str {
    match ident {
        BOX_TEXT => crate::style::BOX_TEXT_BINDING,
        ident => ident,
    }
}

/// [`substitute_reads`] that also records where each identifier came from. The expression around it is rewritten — the `$` goes, a `.get()` arrives — but the identifier itself is copied byte for byte, and that is the part a cursor lands on. `base` is the source byte offset of `s`. A library's token read records its token's name instead, the part that names something.
pub(super) fn substitute_reads_spanned(s: &str, base: usize, theme: ThemeAccess) -> String {
    let mut out = String::with_capacity(s.len());
    let mut copied = 0;
    for (marker, end) in dollar_spans(s) {
        let ident = &s[marker + 1..end];
        out.push_str(&s[copied..marker]);
        if let Some(field) = prop_read(ident, &s[end..]) {
            out.push_str(&expr_marker(base + marker + 1, ident.len()));
            let _ = write!(out, "props.{field}.get()");
            copied = end + 1 + field.len();
            continue;
        }
        if let Some(tokens) = tokens_read(ident, &s[end..], theme) {
            let mark = match tokens {
                TokensRead::Token { name, .. } => expr_marker(base + end + 1, name.len()),
                _ => String::new(),
            };
            out.push_str(&tokens.emit(&mark));
            copied = end + tokens.consumed();
            continue;
        }
        out.push_str(&expr_marker(base + marker + 1, ident.len()));
        out.push_str(box_text_binding(ident));
        out.push_str(".get()");
        copied = end;
    }
    out.push_str(&s[copied..]);
    out
}

/// The library read a `$ident` followed by `after` stands for, or `None` when it is not one.
fn tokens_read<'a>(ident: &str, after: &'a str, theme: ThemeAccess) -> Option<TokensRead<'a>> {
    (theme == ThemeAccess::Tokens && ident == "theme").then(|| TokensRead::parse(after))
}

/// The field a `$props` marker followed by `after` reads, or `None` when it is not a `$props.field`. `$` binds to the identifier everywhere else (`$item.name` reads `item` and then takes `name`), but `props` is not reactive: its fields are, so the read reaches through it to the field, the way a library's `$theme.primary` reaches through to its token.
fn prop_read<'a>(ident: &str, after: &'a str) -> Option<&'a str> {
    if ident != "props" {
        return None;
    }
    let tail = after.strip_prefix('.')?;
    let len = tail
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(tail.len());
    let field = &tail[..len];
    field
        .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        .then_some(field)
}

/// Collects the identifier of every `$ident` signal reference in `s`, used to clone signals captured by a closure. A library's `$theme` is none: it reads a function, not a binding. Nor is a `$props.field`: it is a place in `props`, which the capture of `props` places copies in on its own.
pub(super) fn signal_idents(s: &str, theme: ThemeAccess) -> Vec<String> {
    dollar_spans(s)
        .filter(|&(marker, end)| prop_read(&s[marker + 1..end], &s[end..]).is_none())
        .map(|(marker, end)| s[marker + 1..end].to_string())
        .filter(|ident| !(theme == ThemeAccess::Tokens && ident == "theme"))
        // Each box declares its own right before it is built, so no closure takes it in from outside.
        .filter(|ident| ident != BOX_TEXT)
        .collect()
}

/// Every `$ident` marker in `s` as a `(dollar, end)` byte span. Only an ASCII `$` followed by an identifier start counts as a marker; a byte-wise walk cannot split a multi-byte char, since no continuation byte is ASCII.
fn dollar_spans(s: &str) -> impl Iterator<Item = (usize, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            if bytes[i] == b'$'
                && bytes
                    .get(i + 1)
                    .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
            {
                let marker = i;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                return Some((marker, i));
            }
            i += 1;
        }
        None
    })
}

/// Whether working `value` out reads state with a `$`, rather than a closure in it that runs later.
pub(crate) fn reads_as_worked_out(value: &str) -> bool {
    const READ: &str = "__read_";
    let mut named = String::with_capacity(value.len());
    let mut copied = 0;
    for (marker, end) in dollar_spans(value) {
        named.push_str(&value[copied..marker]);
        named.push_str(READ);
        named.push_str(&value[marker + 1..end]);
        copied = end;
    }
    named.push_str(&value[copied..]);
    copied > 0 && crate::rust::names_outside_closures(&named, READ)
}

/// The distinct names a `move` closure reading `snippets` clones in: every `$name` signal they reference, then every one of `loop_variables` and `locals` they use, deduped. A name a snippet's own scope binds is the closure's, not a capture.
///
/// A binding that is not `Clone` cannot be copied into a closure that needs its own, and saying so at the clone is the honest place: the alternative is a move-out-of-`Fn` error pointing at generated code the author never wrote.
fn captured_from(
    snippets: &[(&str, &[String])],
    loop_variables: &[String],
    locals: &[String],
    theme: ThemeAccess,
) -> Vec<String> {
    let mut idents: Vec<String> = Vec::new();
    for (s, shadowed) in snippets {
        for id in signal_idents(s, theme) {
            if !shadowed.contains(&id) && !idents.contains(&id) {
                idents.push(id);
            }
        }
    }
    let named: Vec<Option<Vec<String>>> = snippets
        .iter()
        .map(|(s, _)| crate::rust::free_idents(&substitute_reads(s, theme)))
        .collect();
    for var in loop_variables.iter().chain(locals) {
        let used = snippets.iter().zip(&named).any(|((s, shadowed), free)| {
            !shadowed.contains(var)
                && match free {
                    // The expression parsed, so `seat(&desk, id).x` is known not to use a binding called `x` — cloning one would be a compile error in generated code.
                    Some(free) => free.contains(var),
                    // It did not parse (macro tokens, a half-written value). A missed capture is a move out of an `Fn`, which is worse than a clone nobody needed.
                    None => contains_ident(s, var),
                }
        });
        if used && !idents.contains(var) {
            idents.push(var.clone());
        }
    }
    idents
}

/// Snippets read with nothing bound between them and the closure reading them.
pub(super) fn unscoped<'a>(raw_values: &[&'a str]) -> Vec<(&'a str, &'a [String])> {
    raw_values.iter().map(|s| (*s, &[][..])).collect()
}

/// The `let` that gives a closure its own `name`, marked so the source map knows the binding shadows the one it copies.
///
/// `name.clone()`, not [`copy_of`]: a `move` closure the view emits must be `'static`, so a binding that is a reference has to become the value it points at, which is what the method call's auto-deref does.
pub(super) fn clone_statement(name: &str) -> String {
    format!("let {}{name} = {name}.clone();", super::shadow_marker(name))
}

/// A copy of `expr` handed on by value, of exactly its type: `Clone::clone(&x)`, since what takes it declares that type, where `x.clone()` would turn a binding that is a reference into a clone of what it points at.
pub(super) fn copy_of(expr: &str) -> String {
    format!("::core::clone::Clone::clone(&{expr})")
}

/// `closure` behind one `let x = x.clone();` per name and then `copies`, whole `let` statements, inside a block so the whole thing is still an expression; bare when there is nothing to take, since a block holding only the closure is the `unused_braces` rustc warns of in generated code.
fn capture_block(idents: &[String], copies: &[String], closure: String) -> String {
    if idents.is_empty() && copies.is_empty() {
        return closure;
    }
    let prefix: String = idents
        .iter()
        .map(|name| format!("{} ", clone_statement(name)))
        .chain(copies.iter().map(|copy| format!("{copy} ")))
        .collect();
    format!("{{ {prefix}{closure} }}")
}

/// [`capture_block`] for a closure whose body spans lines: the clones go on lines of their own above it at `pad`, so the generated code stays readable and the source map keeps pointing at the right `.rsx` lines.
/// A closure whose captures are cloned before the statement it is handed to rather than in a block around it: rustc checks a closure handed bare after the other arguments, so it learns its parameters' types from them, which a closure inside a block does not.
pub(super) struct Hoisted {
    /// The clone statements, each on a line of its own, for a block around the call.
    pub(super) clones: String,
    /// The `move` closure, taking the clones.
    pub(super) closure: String,
}

impl Hoisted {
    /// `call`, inside a block opening with the clones where there are any.
    pub(super) fn around(&self, call: String, pad: &str) -> String {
        match self.clones.is_empty() {
            true => call,
            false => format!("{pad}{{\n{}{call}\n{pad}}}", self.clones),
        }
    }

    /// `let var = call;`, `call` inside a block opening with the clones where there are any.
    pub(super) fn bound_to(&self, var: &str, call: String, pad: &str) -> String {
        match self.clones.is_empty() {
            true => format!("{pad}let {var} = {call};"),
            false => format!(
                "{pad}let {var} = {{\n{}{pad}    {call}\n{pad}}};",
                self.clones
            ),
        }
    }

    /// The closure inside a block of its own that opens with the clones, for one whose parameters' types nothing after it tells.
    pub(super) fn into_block(self, pad: &str) -> String {
        match self.clones.is_empty() {
            true => self.closure,
            false => format!("{pad}{{\n{}{}\n{pad}}}", self.clones, self.closure),
        }
    }
}

fn capture_block_multiline(
    idents: &[String],
    copies: &[String],
    closure: String,
    pad: &str,
) -> String {
    if idents.is_empty() && copies.is_empty() {
        return closure;
    }
    let mut out = format!("{pad}{{\n");
    for name in idents {
        let _ = writeln!(out, "{pad}    {}", clone_statement(name));
    }
    for copy in copies {
        let _ = writeln!(out, "{pad}    {copy}");
    }
    let _ = write!(out, "{closure}\n{pad}}}");
    out
}

/// Every source marker in `code`: where it is written, where it ends, and how many bytes after it it covers.
fn source_markers(code: &str) -> Vec<(usize, usize, usize)> {
    let mut markers = Vec::new();
    let mut from = 0;
    while let Some(found) = code[from..].find(super::SRC_EXPR_OPEN) {
        let at = from + found;
        let body = at + super::SRC_EXPR_OPEN.len();
        let Some(close) = code[body..].find(super::SRC_EXPR_CLOSE) else {
            break;
        };
        let end = body + close + super::SRC_EXPR_CLOSE.len();
        if let Some(len) = code[body..body + close]
            .split_once(':')
            .and_then(|(_, len)| len.parse().ok())
        {
            markers.push((at, end, len));
        }
        from = end;
    }
    markers
}

/// `code` with each of `places` read through a copy of its own, pushing the `let` that makes each copy onto `copies` once, so a `move` closure takes the copy and leaves the place to every other reader. `marker` is the source marker for the place at a byte offset.
///
/// A marker already in `code` covering text within a place moves onto its copy, where that text still is; one covering more than the place is dropped, since the text it spans changes.
pub(super) fn copy_places(
    code: &str,
    places: &[(usize, usize)],
    marker: impl Fn(usize, &str) -> String,
    copies: &mut Vec<String>,
) -> String {
    let markers = source_markers(code);
    let mut dropped: Vec<(usize, usize)> = Vec::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for &(start, end) in places {
        let place = &code[start..end];
        let binding = format!("__{}", crate::rust::place_text(place).replace('.', "_"));
        let mut copied = place.to_string();
        let mut inner: Vec<(usize, &str)> = Vec::new();
        for &(at, marker_end, len) in &markers {
            let covered = (marker_end, marker_end + len);
            if covered.1 <= start || covered.0 >= end {
                continue;
            }
            dropped.push((at, marker_end));
            if covered.0 >= start && covered.1 <= end {
                inner.push((covered.0 - start, &code[at..marker_end]));
            }
        }
        for (offset, text) in inner.into_iter().rev() {
            copied.insert_str(offset, text);
        }
        let copy = format!("let {binding} = {}{copied}.clone();", marker(start, place));
        if !copies.contains(&copy) {
            copies.push(copy);
        }
        edits.push((start, end, binding));
    }
    edits.extend(
        dropped
            .into_iter()
            .map(|(at, end)| (at, end, String::new())),
    );
    edits.sort_by_key(|&(at, _, _)| at);
    edits.dedup_by_key(|edit| edit.0);
    let mut rewritten = String::with_capacity(code.len());
    let mut done = 0;
    for (at, end, with) in edits {
        rewritten.push_str(&code[done..at]);
        rewritten.push_str(&with);
        done = end;
    }
    rewritten.push_str(&code[done..]);
    rewritten
}

/// The clone statements of a [`Hoisted`] closure, each on a line of its own at `pad`.
fn hoisted_clones(idents: &[String], copies: Vec<String>, pad: &str) -> String {
    idents
        .iter()
        .map(|name| clone_statement(name))
        .chain(copies)
        .map(|line| format!("{pad}{line}\n"))
        .collect()
}

impl ViewGen<'_> {
    /// The one capture rule for a `move` closure the view emits, built from the source `raw_values`: every `$signal` and loop variable they name is cloned in, and every `[logic]` binding and `props` place the closure reads is copied in where [`Self::must_copy_capture`] says moving it would take it from another reader, and moved where nothing else needs it.
    pub(super) fn owning(&self, raw_values: &[&str], closure: &str) -> String {
        self.owning_scoped(&unscoped(raw_values), closure)
    }

    /// [`Self::owning`] for values each read under names of its own, which are not the view's to clone.
    pub(super) fn owning_scoped(&self, snippets: &[(&str, &[String])], closure: &str) -> String {
        let (idents, copies, closure) = self.captures(snippets, closure);
        capture_block(&idents, &copies, closure)
    }

    /// What an attribute hands a prop that takes a value or a reading of one, for `value` worked out as `read`: `read` itself where it is fixed, and otherwise followed as what it reads changes.
    pub(super) fn followed(&self, value: &str, read: &str) -> String {
        match crate::rust::is_fixed_expr(value) {
            true => read.to_string(),
            false => self.owning(&[value], &format!("Reactive::follow(move || {read})")),
        }
    }

    /// [`Self::followed`] for a value that may be absent: the `Option` `read` declares, of a value or of a reading of one.
    pub(super) fn followed_option(&self, value: &str, read: &str) -> String {
        let read = crate::style::declared_option(read.to_string());
        match crate::rust::is_fixed_expr(value) {
            true => read,
            false => self.owning(
                &[value],
                &format!("::telar::__markup::follow_declared(move || {read})"),
            ),
        }
    }

    /// [`Self::followed`] for a value whose absence, an `Option` holding nothing, is its default.
    pub(super) fn followed_or_default(&self, value: &str, read: &str) -> String {
        match crate::rust::is_fixed_expr(value) {
            true => read.to_string(),
            false => {
                let read = crate::style::declared_option(read.to_string());
                self.owning(
                    &[value],
                    &format!("::telar::__markup::follow_or_default(move || {read})"),
                )
            }
        }
    }

    /// [`Self::owning`] for a closure that builds a subtree, from the subtree's scoped `snippets`, with its clones on lines of their own at `pad`.
    pub(super) fn owning_subtree(
        &self,
        snippets: &[ScopedSnippet],
        closure: String,
        pad: &str,
    ) -> String {
        let scoped: Vec<(&str, &[String])> = snippets
            .iter()
            .map(|s| (s.text.as_str(), s.shadowed.as_slice()))
            .collect();
        let (idents, copies, closure) = self.captures(&scoped, &closure);
        capture_block_multiline(&idents, &copies, closure, pad)
    }

    /// [`Self::owning_subtree`] with its clones apart, as lines at `pad` for a block around the call it is handed to, and the closure bare, so the call checks it after the other closures it is handed.
    pub(super) fn owning_hoisted(
        &self,
        snippets: &[ScopedSnippet],
        closure: String,
        pad: &str,
    ) -> Hoisted {
        let scoped: Vec<(&str, &[String])> = snippets
            .iter()
            .map(|s| (s.text.as_str(), s.shadowed.as_slice()))
            .collect();
        let (idents, copies, closure) = self.captures(&scoped, &closure);
        Hoisted {
            clones: hoisted_clones(&idents, copies, pad),
            closure,
        }
    }

    /// [`Self::owning_subtree`] for a closure that runs again and may move what it reads, as the code of a region rebuilt when what it read changes: each name and copy it takes is cloned again where `closure` writes [`RECLONE`], the top of its body, so a move takes that run's own.
    pub(super) fn owning_rerun(
        &self,
        snippets: &[ScopedSnippet],
        closure: String,
        pad: &str,
    ) -> Hoisted {
        let scoped: Vec<(&str, &[String])> = snippets
            .iter()
            .map(|s| (s.text.as_str(), s.shadowed.as_slice()))
            .collect();
        let (idents, copies, closure) = self.captures(&scoped, &closure);
        let taken = idents
            .iter()
            .cloned()
            .chain(copies.iter().filter_map(|copy| {
                let (binding, _) = copy.strip_prefix("let ")?.split_once(" = ")?;
                Some(binding.to_string())
            }));
        let reclone: String = taken
            .map(|name| format!("let {name} = ::core::clone::Clone::clone(&{name}); "))
            .collect();
        Hoisted {
            clones: hoisted_clones(&idents, copies, pad),
            closure: closure.replacen(RECLONE, &reclone, 1),
        }
    }

    /// What a `move` closure reading `snippets` takes in: the names it clones, the `props` places it copies, and the closure reading those copies.
    fn captures(
        &self,
        snippets: &[(&str, &[String])],
        closure: &str,
    ) -> (Vec<String>, Vec<String>, String) {
        let places: Vec<(usize, usize)> = crate::rust::field_places(closure, "props")
            .into_iter()
            .filter(|&(start, end)| {
                self.must_copy_capture(
                    self.reads
                        .place(&crate::rust::place_text(&closure[start..end])),
                )
            })
            .collect();
        let mut copies = Vec::new();
        let closure = copy_places(closure, &places, |_, _| String::new(), &mut copies);
        let mut names = self.captured_names(snippets);
        // The previewed component's calls log into the preview's action log, which no snippet of the markup names.
        let logged = format!(".__preview_actions(&{})", crate::preview::ACTIONS);
        if closure.contains(&logged) && !names.iter().any(|name| name == crate::preview::ACTIONS) {
            names.push(crate::preview::ACTIONS.to_string());
        }
        (names, copies, closure)
    }

    /// `written`, the emitted form of `expr`, taken by value when `expr` names a `[logic]` binding, a binding the view makes (a loop variable, an `if let` or arm binding, which [`ViewReads`](super::ViewReads) does not count, so each is one reader of its own, or what a placed view is handed), or a `props` place: a [`copy_of`] it where [`Self::must_copy_capture`] says moving it would take it from another reader or from the next run of a rebuilding region, itself where it can be moved. `None` for an expression that names no binding to take.
    pub(super) fn by_value(&self, expr: &str, written: String) -> Option<String> {
        let readers = if self.is_local(expr) {
            self.reads.local(expr)
        } else if self.loop_variables.iter().any(|bound| bound == expr) {
            self.placed_params
                .iter()
                .rev()
                .find(|(param, _)| param == expr)
                .map_or(1, |(_, readers)| *readers)
        } else if crate::rust::field_places(expr, "props") == [(0, expr.len())] {
            self.reads.place(&crate::rust::place_text(expr))
        } else {
            return None;
        };
        Some(match self.must_copy_capture(readers) {
            true => copy_of(&written),
            false => written,
        })
    }

    /// The bindings a `move` closure reading `snippets` clones in: every `$signal` and loop variable they name, and every `[logic]` binding moving would take from another reader. `props` is not one: its places are copied one by one.
    pub(super) fn captured_names(&self, snippets: &[(&str, &[String])]) -> Vec<String> {
        let locals: Vec<String> = self
            .locals
            .iter()
            .filter(|local| *local != "props" && self.must_copy_capture(self.reads.local(local)))
            .cloned()
            .collect();
        captured_from(snippets, &self.loop_variables, &locals, self.theme_access)
    }
}
/// One raw source snippet of a subtree, with the names bound between it and the top of that subtree — a view `let` above it, an enclosing loop or arm pattern, the wrapping closure's own parameters.
///
/// Those names belong to the closure being wrapped, so an identifier a snippet shares with one of them is a reference to what the closure itself declares and not a capture to clone in from outside.
pub(super) struct ScopedSnippet {
    text: String,
    shadowed: Vec<String>,
}

impl ScopedSnippet {
    fn new(text: String, scope: &[String]) -> Self {
        Self {
            text,
            shadowed: scope.to_vec(),
        }
    }

    /// `text` read inside what binds `scope`.
    pub(super) fn within(text: &str, scope: &[String]) -> Self {
        Self::new(text.to_string(), scope)
    }

    /// Whether the snippet names `name`, bound where the snippet stands or not.
    pub(super) fn names(&self, name: &str) -> bool {
        contains_ident(&self.text, name)
    }

    /// `text` read with nothing bound between it and the closure reading it.
    pub(super) fn unscoped(text: &str) -> Self {
        Self::new(text.to_string(), &[])
    }
}

/// What `value`, read as text, reads: the holes of a string, or the whole of an expression.
pub(super) fn read_as_text(value: &Value) -> Vec<String> {
    match value {
        Value::Quoted(text) => parse_interpolation(text)
            .into_iter()
            .filter_map(|segment| match segment {
                Segment::Expr { text, .. } => Some(text),
                Segment::Literal(_) => None,
            })
            .collect(),
        value => vec![value.text().to_string()],
    }
}

/// Every raw source snippet a subtree contains, still carrying its `$` sigils — attribute values, text content, control-flow conditions and verbatim `let`s.
///
/// Collected so a `move` closure wrapping that subtree ([`ViewGen::owning_subtree`]) takes what it reads without moving it out of the surrounding view, and so [`ViewReads`](super::ViewReads) can count who reads what. Every emitter that puts view markup inside a `move` closure needs this: a reactive `if`/`for` branch, a `lazy` block and a component's `Children` recipe alike.
pub(super) fn subtree_snippets(nodes: &[ViewNode], classes: &[StyleClass]) -> Vec<String> {
    scoped_snippets(nodes, &[], classes)
        .into_iter()
        .map(|s| s.text)
        .collect()
}

/// The same walk, keeping what each snippet is read against. `bound` seeds the scope with the names the wrapping closure's parameters introduce — a `for`'s pattern, a `match` arm's — which sit inside it exactly as a view `let` does.
pub(super) fn scoped_snippets(
    nodes: &[ViewNode],
    bound: &[String],
    classes: &[StyleClass],
) -> Vec<ScopedSnippet> {
    let mut out = Vec::new();
    collect_snippets(nodes, &mut bound.to_vec(), &mut out, classes);
    out
}

fn collect_snippets(
    nodes: &[ViewNode],
    scope: &mut Vec<String>,
    out: &mut Vec<ScopedSnippet>,
    classes: &[StyleClass],
) {
    for node in nodes {
        let depth = scope.len();
        if !matches!(node, ViewNode::Element(_))
            && let Some(pattern) = super::component::block_binding(node)
        {
            scope.extend(pattern_idents(pattern));
        }
        match node {
            ViewNode::Element(el) => {
                // Only the `{…}` holes are source. Pushing the whole string made `syn` lex prose, where an `I"` or a stray exponent is a hard lexer error inside a proc macro rather than a `Result`.
                if let Some(content) = &el.content {
                    for segment in parse_interpolation(content) {
                        if let Segment::Expr { text, .. } = segment {
                            out.push(ScopedSnippet::new(text, scope));
                        }
                    }
                }
                let binding = super::component::template_binding(el);
                if let Some(pattern) = binding {
                    scope.extend(pattern_idents(pattern));
                }
                for attr in &el.attributes {
                    if binding.is_some() && attr.key == crate::registry::WITH_ATTR {
                        continue;
                    }
                    // A quoted value is data, handed through as a string literal with no `$` substitution. Scanning it made a doc string mentioning `$x` clone a binding called `x` that the file never had.
                    if !attr.value.is_quoted() {
                        out.push(ScopedSnippet::new(attr.value.text().to_string(), scope));
                    }
                }
                // A class's properties are written into the element where it is built, so what they read is read there as an attribute is.
                let from_classes: Vec<(&str, &str)> = el
                    .classes
                    .iter()
                    .filter_map(|name| classes.iter().find(|class| class.name == *name))
                    .flat_map(|class| &class.props)
                    .filter(|prop| !el.attributes.iter().any(|attr| attr.key == prop.key))
                    .filter(|prop| !prop.value.starts_with('"'))
                    .map(|prop| (prop.key.as_str(), prop.value.as_str()))
                    .collect();
                for (_, value) in &from_classes {
                    out.push(ScopedSnippet::new(value.to_string(), scope));
                }
                // Each state of a box is a paint closure of its own laid over the base paint, so the base paint has a reader more per state.
                for _ in 0..box_states(el) {
                    for attr in el
                        .attributes
                        .iter()
                        .filter(|a| is_paint_key(&a.key) || a.key == "surface")
                    {
                        out.push(ScopedSnippet::new(attr.value.text().to_string(), scope));
                    }
                    for (_, value) in from_classes.iter().filter(|(key, _)| is_paint_key(key)) {
                        out.push(ScopedSnippet::new(value.to_string(), scope));
                    }
                }
                // A placeholder's positional expression parses as a flag, whose key is the source a rebuilding closure around it has to clone in.
                if matches!(el.tag.as_str(), "children" | "outlet") {
                    for operand in el.attributes.iter().filter(|a| a.value.is_flag()) {
                        out.push(ScopedSnippet::new(operand.key.clone(), scope));
                    }
                }
                collect_snippets(&el.children, scope, out, classes);
            }
            ViewNode::IfBlock(block) => {
                out.push(ScopedSnippet::new(block.condition.clone(), scope));
                scope.extend(if_let_bindings(&block.condition));
                collect_snippets(&block.then_branch, scope, out, classes);
                // The branches are separate blocks: a `let` in one is not in scope in the other.
                scope.truncate(depth);
                if let Some(else_branch) = &block.else_branch {
                    collect_snippets(else_branch, scope, out, classes);
                }
            }
            ViewNode::ForBlock(block) => {
                out.push(ScopedSnippet::new(block.iterable.clone(), scope));
                let pattern = pattern_idents(&block.pattern);
                if let Some(key) = &block.key_expr {
                    let keyed: Vec<String> = scope.iter().chain(&pattern).cloned().collect();
                    out.push(ScopedSnippet::new(key.clone(), &keyed));
                }
                // The gap is emitted as an argument to the list constructor, outside the item closure the pattern belongs to.
                if let Some(gap) = &block.gap_expr {
                    out.push(ScopedSnippet::new(gap.clone(), scope));
                }
                // A closure of its own reads the items again, to say what each copies.
                let copies = block
                    .virtual_clause
                    .as_ref()
                    .and_then(|clause| clause.copies.as_ref());
                if let Some(copies) = copies {
                    out.push(ScopedSnippet::new(block.iterable.clone(), scope));
                    let held: Vec<String> = scope.iter().chain(&pattern).cloned().collect();
                    let read = read_as_text(copies).into_iter();
                    out.extend(read.map(|read| ScopedSnippet::new(read, &held)));
                }
                scope.extend(pattern);
                collect_snippets(&block.body, scope, out, classes);
            }
            ViewNode::MatchBlock(block) => {
                out.push(ScopedSnippet::new(block.scrutinee.clone(), scope));
                if let Some(key) = &block.key_expr {
                    let mut keyed = scope.clone();
                    keyed.extend(block.binding.clone());
                    out.push(ScopedSnippet::new(key.clone(), &keyed));
                }
                for arm in &block.arms {
                    scope.extend(pattern_idents(&arm.pattern));
                    collect_snippets(&arm.body, scope, out, classes);
                    scope.truncate(depth);
                }
            }
            ViewNode::Placement(placement) => {
                for (arg, _) in &placement.args {
                    out.push(ScopedSnippet::new(arg.clone(), scope));
                }
                scope.extend(placement.params.iter().map(|param| param.name.clone()));
                collect_snippets(&placement.body, scope, out, classes);
            }
            ViewNode::LetStmt(stmt) => {
                out.push(ScopedSnippet::new(stmt.source.clone(), scope));
                scope.extend(let_bound_names(&stmt.source));
            }
            ViewNode::Comment(_) => {}
        }
        // A view `let` stays in scope for the siblings after it; every other node closes the block it opened.
        if !matches!(node, ViewNode::LetStmt(_)) {
            scope.truncate(depth);
        }
    }
}

/// How many state paints a `box`, `row`, `col` or `grid` swaps its base paint for.
fn box_states(el: &telar_parser::Element) -> usize {
    match el.tag.as_str() {
        "box" | "row" | "col" | "grid" => el
            .attributes
            .iter()
            .filter(|a| {
                matches!(
                    a.key.as_str(),
                    "hover_style" | "active_style" | "disabled_style"
                )
            })
            .count(),
        _ => 0,
    }
}

/// The names a view `let` binds, falling back to a scan of its pattern text when the statement does not parse — half-written mid-keystroke, or holding macro tokens.
fn let_bound_names(source: &str) -> Vec<String> {
    crate::rust::let_bindings(source).unwrap_or_else(|| {
        source
            .trim()
            .strip_prefix("let ")
            .and_then(|rest| rest.split('=').next())
            .map(pattern_idents)
            .unwrap_or_default()
    })
}

/// Assembles a `&[(pos, color)]` gradient stops expression from the resolved `from`, `to`, and optional `mid`/`mid_pos` values. Keys that contribute to a container's paint (`RectStyle`) rather than its layout. Used to pick which class props to merge into an element's paint attributes.
pub(crate) fn is_paint_key(key: &str) -> bool {
    matches!(
        key,
        "fill" | "stroke" | "stroke_width" | "radius" | "opacity" | "backdrop_blur"
    ) || key.starts_with("shadow")
        || is_side_key(key)
        || is_corner_key(key)
}

/// A name for one side of the border — `stroke_width_bottom`, `stroke_width_x`, `stroke_width_end`.
pub(super) fn is_side_key(key: &str) -> bool {
    key.strip_prefix("stroke_width_")
        .is_some_and(|s| crate::edges::side_target(s).is_some())
}

/// A name for one corner, or one edge's pair of them — `radius_top_left`, `radius_top`, `radius_start`.
pub(super) fn is_corner_key(key: &str) -> bool {
    key.strip_prefix("radius_")
        .is_some_and(|s| crate::edges::corner_target(s).is_some())
}

/// Writes a styled widget's `transition(…)` prelude into its construction block: `compile_error!` lines for any diagnostics, then the hoisted `let __transition_N = motion::Animated::new(...)` handles. Both are emitted before the widget constructor so the animation handles are in scope for the closures that capture them, and the block runs once per instance (F7) so the animations persist across `view()` re-runs.
pub(super) fn emit_transition_prelude(
    code: &mut String,
    inner_pad: &str,
    errors: &[String],
    hoists: &[String],
) {
    for e in errors {
        let _ = writeln!(code, "{inner_pad}compile_error!({e:?});");
    }
    for h in hoists {
        let _ = writeln!(code, "{inner_pad}{h}");
    }
}

/// Whether any paint attribute is present, so a plain `col`/`row` must upgrade to a `StyledContainer`.
pub(super) fn has_paint(pattrs: &[Attr]) -> bool {
    pattrs.iter().any(|a| {
        matches!(
            a.key.as_str(),
            "fill" | "stroke" | "radius" | "opacity" | "blend" | "backdrop_blur"
        ) || a.key.starts_with("shadow")
            // A corner counts the way `radius` does; a side does not, the way `stroke_width` does not.
            || is_corner_key(&a.key)
    })
}

/// Builds a `RectStyle { … }` or shorthand expression from the resolved fill, stroke, shadow, and radius values. Mirrors the branching logic shared by `emit_box` and `emit_canvas_rect`.
pub(super) fn build_rect_style(
    gradient: Option<String>,
    solid_fill: Option<String>,
    stroke: Option<String>,
    border_widths: String,
    shadow: Option<String>,
    radius: &str,
) -> String {
    if shadow.is_some() || stroke.is_some() || gradient.is_some() {
        let fill_s = gradient
            .map(|g| format!("Some({g})"))
            .or_else(|| solid_fill.map(|f| format!("Some(Paint::Solid({f}))")))
            .unwrap_or_else(|| "None".to_string());
        let border_s = match stroke {
            Some(s) => {
                format!("Some(Border::new(Paint::Solid({s}), {border_widths}))")
            }
            None => "None".to_string(),
        };
        let shadow_s = shadow.unwrap_or_else(|| "None".to_string());
        format!(
            "RectStyle {{ fill: {fill_s}, border: {border_s}, shadow: {shadow_s}, radius: {radius} }}"
        )
    } else {
        match solid_fill {
            Some(f) => format!("RectStyle::default().with_fill({f}).with_radius({radius})"),
            // A corner with nothing painted inside it still shapes what is drawn round the box: its focus ring, and what a caller's surface paints.
            None if radius != "BorderRadius::zero()" => {
                format!("RectStyle::default().with_radius({radius})")
            }
            None => "RectStyle::default()".to_string(),
        }
    }
}

/// Every name a view `let` anywhere in `nodes` binds, whatever block it is in scope for.
pub(crate) fn view_let_names(nodes: &[ViewNode]) -> Vec<String> {
    let mut names = Vec::new();
    for node in nodes {
        match node {
            ViewNode::Element(el) => names.extend(view_let_names(&el.children)),
            ViewNode::IfBlock(block) => {
                names.extend(view_let_names(&block.then_branch));
                names.extend(
                    block
                        .else_branch
                        .as_deref()
                        .map(view_let_names)
                        .unwrap_or_default(),
                );
            }
            ViewNode::ForBlock(block) => names.extend(view_let_names(&block.body)),
            ViewNode::MatchBlock(block) => {
                names.extend(block.arms.iter().flat_map(|arm| view_let_names(&arm.body)));
            }
            ViewNode::Placement(placement) => names.extend(view_let_names(&placement.body)),
            ViewNode::LetStmt(stmt) => names.extend(let_bound_names(&stmt.source)),
            ViewNode::Comment(_) => {}
        }
    }
    names
}

/// Whether `s` reads its box's own text through `$text`.
pub(crate) fn reads_box_text(s: &str) -> bool {
    dollar_spans(s).any(|(marker, end)| &s[marker + 1..end] == BOX_TEXT)
}

/// Where [`ViewGen::owning_rerun`] puts the clones a run of its closure takes.
pub(super) const RECLONE: &str = "/*rerun-clones*/";

/// The signal an attribute that writes one (`value:`, `track_rect:`, `track_focus_id:`, `rows:`, `track_view_progress:`) is handed, written bare, or the `compile_error!` refusing a `$`: a `$` reads a signal, and what is written to is the signal itself.
pub(super) fn written_handle(key: &str, value: &str) -> Result<String, String> {
    let value = value.trim();
    match value.strip_prefix('$') {
        Some(name) => Err(format!(
            "`{key}:{value}` reads `{name}`, and `{key}` writes to the signal itself: write it bare, as `{key}:{name}`"
        )),
        None => Ok(value.to_string()),
    }
}

/// How a flag was written on an element: not at all, bare, or with the condition it holds under, worked out as the element is built.
pub(super) enum Flag {
    Unset,
    Set,
    When(String),
}

impl Flag {
    /// `call`, chained where the flag holds.
    pub(super) fn chained(&self, call: &str) -> String {
        match self {
            Self::Unset => String::new(),
            Self::Set => call.to_string(),
            Self::When(condition) => {
                format!(".declaring_if(bool::then_some({condition}, ()), |__s, ()| __s{call})")
            }
        }
    }

    /// `holds` where the flag holds and `otherwise` where it does not, each an expression of one type. Under a condition it is a bare `match`, which a statement or a method call has to stand in parentheses.
    pub(super) fn either(&self, holds: String, otherwise: String) -> String {
        match self {
            Self::Unset => otherwise,
            Self::Set => holds,
            Self::When(condition) => {
                format!("match {condition} {{ true => {holds}, false => {otherwise} }}")
            }
        }
    }

    pub(super) fn is_written(&self) -> bool {
        !matches!(self, Self::Unset)
    }

    /// Whether it holds however the element is built, which is what two flags contradicting each other must both do.
    pub(super) fn always_holds(&self) -> bool {
        matches!(self, Self::Set)
    }
}

impl ViewGen<'_> {
    /// The flag `key` on `el`. A value it cannot take is reported by the value check, and leaves it unset here.
    pub(super) fn flag(&self, el: &Element, key: &str) -> Flag {
        let Some(attr) = el.attributes.iter().find(|a| a.key == key) else {
            return Flag::Unset;
        };
        match crate::style::keyword_or_expression(
            key,
            attr.value.text(),
            crate::registry::FLAG_VALUES,
            self.theme_access,
        ) {
            Ok(crate::style::Spelled::Keyword(_)) => Flag::Set,
            Ok(crate::style::Spelled::Expression(condition)) => Flag::When(condition),
            Err(_) => Flag::Unset,
        }
    }
}

/// The lines that write `id`, an `Option` of an id read off a widget just built, into the signal `track_focus_id:`, `track_node_id:` or `track_viewport:` names, and withdraw it with the widget: an id outliving its widget would name something no longer there. Shared by every tag that takes one, so a field and a box publish theirs alike.
pub(super) fn publish_id(target: &str, id: &str, pad: &str) -> String {
    // Withdrawn only while it is still this build's: a widget built again, as a tooltip builds what it wraps, may publish before the build it replaces is cleaned up.
    format!(
        "{pad}let {target} = {target}.clone();\n\
         {pad}let __id = {id};\n\
         {pad}{target}.set(__id.clone());\n\
         {pad}on_cleanup(move || if {target}.peek() == __id {{ {target}.set(None); }});\n"
    )
}

/// What an `if let` condition's pattern binds for its `then` branch; nothing for a plain condition.
fn if_let_bindings(condition: &str) -> Vec<String> {
    condition
        .trim()
        .strip_prefix("let ")
        .and_then(|rest| rest.split_once(" = "))
        .map(|(pattern, _)| pattern_idents(pattern))
        .unwrap_or_default()
}
