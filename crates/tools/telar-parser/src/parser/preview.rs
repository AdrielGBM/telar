//! The trailing preview sections: an optional `[previews …]` meta section with its prose, then `[preview "Name" …]` variants, each optionally followed by a `[play]` zone. A variant's body is the following `Section::View` markup, parsed with the same view machinery as `[view]`.

use std::ops::Range;

use super::header::{closing_paren, value_end};
use super::view::{TokenForm, header_token, read_colon_value, read_string};
use super::{Parser, split_once_colon};
use crate::ast::*;
use crate::error::ParseError;
use crate::lexer::{HeaderRest, Line, Section, strip_preview_header, strip_previews_header};
use crate::text::Braces;

impl Parser {
    pub(super) fn parse_previews_meta(&mut self) -> Result<Option<PreviewsMeta>, ParseError> {
        self.skip_blank_view_lines();
        let Some(line) = self
            .lines
            .get(self.pos)
            .filter(|l| l.section == Section::Previews)
        else {
            return Ok(None);
        };
        let header_line = line.number;
        let header = read_header(line, strip_previews_header)?;
        if header.args.is_some() || header.controls.is_some() {
            return Err(ParseError {
                message: "`signals(…)`, `args(…)` and `controls(…)` declare one variant's args, so they belong on a `[preview]` header".into(),
                line: header_line,
            });
        }
        self.pos += 1;
        let (body, _) = self.take_verbatim(|l| l.section == Section::Prose);
        Ok(Some(PreviewsMeta {
            title: header.name,
            options: header.options,
            body,
            line: header_line,
        }))
    }

    pub(super) fn parse_previews(&mut self) -> Result<Vec<Preview>, ParseError> {
        let mut previews = Vec::new();
        loop {
            self.skip_blank_view_lines();
            let Some(line) = self
                .lines
                .get(self.pos)
                .filter(|l| l.section == Section::Preview)
            else {
                break;
            };
            let header_line = line.number;
            let header = read_header(line, strip_preview_header)?;
            let name = header.name.ok_or_else(|| ParseError {
                message: "preview needs a quoted name, e.g. `[preview \"My preview\"]`".into(),
                line: header_line,
            })?;
            self.pos += 1;
            let body = self.parse_preview_body()?;
            let play = self.parse_play();
            previews.push(Preview {
                name,
                options: header.options,
                args: header.args.unwrap_or_default(),
                controls: header.controls.unwrap_or_default(),
                body,
                play,
                line: header_line,
            });
        }
        Ok(previews)
    }

    /// Collects one preview's body: the `Section::View` markup at its own base indentation, stopping at the next header or EOF.
    fn parse_preview_body(&mut self) -> Result<Vec<ViewNode>, ParseError> {
        self.skip_blank_view_lines();
        let base = match self.lines.get(self.pos) {
            Some(l) if l.section == Section::View && !l.is_blank() => l.indent,
            _ => return Ok(Vec::new()),
        };
        self.parse_view_nodes(base)
    }

    /// The `[play]` zone right after a preview's body, if one is written there.
    fn parse_play(&mut self) -> Option<PlayZone> {
        self.skip_blank_view_lines();
        let line = self
            .lines
            .get(self.pos)
            .filter(|l| l.is_play_header())?
            .number;
        self.pos += 1;
        let (source, start_line) =
            self.take_verbatim(|l| l.section == Section::Play && !l.is_play_header());
        Some(PlayZone {
            source,
            line,
            start_line,
        })
    }

    /// Refuses the first line no section took, which would otherwise vanish without a word.
    pub(super) fn reject_what_is_left(&self) -> Result<(), ParseError> {
        let Some(line) = self.lines[self.pos..].iter().find(|l| !l.is_blank()) else {
            return Ok(());
        };
        let message = match line.section {
            Section::Unknown | Section::Logic => {
                "`[logic]` opens the file: write it once, before `[style]` and `[view]`"
            }
            Section::Style => "`[style]` is written once, after `[logic]` and before `[view]`",
            Section::View => {
                "inconsistent indentation: this line does not line up with any enclosing element"
            }
            Section::NamedView => {
                "a named view `[view \"name\"]` follows the component's `[view]`, before its previews"
            }
            Section::Previews | Section::Prose => {
                "`[previews]` is the meta section of the whole file: write it once, before the first `[preview]`"
            }
            Section::Preview => {
                "a `[preview …]` comes last, after `[logic]`, `[style]` and `[view]`"
            }
            Section::Play => {
                "`[play]` runs against the `[preview]` right above it, and each preview takes one"
            }
        };
        Err(ParseError {
            message: message.into(),
            line: line.number,
        })
    }
}

