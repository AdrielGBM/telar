//! What a compiler error in generated code means for the markup, when it lands on Rust the transpiler wrote for a tag or for a glob import.
//!
//! An unknown tag reaches rustc as an unresolved function and an unresolved `<Name>Props`, and a tag two crates export as an ambiguous glob import. Both read as complaints about Rust the author never wrote. `cargo telar check`, the `cargo telar dev` loop and the editor all rewrite them through here, so the three cannot word one tag error differently.
//!
//! The recognizer reads the generated line back in the shape [`crate::view`] emits it, through the same [`props_type`] and [`glob_import`], so the two cannot drift apart without a test noticing.

use telar_project::PreludeEntry;
use telar_project::naming::to_pascal_case;

use crate::view::props_type;

/// The line, without its newline, that brings `path`'s items into every generated component file.
pub(crate) fn glob_import(path: &str) -> String {
    format!("#[allow(unused_imports)] use {path}::*;")
}

/// The line, without its newline, that brings into scope the traits whose methods generated code calls on a value handed to an attribute.
pub(crate) const MARKUP_TRAITS: &str =
    "#[allow(unused_imports)] use ::telar::__markup::{DeclaringIf as _, HandsItself as _};";

/// What the generated Rust under a span was written for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratedSite<'a> {
    /// A component call. `tag` is spelled as the author wrote it; `name` is the identifier under the span — the tag's own last segment, its `Props` type, a module segment of a path tag, or the sink a call inside markup is handed to; `holder` is the tag whose content holds a call inside markup, where it is found.
    Tag {
        /// The component tag as the author spelled it.
        tag: &'a str,
        /// The identifier under the span.
        name: &'a str,
        /// The tag whose content holds the call, when the call is inside markup.
        holder: Option<&'a str>,
    },
    /// One of the glob imports every component file opens with: `telar`, a `[telar] prelude` entry, or `crate`.
    Glob(&'a str),
}

/// What the generated line holding `generated[start..end]` was written for, or `None` when it is neither a component call nor a glob import, or the span misses the call's tag, its `Props` type and, for a call inside markup, the sink it is handed to.
pub fn generated_site(generated: &str, start: usize, end: usize) -> Option<GeneratedSite<'_>> {
    if start > end || !generated.is_char_boundary(start) || !generated.is_char_boundary(end) {
        return None;
    }
    let line_start = generated[..start].rfind('\n').map_or(0, |at| at + 1);
    let line_end = generated[start..]
        .find('\n')
        .map_or(generated.len(), |at| start + at);
    let line = &generated[line_start..line_end];
    if let Some(path) = glob_path(line.trim()) {
        return Some(GeneratedSite::Glob(path));
    }
    let call = line_call(line)?;
    let within = |at: usize, len: usize| start >= at && end <= at + len;
    let covered = [call.tag, call.props, call.sink]
        .into_iter()
        .flatten()
        .any(|(at, len)| within(line_start + at, len));
    if !covered {
        return None;
    }
    let (tag_at, tag_len) = call.tag?;
    let holder = call
        .sink
        .and_then(|_| holder_of(generated, line_start, line.len() - line.trim_start().len()));
    Some(GeneratedSite::Tag {
        tag: &generated[line_start + tag_at..line_start + tag_at + tag_len],
        name: identifier_at(generated, start)?,
        holder,
    })
}

/// How a component call inside a prop's content written as markup opens its line: with no keys of its own, and with some.
const MARKUP_CALLS: [&str; 2] = [
    "::telar::__markup::MarkupCall::call(__m, ",
    "::telar::__markup::MarkupCallKeys::call_with_keys(__m, ",
];

/// The sink a call inside markup is handed to, the first argument of its line.
const SINK: &str = "__m";

/// Where the parts of a generated component call stand on its line, as byte offset and length: its tag, its `Props` type, and the sink it is handed to for a call inside markup.
struct LineCall {
    tag: Option<(usize, usize)>,
    props: Option<(usize, usize)>,
    sink: Option<(usize, usize)>,
}