/// What a `[preview …]` or `[previews …]` header holds after its keyword.
struct Header {
    name: Option<String>,
    options: Vec<StyleProp>,
    args: Option<Vec<ArgDecl>>,
    controls: Option<Vec<ControlDecl>>,
}

/// Parses a header's optional quoted name, its options and its `signals(…)` and `args(…)`. Options are `key:value` (or bare flags with an empty value), kept raw; a value may hold spaces inside brackets or quotes, so `matrix:(mode:[light dark])` is one option.
fn read_header(
    line: &Line,
    strip: fn(&str) -> Option<HeaderRest<'_>>,
) -> Result<Header, ParseError> {
    // The lexer only classifies a header line when its shape matches, so the strip always succeeds here.
    let HeaderRest { offset, text: rest } = strip(&line.content).unwrap_or(HeaderRest {
        offset: line.content.len(),
        text: "",
    });
    let base = line.content_start + offset;
    let error = |message: String| ParseError {
        message,
        line: line.number,
    };

    let mut name = None;
    let mut from = 0;
    if rest.starts_with('"')
        && let Some(written) = read_string(rest, 0, line.number, Braces::Words)?
    {
        name = Some(written.read(rest).as_str().to_string());
        from = written.end;
    }

    let mut options = Vec::new();
    let mut args = None;
    let mut controls: Option<Vec<ControlDecl>> = None;
    let mut seen: Vec<ArgKind> = Vec::new();
    for Range { start, end } in header_tokens(rest, from) {
        let token = &rest[start..end];
        if token.starts_with('"') {
            return Err(error(
                "a header's quoted name comes right after its keyword".into(),
            ));
        }
        let named = header_token(token);
        if !matches!(named.form, TokenForm::Parens) {
            options.push(match split_once_colon(token) {
                Some((key, value)) => StyleProp {
                    key: key.trim().to_string(),
                    value: value.trim().to_string(),
                },
                None => StyleProp {
                    key: token.to_string(),
                    value: String::new(),
                },
            });
            continue;
        }
        let paren = start + named.name_len;
        let key = &rest[start..paren];
        if key == "controls" {
            if controls.is_some() {
                return Err(error("a preview takes one `controls(…)`".into()));
            }
            let close = closing_paren(&rest[..end], paren)
                .ok_or_else(|| error("unterminated `(` in `controls(…)`".into()))?;
            if close + 1 != end {
                return Err(error("`controls(…)` ends at its closing paren".into()));
            }
            controls = Some(read_controls(&rest[..close], paren + 1, line.number)?);
            continue;
        }
        let kind = match key {
            "signals" => ArgKind::Signal,
            "args" => ArgKind::Value,
            "values" => {
                return Err(error(
                    "`values(…)` is spelled `args(…)`: an arg is a value, and what the body holds as a live signal is declared in `signals(…)`".into(),
                ));
            }
            _ => {
                return Err(error(format!(
                    "`{key}(…)` is not a header option: only `signals(…)`, `args(…)` and `controls(…)` take parens, and an option's value takes the colon, `{key}:(…)`"
                )));
            }
        };
        if seen.contains(&kind) {
            return Err(error(format!("a preview takes one `{key}(…)`")));
        }
        seen.push(kind);
        let close = closing_paren(&rest[..end], paren)
            .ok_or_else(|| error(format!("unterminated `(` in `{key}(…)`")))?;
        if close + 1 != end {
            return Err(error(format!("`{key}(…)` ends at its closing paren")));
        }
        let declared = args.get_or_insert_with(Vec::new);
        for arg in read_args(&rest[..close], paren + 1, base, line.number, key, kind)? {
            if declared.iter().any(|held: &ArgDecl| held.name == arg.name) {
                return Err(error(format!(
                    "the header declares `{}` twice: an arg is either a signal in `signals(…)` or a value in `args(…)`",
                    arg.name
                )));
            }
            declared.push(arg);
        }
    }

    Ok(Header {
        name,
        options,
        args,
        controls,
    })
}