/// The component call `line` is, in any shape [`crate::view`] writes one: `let x = tag(TagProps::props()…)`, `tag(TagProps::props()…)`, or, inside markup, `::telar::__markup::MarkupCall::call(__m, TagProps::props()…, tag)?;` and `::telar::__markup::MarkupCallKeys::call_with_keys(__m, TagProps::props()…, tag, keys`.
fn line_call(line: &str) -> Option<LineCall> {
    let body = line.trim_start();
    let body_at = line.len() - body.len();
    if let Some((opening, call)) = MARKUP_CALLS
        .iter()
        .find_map(|opening| Some((opening, body.strip_prefix(opening)?)))
    {
        return markup_line_call(
            call,
            body_at + opening.len(),
            body_at + opening.len() - ", ".len() - SINK.len(),
        );
    }
    let (call, call_at) = match body.strip_prefix("let ") {
        Some(binding) => {
            let (_, call) = binding.split_once(" = ")?;
            (call, body_at + (body.len() - call.len()))
        }
        None => (body, body_at),
    };
    let (tag, after_tag) = call.split_once('(')?;
    if !is_path(tag) {
        return None;
    }
    let props = props_type(tag);
    if !after_tag.starts_with(&format!("{props}::props()")) {
        return None;
    }
    Some(LineCall {
        tag: Some((call_at, tag.len())),
        props: Some((call_at + tag.len() + 1, props.len())),
        sink: None,
    })
}

/// [`line_call`] on a call inside markup, whose text after its opening is `call`, starting at `call_at`, the sink it is handed to at `sink_at`.
fn markup_line_call(call: &str, call_at: usize, sink_at: usize) -> Option<LineCall> {
    let head = match call.strip_suffix(")?;") {
        Some(head) => head,
        None => {
            let keys = call
                .rfind(", move |")
                .or_else(|| call.strip_suffix(", {").map(str::len))?;
            &call[..keys]
        }
    };
    let (props_arg, tag) = head.rsplit_once(", ")?;
    let props_in = props_arg.len() - props_arg.trim_start_matches(IN_FLOW).len();
    let (props, _) = props_arg[props_in..].split_once("::props()")?;
    if !is_path(tag) || props_type(tag) != props {
        return None;
    }
    Some(LineCall {
        tag: Some((call_at + head.len() - tag.len(), tag.len())),
        props: Some((call_at + props_in, props.len())),
        sink: Some((sink_at, SINK.len())),
    })
}

/// What wraps the props of a call that places the item its component returns.
const IN_FLOW: &str = "::telar::__markup::in_flow(";

/// The tag whose content holds the line of markup at `line_start`, indented by `indent`: the call handed the recipe the line is written in.
///
/// The emitter indents what a block holds deeper than the line opening the block, so the lines holding this one are those opening a block indented less than every such line between them and it; the nearest of them binding a recipe, `let __recipe_<prop> = ::telar::__markup::markup(`, is the recipe, and the first line after it at its indent handing it on is its call.
fn holder_of(generated: &str, line_start: usize, indent: usize) -> Option<&str> {
    let mut limit = indent;
    let mut at = line_start;
    let recipe = loop {
        let before = generated[..at.checked_sub(1)?]
            .rfind('\n')
            .map_or(0, |at| at + 1);
        let line = &generated[before..at - 1];
        at = before;
        let body = line.trim();
        let depth = line.len() - line.trim_start().len();
        // A closure written in one line is emitted unindented, so only a line opening a block can hold this one.
        if depth >= limit || !body.ends_with(['{', '(', '[']) {
            continue;
        }
        limit = depth;
        if let Some(binding) = body
            .strip_prefix("let ")
            .and_then(|rest| rest.strip_suffix(" = ::telar::__markup::markup("))
            .filter(|binding| binding.starts_with("__recipe_"))
        {
            break (before, depth, binding);
        }
    };
    let (recipe_at, depth, binding) = recipe;
    let handed = format!("({binding})");
    generated[recipe_at..]
        .lines()
        .skip(1)
        .filter(|line| line.len() - line.trim_start().len() == depth)
        .find(|line| line.contains(&handed))
        .and_then(|line| {
            let (tag_at, tag_len) = line_call(line)?.tag?;
            let line_at = line.as_ptr() as usize - generated.as_ptr() as usize;
            Some(&generated[line_at + tag_at..line_at + tag_at + tag_len])
        })
}

/// A compiler error `code` at `site`, whose message rustc gave as `message`, said about the markup, or `None` when it is not one a tag explains.
///
/// E0425 (the call, or the component a call inside markup hands its sink) and E0433 (its `Props` path, or a path tag's module) are how an unresolved tag arrives. E0412 never does: the call names `Props` in expression position only. E0659 is a tag two glob imports provide, and `candidates` are the paths of those imports in rustc's order; with fewer than two there is nothing to name and rustc's own wording stands. E0277 is content refusing a call inside markup, which says so of the call's props, "`ButtonProps` is no row of … whose rows are keyed by `u32`", said here of the tag and of the tag whose content holds it.
pub fn tag_error_message(
    code: &str,
    site: &GeneratedSite<'_>,
    message: &str,
    prelude: &[PreludeEntry],
    candidates: &[String],
) -> Option<String> {
    let GeneratedSite::Tag { tag, name, holder } = site else {
        return None;
    };
    match code {
        "E0425" | "E0433" => Some(unknown_tag(tag, prelude)),
        "E0659" => match candidates {
            [first, second, ..] => Some(clashing_tag(tag, name, first, second)),
            _ => None,
        },
        "E0277" => refused_by_holder(tag, (*holder)?, message),
        _ => None,
    }
}

/// `message`, rustc's "`<Props>` is no <what> of <holders>[ whose <rest>]" for the props of a call to `tag` that the content of `holder` refuses, said of the two tags.
fn refused_by_holder(tag: &str, holder: &str, message: &str) -> Option<String> {
    let (subject, said) = message.strip_prefix('`')?.split_once('`')?;
    let props = props_type(tag);
    if type_name(subject) != type_name(&props) {
        return None;
    }
    let (what, holders) = said.strip_prefix(" is no ")?.split_once(" of ")?;
    let rest = holders
        .split_once(" whose ")
        .map_or(String::new(), |(_, rest)| format!(" whose {rest}"));
    Some(format!(
        "{} is no {what} of {}{rest}",
        with_article(tag),
        with_article(holder)
    ))
}

/// The name of the type `path` spells, without its module or its generic arguments.
fn type_name(path: &str) -> &str {
    let path = path.split('<').next().unwrap_or(path);
    path.rsplit("::").next().unwrap_or(path)
}

/// `tag` as a sentence names one: "a `button`", "an `item`".
fn with_article(tag: &str) -> String {
    let name = tag.rsplit("::").next().unwrap_or(tag);
    let article = match name.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    };
    format!("{article} `{tag}`")
}

/// The byte columns `tag` covers on the `.rsx` line that opens with it, so a rewritten error can underline the tag itself rather than the Rust it became.
pub fn tag_columns(rsx_line: &str, tag: &str) -> Option<(usize, usize)> {
    let body = rsx_line.trim_start();
    let rest = body.strip_prefix(tag)?;
    if rest
        .chars()
        .next()
        .is_some_and(|c| c == ':' || is_identifier_char(c))
    {
        return None;
    }
    let at = rsx_line.len() - body.len();
    Some((at, at + tag.len()))
}

fn unknown_tag(tag: &str, prelude: &[PreludeEntry]) -> String {
    let entries = match prelude {
        [] => "this package declares none".to_string(),
        entries => entries
            .iter()
            .map(|entry| format!("`{entry}`"))
            .collect::<Vec<_>>()
            .join(", "),
    };
    format!(
        "unknown tag `{tag}`: not a built-in, not a `.rsx` in this package, and not exported by any `[telar] prelude` entry ({entries}); a tag is a function and its props type, here `{tag}` and `{}`, and both have to be in scope",
        props_type(tag)
    )
}

/// The `use` that settles the clash. A bare tag is two names, the function and its `Props`, and both are ambiguous, so importing only the one rustc stopped at first would leave the other failing. A path tag clashes on its module, which one name settles.
fn clashing_tag(tag: &str, name: &str, first: &str, second: &str) -> String {
    let pick = match tag.contains("::") {
        true => name.to_string(),
        false => format!("{{{tag}, {}Props}}", to_pascal_case(tag)),
    };
    format!(
        "tag `{tag}` is exported by both `{first}` and `{second}`; pick one with `use {first}::{pick};` in `[logic]`"
    )
}

fn glob_path(line: &str) -> Option<&str> {
    let path = line
        .strip_prefix("#[allow(unused_imports)] use ")?
        .strip_suffix("::*;")?;
    (is_path(path) && glob_import(path) == line).then_some(path)
}

fn is_path(text: &str) -> bool {
    !text.is_empty() && text.split("::").all(is_identifier)
}

fn is_identifier(segment: &str) -> bool {
    segment
        .chars()
        .next()
        .is_some_and(|first| first == '_' || first.is_alphabetic())
        && segment.chars().all(is_identifier_char)
}

fn is_identifier_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// The identifier `text[at]` falls inside.
fn identifier_at(text: &str, at: usize) -> Option<&str> {
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_identifier_char(*c))
        .last()
        .map_or(at, |(index, _)| index);
    let end = text[at..]
        .char_indices()
        .find(|(_, c)| !is_identifier_char(*c))
        .map_or(text.len(), |(index, _)| at + index);
    (start < end).then(|| &text[start..end])
}

#[cfg(test)]
#[path = "tag_errors.test.rs"]
mod tests;