/// Where the name that stands at `from` of `list`, past any space, begins and ends, or `None` at the end of the list.
fn name_at(list: &str, from: usize) -> Option<Range<usize>> {
    let start = list.len() - list[from..].trim_start().len();
    let named = list[start..].find(|c: char| !(c.is_alphanumeric() || c == '_'));
    (start < list.len()).then(|| start..named.map_or(list.len(), |len| start + len))
}

/// Reads the `name:refinement` pairs of a `controls(…)` from `from` to the end of `list`, which stops short of its closing paren: each refinement runs to the next space outside its parens.
fn read_controls(list: &str, from: usize, line: usize) -> Result<Vec<ControlDecl>, ParseError> {
    let error = |message: String| ParseError { message, line };
    let mut controls: Vec<ControlDecl> = Vec::new();
    let mut at = from;
    while let Some(written) = name_at(list, at) {
        let name = &list[written.clone()];
        if name.is_empty() || !list[written.end..].starts_with(':') {
            return Err(error(
                "`controls(…)` declares `name:refinement` pairs, e.g. `controls(opacity:range(0, 1).step(0.01))`".into(),
            ));
        }
        at = value_end(list, written.end + 1);
        let refinement = &list[written.end + 1..at];
        if refinement.is_empty() {
            return Err(error(format!(
                "`{name}:` needs a refinement, e.g. `{name}:range(0, 1)`"
            )));
        }
        if controls.iter().any(|held| held.name == name) {
            return Err(error(format!("`controls(…)` declares `{name}` twice")));
        }
        controls.push(ControlDecl {
            name: name.to_string(),
            refinement: refinement.to_string(),
        });
    }
    Ok(controls)
}

/// Reads the `name:default` pairs of a `signals(…)` or an `args(…)`, as `key` names it, from `from` to the end of `list`, which stops short of its closing paren. Each default is read like an attribute value, but for the braces of a string, which hold no Rust there.
fn read_args(
    list: &str,
    from: usize,
    base: usize,
    line: usize,
    key: &str,
    kind: ArgKind,
) -> Result<Vec<ArgDecl>, ParseError> {
    let error = |message: String| ParseError { message, line };
    let mut args: Vec<ArgDecl> = Vec::new();
    let mut at = from;
    while let Some(written) = name_at(list, at) {
        let name = &list[written.clone()];
        if name.is_empty()
            || name.starts_with(|c: char| c.is_ascii_digit())
            || !list[written.end..].starts_with(':')
        {
            return Err(error(format!(
                "`{key}(…)` declares `name:default` pairs, e.g. `{key}(agree:false)`"
            )));
        }
        if args.iter().any(|arg| arg.name == name) {
            return Err(error(format!("`{key}(…)` declares `{name}` twice")));
        }
        let default = read_colon_value(list, name, written.end + 1, line, Braces::Words)?;
        if default.value == Value::Expr(String::new()) {
            return Err(error(format!(
                "`{name}:` needs a default, e.g. `{name}:false`"
            )));
        }
        args.push(ArgDecl {
            name: name.to_string(),
            kind,
            default: default.value,
            default_start: base + default.start,
        });
        at = default.end;
    }
    Ok(args)
}

/// Splits header options at the spaces outside any bracket or string literal, returning the bytes of each token.
fn header_tokens(header: &str, from: usize) -> Vec<Range<usize>> {
    let mut tokens = Vec::new();
    let mut at = from;
    loop {
        let start = header.len() - header[at..].trim_start().len();
        if start == header.len() {
            return tokens;
        }
        at = value_end(header, start);
        tokens.push(start..at);
    }
}
