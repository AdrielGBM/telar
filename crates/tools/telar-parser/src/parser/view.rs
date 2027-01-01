//! `[view]` section: the indentation-based element tree (elements, `if`/`for`/`let` nodes).

use std::borrow::Cow;
use std::ops::Range;

use super::header::{
    HeaderWalk, Tokens, clause_texts, closing_paren, comma_separated, top_level_position, value_end,
};
use super::style::check_hex_value;
use super::{Parser, split_once_colon};
use crate::ast::*;
use crate::error::ParseError;
use crate::lexer::{Line, Section, lex};
use crate::text::{Braces, Fault, WrittenText, read_text};

impl Parser {
    /// Parses the `[view "name"]` sections after the component's `[view]`: each a quoted name that is a Rust identifier, and the markup under it.
    pub(super) fn parse_named_views(&mut self) -> Result<Vec<NamedView>, ParseError> {
        let mut views: Vec<NamedView> = Vec::new();
        loop {
            self.skip_blank_view_lines();
            let Some(line) = self
                .lines
                .get(self.pos)
                .filter(|l| l.section == Section::NamedView)
            else {
                break;
            };
            let header_line = line.number;
            let NamedViewHeader {
                name, mut params, ..
            } = parse_named_view_header(&line.content).map_err(|message| ParseError {
                line: header_line,
                message,
            })?;
            for param in &mut params {
                param.name_start += line.content_start;
                param.ty_start += line.content_start;
            }
            if views.iter().any(|view| view.name == name) {
                return Err(ParseError {
                    line: header_line,
                    message: format!("`[view \"{name}\"]` is written twice"),
                });
            }
            self.pos += 1;
            self.skip_blank_view_lines();
            let body = match self.lines.get(self.pos) {
                Some(l) if l.section == Section::View && !l.is_blank() => {
                    let base = l.indent;
                    self.parse_view_nodes(base)?
                }
                _ => Vec::new(),
            };
            views.push(NamedView {
                name,
                params,
                body,
                line: header_line,
            });
        }
        Ok(views)
    }

    pub(super) fn parse_view(&mut self) -> Result<ViewSection, ParseError> {
        // Root nodes live at the smallest indentation present in the view.
        let base_indent = self
            .lines
            .iter()
            .skip(self.pos)
            .filter(|l| l.section == Section::View && !l.is_blank())
            .map(|l| l.indent)
            .min()
            .unwrap_or(0);

        let nodes = self.parse_view_nodes(base_indent)?;

        Ok(ViewSection { nodes })
    }

    /// Parses all sibling nodes at exactly `min_indent`, recursing into deeper children. `pub(super)` because `preview::parse_preview_body` reuses it to parse a preview's body.
    pub(super) fn parse_view_nodes(
        &mut self,
        min_indent: usize,
    ) -> Result<Vec<ViewNode>, ParseError> {
        let mut nodes = Vec::new();

        loop {
            self.skip_blank_view_lines();
            let Some(line) = self.lines.get(self.pos) else {
                break;
            };
            if line.section != Section::View {
                break;
            }
            // Dedent: this line belongs to an ancestor, so stop collecting siblings.
            if line.indent < min_indent {
                break;
            }
            // Children are consumed by recursion, so exceeding `min_indent` means over-indentation.
            if line.indent > min_indent {
                break;
            }

            let node = self.parse_view_node(min_indent)?;
            nodes.push(node);
        }

        Ok(nodes)
    }

    /// Parses one view node (comment, element, if, for, match, or let) starting at `indent`.
    fn parse_view_node(&mut self, indent: usize) -> Result<ViewNode, ParseError> {
        let content = self.lines[self.pos].content.clone();

        match NodeKind::of(&content) {
            NodeKind::Comment => {
                self.pos += 1;
                Ok(ViewNode::Comment(content))
            }
            NodeKind::If => self.parse_if_block(indent),
            NodeKind::For => self.parse_for_block(indent),
            NodeKind::Match => self.parse_match_block(indent),
            NodeKind::Let => {
                let source_start = self.lines[self.pos].content_start;
                self.pos += 1;
                Ok(ViewNode::LetStmt(LetStmt {
                    source: content,
                    source_start,
                }))
            }
            NodeKind::Element if continues_element(&content) => Err(ParseError {
                line: self.lines[self.pos].number,
                message: format!(
                    "`{}` opens with an attribute, so it continues an element's attribute list, and no element is open to take it: a continuation line goes right under its element, indented deeper, before the element's first child (a line that opens with a bare flag is a child, so write the flag after an attribute)",
                    content.split_whitespace().next().unwrap_or_default()
                ),
            }),
            NodeKind::Element if after_else(&content).is_some() => Err(ParseError {
                line: self.lines[self.pos].number,
                message: "no `if` is open for this `else`: it goes right under what the `if` shows, lined up with it, and an `if` takes one".into(),
            }),
            NodeKind::Element => self.parse_element(indent),
        }
    }

    fn parse_if_block(&mut self, indent: usize) -> Result<ViewNode, ParseError> {
        let line = &self.lines[self.pos];
        let number = line.number;
        let after = &line.content["if".len()..];
        let condition_start =
            line.content_start + "if".len() + (after.len() - after.trim_start().len());
        let condition = after.trim().to_string();
        self.pos += 1;

        let then_branch = self.parse_children(indent)?;

        // Optional `else` at the same indentation as the `if`.
        let mut else_branch = None;
        let mut else_note = None;
        self.skip_blank_view_lines();
        if let Some(next) = self.lines.get(self.pos)
            && next.section == Section::View
            && next.indent == indent
            && let Some(after) = after_else(&next.content)
        {
            match after.split_whitespace().next() {
                Some("if") => {
                    // `else if cond` desugars to the nesting a reader would otherwise write by hand: strip the `else`, re-parse the rest as an `if`, and make it the else-branch's only child. `content_start` moves with the text, so the condition still maps to its own bytes.
                    let line = &mut self.lines[self.pos];
                    let stripped = line.content["else".len()..].trim_start().to_string();
                    line.content_start += line.content.len() - stripped.len();
                    line.content = stripped;
                    else_branch = Some(vec![self.parse_if_block(indent)?]);
                }
                note if note.is_none_or(|word| word.starts_with("//")) => {
                    else_note = note.map(|_| after.to_string());
                    self.pos += 1;
                    else_branch = Some(self.parse_children(indent)?);
                }
                _ => {
                    return Err(ParseError {
                        message: format!(
                            "`else` takes nothing after it but another `if`, got `{}`: what it shows goes on the lines under it",
                            next.content
                        ),
                        line: next.number,
                    });
                }
            }
        }

        Ok(ViewNode::IfBlock(IfBlock {
            condition,
            then_branch,
            else_branch,
            else_note,
            line: number,
            condition_start,
        }))
    }

    fn parse_for_block(&mut self, indent: usize) -> Result<ViewNode, ParseError> {
        let line = &self.lines[self.pos];
        let number = line.number;
        let after = &line.content["for".len()..];
        let rest = after.trim().to_string();
        self.pos += 1;

        // Split on the first standalone ` in `, then peel off the optional trailing clauses.
        let header = parse_for_header(&rest).map_err(|message| ParseError {
            message,
            line: number,
        })?;

        let body = self.parse_children(indent)?;

        Ok(ViewNode::ForBlock(ForBlock {
            pattern: header.pattern,
            iterable: header.iterable,
            key_expr: header.key_expr,
            gap_expr: header.gap_expr,
            virtual_clause: header.virtual_clause,
            body,
            line: number,
        }))
    }

    /// Parses `match <scrutinee> [as <name>] [key <expr>] [swap]` and its arms. Every direct child of a `match` is an arm header — a raw Rust pattern — with the nodes it renders indented under it, or a `//` note on the arm after it.
    fn parse_match_block(&mut self, indent: usize) -> Result<ViewNode, ParseError> {
        let line = &self.lines[self.pos];
        let number = line.number;
        let after = &line.content["match".len()..];
        let header_start =
            line.content_start + "match".len() + (after.len() - after.trim_start().len());
        let header = after.trim().to_string();
        self.pos += 1;

        let MatchHeader {
            scrutinee,
            binding,
            key_expr,
            swap,
        } = split_match_header(&header).ok_or_else(|| ParseError {
            message: format!(
                "expected `match <expr> [as <name>] [key <expr>] [swap]`, got `match {header}`"
            ),
            line: number,
        })?;

        let mut arms: Vec<MatchArm> = Vec::new();
        let mut notes = Vec::new();
        loop {
            self.skip_blank_view_lines();
            let Some(next) = self.lines.get(self.pos) else {
                break;
            };
            if next.section != Section::View || next.indent <= indent {
                break;
            }
            if NodeKind::of(&next.content) == NodeKind::Comment {
                notes.push(next.content.clone());
                self.pos += 1;
                continue;
            }
            let arm_indent = next.indent;
            let pattern = next.content.trim().to_string();
            let pattern_start = next.content_start;
            let arm_line = next.number;
            if let Some((pattern, _)) = split_arm_arrow(&pattern) {
                return Err(ParseError {
                    message: format!("{ARM_ARROW_REFUSED}: write `{pattern}`"),
                    line: arm_line,
                });
            }
            self.pos += 1;
            let body = self.parse_children(arm_indent)?;
            arms.push(MatchArm {
                notes: std::mem::take(&mut notes),
                pattern,
                body,
                line: arm_line,
                pattern_start,
            });
        }

        if let Some(last) = arms.last_mut() {
            last.body.extend(notes.into_iter().map(ViewNode::Comment));
        }

        if arms.is_empty() {
            return Err(ParseError {
                message: "a `match` needs at least one arm".to_string(),
                line: number,
            });
        }

        Ok(ViewNode::MatchBlock(MatchBlock {
            scrutinee,
            binding,
            key_expr,
            swap,
            arms,
            line: number,
            scrutinee_start: header_start,
        }))
    }

    /// Parses an element header, whatever lines it spans, plus its deeper-indented children.
    fn parse_element(&mut self, indent: usize) -> Result<ViewNode, ParseError> {
        let extent = header_extent(&self.lines, self.pos);
        let head = &self.lines[self.pos];
        let continuation_starts: Vec<usize> = extent
            .continuations
            .iter()
            .map(|&at| self.lines[at].content_start - head.content_start)
            .collect();
        let mut element = parse_element_header(
            &extent.text,
            head.number,
            head.content_start,
            &continuation_starts,
        )?;
        self.pos = extent.end;

        element.children = self.parse_children(indent)?;

        Ok(ViewNode::Element(element))
    }

    /// Collects the children block of a node opened at `parent_indent`.
    fn parse_children(&mut self, parent_indent: usize) -> Result<Vec<ViewNode>, ParseError> {
        self.skip_blank_view_lines();
        let Some(next) = self.lines.get(self.pos) else {
            return Ok(Vec::new());
        };
        if next.section != Section::View || next.indent <= parent_indent {
            return Ok(Vec::new());
        }
        let child_indent = next.indent;
        self.parse_view_nodes(child_indent)
    }

    /// `pub(super)` because `preview::parse_previews`/`parse_preview_body` also skip blank view lines when scanning for a preview body.
    pub(super) fn skip_blank_view_lines(&mut self) {
        while let Some(line) = self.lines.get(self.pos) {
            if line.section == Section::View && line.is_blank() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
}

/// What a view line opens, read from its first word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NodeKind {
    Comment,
    If,
    For,
    Match,
    Let,
    Element,
}

impl NodeKind {
    pub(super) fn of(content: &str) -> Self {
        // Before the words, which would read a note as a call to a component named `//`.
        if content.starts_with("//") {
            return Self::Comment;
        }
        match ControlFlowKeyword::of(content.split_whitespace().next().unwrap_or_default()) {
            Some(ControlFlowKeyword::If) => Self::If,
            Some(ControlFlowKeyword::For) => Self::For,
            Some(ControlFlowKeyword::Match) => Self::Match,
            Some(ControlFlowKeyword::Let) => Self::Let,
            Some(ControlFlowKeyword::Else) | None => Self::Element,
        }
    }
}

/// What a line that is an `else` has after it, a note written close to it included.
fn after_else(content: &str) -> Option<&str> {
    let after = content.strip_prefix("else")?;
    let ends =
        after.is_empty() || after.starts_with(char::is_whitespace) || after.starts_with("//");
    ends.then_some(after.trim())
}

/// A word that opens a control-flow line of a view rather than naming an element: the line is Rust, not a tag and its attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlFlowKeyword {
    /// `if <condition>`.
    If,
    /// `else` or `else if <condition>`, continuing the `if` above it.
    Else,
    /// `for <pattern> in <iterable>`.
    For,
    /// `match <scrutinee>`, whose direct children are its arms.
    Match,
    /// A verbatim `let` statement.
    Let,
}

impl ControlFlowKeyword {
    /// Every keyword.
    pub const ALL: [Self; 5] = [Self::If, Self::Else, Self::For, Self::Match, Self::Let];

    /// How a line writes it.
    pub fn word(self) -> &'static str {
        match self {
            Self::If => "if",
            Self::Else => "else",
            Self::For => "for",
            Self::Match => "match",
            Self::Let => "let",
        }
    }

    /// The keyword `word` is, if it is one.
    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|keyword| keyword.word() == word)
    }
}

/// How the refusal of a `match` arm written with Rust's `=>` begins, for tooling that offers the edit.
pub const ARM_ARROW_REFUSED: &str =
    "an arm is the pattern alone, with what it draws indented under it";

/// The pattern and what follows the arrow, each trimmed, of a `match` arm written with Rust's `=>`; `None` for an arm that is its pattern alone.
pub fn split_arm_arrow(arm: &str) -> Option<(&str, &str)> {
    const ARROW: &str = "=>";
    let at = top_level_position(arm, ARROW)?;
    Some((arm[..at].trim(), arm[at + ARROW.len()..].trim()))
}

/// Whether each line of `source` is the pattern of a `match` arm in a view: a line indented as the first child of a `match` line it sits under. A `//` note among the arms is none.
pub fn match_arm_lines(source: &str) -> Vec<bool> {
    let mut arms = vec![false; source.lines().count()];
    let mut open: Vec<(usize, Option<usize>)> = Vec::new();
    for line in lex(source) {
        if line.section != Section::View {
            open.clear();
            continue;
        }
        let kind = NodeKind::of(&line.content);
        if line.is_blank() || kind == NodeKind::Comment {
            continue;
        }
        while open
            .last()
            .is_some_and(|&(indent, _)| indent >= line.indent)
        {
            open.pop();
        }
        if let Some((_, arms_indent)) = open.last_mut()
            && *arms_indent.get_or_insert(line.indent) == line.indent
        {
            arms[line.number - 1] = true;
            continue;
        }
        if kind == NodeKind::Match {
            open.push((line.indent, None));
        }
    }
    arms
}

/// Whether a view line opens with an attribute — `key:value` or a directive `key(…)` — and so continues the attribute list of the element above it.
///
/// No node can open that way, which is what keeps the two apart: a node begins with a tag or component name, `children`, a keyword, `//` or a string, a component path's `::` is not a colon, and `name(…)` is a header only for a directive. A bare flag is a word like a tag, so a line that opens with one is a child.
pub fn continues_element(content: &str) -> bool {
    let key_len = content
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(content.len());
    let (key, rest) = content.split_at(key_len);
    let names_a_key = key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    names_a_key
        && ((rest.starts_with(':') && !rest.starts_with("::"))
            || (rest.starts_with('(') && is_directive(key)))
}

/// When 0-based `line` continues the attribute list of a view element begun on an earlier line, the 0-based line that element's header begins on. For tooling holding a coordinate: the attribute keys on such a line belong to the tag written up there. `None` for any other line, a line inside a value whose delimiters are still open included.
pub fn continued_element_line(source: &str, line: u32) -> Option<u32> {
    let number = line as usize + 1;
    let lines = lex(source);
    let mut at = 0;
    while let Some(current) = lines.get(at) {
        if current.number > number {
            return None;
        }
        if current.section != Section::View
            || current.is_blank()
            || NodeKind::of(&current.content) != NodeKind::Element
        {
            at += 1;
            continue;
        }
        let extent = header_extent(&lines, at);
        if extent
            .continuations
            .iter()
            .any(|&k| lines[k].number == number)
        {
            return Some(current.number as u32 - 1);
        }
        at = extent.end;
    }
    None
}

/// `source` with the Rust in the braces of each text written plain where it was written escaped, `"{t!(\"key\")}"` as `"{t!("key")}"`. [`parse`](crate::parse) refuses such code, so a formatter writes it so first. Code that stands for what one line of Rust cannot say is left, and refused.
pub fn with_plain_code(source: &str) -> Cow<'_, str> {
    let lines = lex(source);
    let arms = match_arm_lines(source);
    let mut plain = String::new();
    let mut copied = 0;
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let kind = match line.section == Section::View && !arms[line.number - 1] {
            true => NodeKind::of(&line.content),
            false => NodeKind::Comment,
        };
        let (texts, end) = match kind {
            NodeKind::Element if !line.is_blank() => {
                let extent = header_extent(&lines, at);
                (extent.texts, extent.end)
            }
            NodeKind::For => (clause_texts(&line.content), at + 1),
            _ => (Vec::new(), at + 1),
        };
        for fault in texts.into_iter().flat_map(|text| text.faults) {
            if let Fault::Escaped {
                code,
                plain: Some(written),
            } = fault
            {
                plain.push_str(&source[copied..line.content_start + code.start]);
                plain.push_str(&written);
                copied = line.content_start + code.end;
            }
        }
        at = end;
    }
    match copied {
        0 => Cow::Borrowed(source),
        _ => Cow::Owned(plain + &source[copied..]),
    }
}

/// The lines an element header spans, from the one it begins on.
struct HeaderExtent {
    /// Its text, as [`join_line`] joins it.
    text: String,
    /// The strings of the markup in it, by where they stand in `text`.
    texts: Vec<WrittenText>,
    /// Index past the header's last line.
    end: usize,
    /// The indices of the lines that continue its attribute list, as opposed to those a value's open delimiters carried it onto.
    continuations: Vec<usize>,
}

/// How far the element header that begins at `lines[start]` runs: on while a value's delimiters are still open, and over each following line indented deeper than the element that opens with an attribute, blank lines between them included.
fn header_extent(lines: &[Line], start: usize) -> HeaderExtent {
    let indent = lines[start].indent;
    let mut text = lines[start].content.clone();
    let mut walk = HeaderWalk::default();
    walk.advance(&text);
    let mut end = start + 1;
    let mut continuations = Vec::new();
    loop {
        let next = if walk.is_open() {
            end
        } else {
            let past_blanks = lines[end..]
                .iter()
                .position(|l| !(l.section == Section::View && l.is_blank()))
                .map_or(lines.len(), |k| end + k);
            match lines.get(past_blanks) {
                Some(l)
                    if l.section == Section::View
                        && l.indent > indent
                        && continues_element(&l.content) =>
                {
                    continuations.push(past_blanks);
                    past_blanks
                }
                _ => break,
            }
        };
        let Some(line) = lines.get(next).filter(|l| l.section == Section::View) else {
            break;
        };
        join_line(&mut text, lines[start].content_start, line);
        walk.advance(&text);
        end = next + 1;
    }
    HeaderExtent {
        text,
        texts: walk.texts,
        end,
        continuations,
    }
}

/// Joins `line` to the `header` above it, which begins at byte `start` of the source.
///
/// The join reproduces the source byte for byte from the first line's content on — the gap between one line's content and the next becomes a newline and spaces of exactly the width it occupied — so every span still points at the `.rsx` byte the author typed and every newline at a line they broke, which is what keeps a diagnostic on the right line and column when the attribute sits three lines below its tag.
fn join_line(header: &mut String, start: usize, line: &Line) {
    let gap = line.content_start - (start + header.len());
    header.push('\n');
    header.push_str(&" ".repeat(gap - 1));
    header.push_str(&line.content);
}

const FOR_USAGE: &str = "expected `for <pattern> in <expr> [key <expr>] [gap:<expr>] [virtual (row_height:<expr> | estimated_height:<expr> | over:<rows>) [overscan:<px>] [rows:<handle>] [group:<group>] [keep:<keys>] [motion:<motion>] [copies:<words>]]`";

/// Splits what follows `for` on a header line into a [`ForHeader`]: on the first ` in ` keyword, then an optional trailing `virtual …` clause, then an optional trailing ` gap:<expr>` clause (item spacing, reactive-list only), then an optional ` key <expr>` clause (identity for reconciliation; without it a reactive list keys each row on its index). `gap` is the last token once `virtual` is gone, so it's peeled off before the `key` search.
pub fn parse_for_header(rest: &str) -> Result<ForHeader, String> {
    let malformed = || format!("{FOR_USAGE}, got `for {rest}`");
    let tokens = Tokens::of(rest);
    let in_idx = tokens
        .position(0..tokens.len(), "in")
        .ok_or_else(malformed)?;
    if in_idx == 0 || in_idx + 1 >= tokens.len() {
        return Err(malformed());
    }
    let pattern = tokens.slice(0..in_idx).to_string();
    let after_in = in_idx + 1;
    let mut end = tokens.len();

    let virtual_clause = match tokens
        .position(after_in..end, "virtual")
        .filter(|at| *at > after_in)
    {
        Some(at) => {
            let options: Vec<&str> = (at + 1..end).map(|i| tokens.get(i)).collect();
            let clause = parse_virtual_clause(&options)
                .map_err(|why| format!("`virtual` clause: {why}; {FOR_USAGE}, got `for {rest}`"))?;
            end = at;
            Some(clause)
        }
        None => None,
    };

    let gap_expr = match split_once_colon(tokens.get(end - 1)) {
        Some(("gap", "")) if end - after_in > 1 => {
            return Err(format!(
                "`gap:` needs a value; {FOR_USAGE}, got `for {rest}`"
            ));
        }
        Some(("gap", value)) if end - after_in > 1 => {
            end -= 1;
            Some(value.to_string())
        }
        _ => None,
    };

    let (iterable, key_expr) = match tokens
        .position(after_in..end, "key")
        .filter(|ki| *ki > after_in && ki + 1 < end)
    {
        Some(ki) => (
            tokens.slice(after_in..ki).to_string(),
            Some(tokens.slice(ki + 1..end).to_string()),
        ),
        None => (tokens.slice(after_in..end).to_string(), None),
    };
    Ok(ForHeader {
        pattern,
        iterable,
        key_expr,
        gap_expr,
        virtual_clause,
    })
}

/// The `name:value` tokens after `virtual`. Fixed-height rows say `row_height:`; rows that differ say `estimated_height:`; either may say an `overscan:` in px and the `rows:` signal its handle is stored in. Rows standing over a handle made elsewhere say `over:` it, and have to say their `overscan:`. Any may say the `group:` a row is in, the keys it has to `keep:` built, the `motion:` its rows come and go with and what a row `copies:`.
fn parse_virtual_clause(tokens: &[&str]) -> Result<VirtualClause, String> {
    let mut clause = VirtualClause::default();
    for token in tokens {
        let (name, value) = split_once_colon(token)
            .filter(|(_, value)| !value.is_empty())
            .ok_or_else(|| format!("`{token}` is not a `name:value` option"))?;
        if name == "copies" {
            let words =
                read_colon_value(value, name, 0, 0, Braces::Code).map_err(|error| error.message)?;
            if clause.copies.replace(words.value).is_some() {
                return Err("`copies:` is given twice".into());
            }
            continue;
        }
        let slot = match name {
            "row_height" => &mut clause.row_height,
            "estimated_height" => &mut clause.estimated_height,
            "over" => &mut clause.over,
            "overscan" => &mut clause.overscan,
            "rows" => &mut clause.rows,
            "group" => &mut clause.group,
            "keep" => &mut clause.keep,
            "motion" => &mut clause.motion,
            other => return Err(format!("unknown option `{other}:`")),
        };
        if slot.replace(value.to_string()).is_some() {
            return Err(format!("`{name}:` is given twice"));
        }
    }
    let stand = [&clause.row_height, &clause.estimated_height, &clause.over];
    match stand.into_iter().flatten().count() {
        0 => Err("it needs `row_height:` (every row the same height), `estimated_height:` (rows of different heights) or `over:` (the `VirtualRows` a component made itself)".into()),
        2.. => Err("`row_height:`, `estimated_height:` and `over:` are alternatives: rows are all one height, or measured, or stand as the `VirtualRows` handed says".into()),
        _ if clause.over.is_some() && clause.overscan.is_none() => Err("`over:` needs an `overscan:`, how far past each edge of the view to build, since it says no height to work one out from".into()),
        _ if clause.over.is_some() && clause.rows.is_some() => Err("`rows:` receives the handle a loop makes, and `over:` hands it one already made: write one of them".into()),
        _ => match clause.rows.as_deref() {
            Some(rows) if rows.starts_with('$') => Err(format!("`rows:{rows}` names the signal of `Option<VirtualRows>` the list writes to, written bare: `rows:{}`", rows.trim_start_matches('$'))),
            _ => Ok(clause),
        },
    }
}

/// The bytes of each word in `rest`, what follows `keyword` on its line, that opens a clause and is no Rust keyword: the `key` of a `for`, the `key` and the `swap` of a `match`.
pub fn clause_words(keyword: ControlFlowKeyword, rest: &str) -> Vec<Range<usize>> {
    let tokens = Tokens::of(rest);
    let after = match keyword {
        ControlFlowKeyword::For => match tokens.position(0..tokens.len(), "in") {
            Some(at) => at + 1,
            None => return Vec::new(),
        },
        ControlFlowKeyword::Match => 0,
        _ => return Vec::new(),
    };
    let last = tokens.len().saturating_sub(1);
    let key = tokens
        .position(after..tokens.len(), "key")
        .filter(|&at| at > after && at < last);
    let swap = (keyword == ControlFlowKeyword::Match && last > 0 && tokens.get(last) == "swap")
        .then_some(last);
    key.into_iter()
        .chain(swap)
        .map(|at| tokens.span(at))
        .collect()
}

/// The parts of what follows `match` on a header line.
struct MatchHeader {
    scrutinee: String,
    binding: Option<String>,
    key_expr: Option<String>,
    swap: bool,
}

/// Splits `<scrutinee> [as <name>] [key <expr>] [swap]` into its parts, from the end: `key` is peeled before `as`, so an `as` inside the key expression cannot be mistaken for the binding.
fn split_match_header(rest: &str) -> Option<MatchHeader> {
    let tokens = Tokens::of(rest);
    let swap = tokens.len() > 1 && tokens.get(tokens.len() - 1) == "swap";
    let end = tokens.len() - usize::from(swap);
    if end == 0 {
        return None;
    }
    let (head_end, key_expr) = match tokens
        .position(0..end, "key")
        .filter(|at| *at > 0 && at + 1 < end)
    {
        Some(at) => (at, Some(tokens.slice(at + 1..end).to_string())),
        None => (end, None),
    };
    let (scrutinee, binding) = match tokens
        .position(0..head_end, "as")
        .filter(|at| *at > 0 && at + 2 == head_end)
    {
        Some(at) => (
            tokens.slice(0..at).to_string(),
            Some(tokens.get(at + 1).to_string()),
        ),
        None => (tokens.slice(0..head_end).to_string(), None),
    };
    (!scrutinee.is_empty()).then_some(MatchHeader {
        scrutinee,
        binding,
        key_expr,
        swap,
    })
}

/// Parses an element header into tag, classes, attrs, and quoted content.
///
/// Tokens are consumed left to right. A bare `@name` is a class; a quoted string is the content; `key:value` is an attribute. Two rules delimit a value and there are no exceptions to them: `key:value` is one token with its parens balanced, and `key(…)` is anything wanting a space at depth 0. Which of the two was written — and whether the text was quoted or an i18n key — is what the resulting [`Value`] records.
///
/// `content` is the header as [`join_line`] joins it, `line` the line it begins on, and `continuation_starts` the byte offsets within it where a continuation line begins, which mark the attribute opening each.
fn parse_element_header(
    content: &str,
    line: usize,
    content_start: usize,
    continuation_starts: &[usize],
) -> Result<Element, ParseError> {
    let mut element = Element {
        tag: String::new(),
        classes: Vec::new(),
        attributes: Vec::new(),
        continued_at: Vec::new(),
        content: None,
        children: Vec::new(),
        line,
        content_start,
        content_i18n: false,
    };

    let line_at = |at: usize| line + content[..at].matches('\n').count();
    let mut first = true;
    let mut at = 0;

    loop {
        at += content[at..].len() - content[at..].trim_start().len();
        if at == content.len() {
            break;
        }
        let token_line = line_at(at);
        let opens_line = continuation_starts.contains(&at);

        if let Some(text) = read_string(content, at, token_line, Braces::Code)? {
            if element.content.is_some() {
                return Err(ParseError {
                    message: "an element takes one content string, found a second".to_string(),
                    line: token_line,
                });
            }
            element.content = Some(text.read(content));
            element.content_start = content_start + text.inside_start();
            element.content_i18n = text.is_key;
            at = text.end;
            continue;
        }

        let token = header_token(&content[at..]);
        let name = &content[at..at + token.name_len];
        let past_name = at + token.name_len;
        match token.form {
            // `key(…)` is the directive form, and nothing else. A directive has a grammar of its own — space-separated clauses, or a nested attribute list — so it is not Rust and cannot go through the colon. Every value does: `key:expr`, parenthesized when it holds a top-level space.
            TokenForm::Parens => {
                if name.is_empty() || (first && !is_directive(name)) {
                    let tag = if first { name } else { &element.tag };
                    return Err(ParseError {
                        message: unnamed_parens(tag, first, content, past_name),
                        line: token_line,
                    });
                }
                if !is_directive(name) {
                    return Err(ParseError {
                        message: format!(
                            "`{name}(…)` is the directive form, and `{name}` is a value — write `{name}:(…)`"
                        ),
                        line: token_line,
                    });
                }
                let close = closing_paren(content, past_name).ok_or_else(|| ParseError {
                    message: "unterminated `(` in attribute value".to_string(),
                    line: token_line,
                })?;
                let value = &content[past_name + 1..close];
                push_attribute(
                    &mut element,
                    Attr {
                        key: name.to_string(),
                        value: Value::Directive(value.trim().to_string()),
                        // To the first non-space char inside the parens, matching the colon form.
                        value_start: content_start + close - value.trim_start().len(),
                    },
                    token_line,
                    opens_line,
                )?;
                at = close + 1;
            }
            TokenForm::Colon => {
                let read =
                    read_colon_value(content, name, past_name + 1, token_line, Braces::Code)?;
                push_attribute(
                    &mut element,
                    Attr {
                        key: name.to_string(),
                        value: read.value,
                        value_start: content_start + read.start,
                    },
                    token_line,
                    opens_line,
                )?;
                at = read.end;
            }
            TokenForm::Bare => {
                let start = at;
                at = past_name;
                if first {
                    if name.starts_with('[') {
                        return Err(ParseError {
                            message: format!(
                                "`{name}` opens no section: a header is one of the sections of the file, on one line that ends with its `]`, e.g. `[preview \"Name\"]`"
                            ),
                            line: token_line,
                        });
                    }
                    element.tag = name.to_string();
                    first = false;
                } else if let Some(class) = name.strip_prefix('@') {
                    element.classes.push(class.to_string());
                } else {
                    push_attribute(
                        &mut element,
                        Attr {
                            key: name.to_string(),
                            value: Value::Flag,
                            value_start: content_start + start,
                        },
                        token_line,
                        opens_line,
                    )?;
                }
            }
        }
    }

    if element.tag.is_empty() {
        return Err(ParseError {
            message: "view element is missing a tag".to_string(),
            line,
        });
    }

    Ok(element)
}

/// The token an element's header goes on with: a name up to the character that says what it is.
pub(super) struct HeaderToken {
    pub(super) name_len: usize,
    pub(super) form: TokenForm,
}

pub(super) enum TokenForm {
    /// `name:`, the value after it.
    Colon,
    /// `name(`.
    Parens,
    /// The name alone: a tag, a class or a flag.
    Bare,
}

pub(super) fn header_token(rest: &str) -> HeaderToken {
    let mut chars = rest.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let form = match c {
            ':' if chars.next_if(|(_, next)| *next == ':').is_some() => continue,
            ':' => TokenForm::Colon,
            '(' => TokenForm::Parens,
            c if c.is_whitespace() => TokenForm::Bare,
            _ => continue,
        };
        return HeaderToken { name_len: at, form };
    }
    HeaderToken {
        name_len: rest.len(),
        form: TokenForm::Bare,
    }
}

/// What a `(…)` at `open` of a header, after no attribute's name, should have been: the words of a `text` or a `span`, the value of an attribute, or, when it is `called` on the tag itself, nothing.
fn unnamed_parens(tag: &str, called: bool, header: &str, open: usize) -> String {
    let close = closing_paren(header, open);
    let inner = header[open + 1..close.unwrap_or(header.len())].trim();
    if !matches!(tag, "text" | "span") {
        return match (called && !tag.is_empty(), inner.is_empty()) {
            (true, true) => {
                format!("an element takes no parentheses: write `{tag}` alone")
            }
            (true, false) => format!(
                "an element takes no parentheses: name the attribute of `{tag}` it is the value of, `{tag} key:({inner})`, or write `{tag}:({inner})` if `{tag}` is an attribute of the element above"
            ),
            (false, _) => format!(
                "`({inner})` names no attribute: write the one it is the value of, `key:({inner})`"
            ),
        };
    }
    let around = format!(
        "{} {}",
        &header[..open],
        &header[close.map_or(header.len(), |close| close + 1)..]
    );
    let has_its_string =
        parse_element_header(&around, 0, 0, &[]).is_ok_and(|element| element.content.is_some());
    let inner = inner
        .split('\n')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ");
    let interpolated = match is_one_text(&format!("\"{{{inner}}}\"")) {
        true => format!("{{{inner}}}"),
        false => "{…}".to_string(),
    };
    if has_its_string {
        return format!(
            "a `{tag}` takes its words as one string, and this one has it: write `{interpolated}` inside that string, or name the attribute it is the value of, `key:({inner})`"
        );
    }
    let words = match inner.as_str() {
        "" => "\"…\"".to_string(),
        _ if is_one_text(&inner) => inner,
        _ => format!("\"{interpolated}\""),
    };
    format!("the words of a `{tag}` are a string: write `{tag} {words}`")
}

/// Whether `written` is one string of the markup and nothing else.
fn is_one_text(written: &str) -> bool {
    read_text(written, 0, written.len(), Braces::Code)
        .is_some_and(|text| text.faults.is_empty() && text.end == written.len())
}

/// Adds `attr`, written on `line`; `opens_line` when it is the first token of a continuation line.
fn push_attribute(
    element: &mut Element,
    attr: Attr,
    line: usize,
    opens_line: bool,
) -> Result<(), ParseError> {
    if element
        .attributes
        .iter()
        .any(|existing| existing.key == attr.key)
    {
        return Err(ParseError {
            message: format!("attribute `{}` is given twice", attr.key),
            line,
        });
    }
    if opens_line {
        element.continued_at.push(element.attributes.len());
    }
    element.attributes.push(attr);
    Ok(())
}

/// The value of a `key:value` pair, and where it stands.
pub(super) struct ColonValue {
    pub(super) value: Value,
    /// Where its text begins, past the quote of a string.
    pub(super) start: usize,
    /// Past it.
    pub(super) end: usize,
}

/// Reads the value of a `key:value` pair starting at `start`, just past the colon: a quoted string, whose `{` are what `braces` says, or a Rust expression running to the next space at delimiter depth 0. A value never runs past the end of `source`, so a caller reading inside a delimiter passes the source up to its closing one.
pub(super) fn read_colon_value(
    source: &str,
    key: &str,
    start: usize,
    line: usize,
    braces: Braces,
) -> Result<ColonValue, ParseError> {
    if source[start..].starts_with('|') {
        // A closure holds spaces at depth 0, so a bare one would run to end of line and swallow the attributes after it. Parenthesized, it is one value like any other.
        return Err(ParseError {
            message: format!(
                "`{key}:|…| …` runs to end of line and would swallow the attributes after it — parenthesize it: `{key}:(|…| …)`"
            ),
            line,
        });
    }

    if let Some(text) = read_string(source, start, line, braces)? {
        let read = text.read(source);
        if text.is_key {
            // A value is a Rust expression, and `t!` is the macro the Rust side already uses: it validates the key against the catalog at compile time. The content position keeps `t"…"`, because there the literal is the syntax.
            let key_named = read.as_str();
            return Err(ParseError {
                message: format!(
                    "`{key}:t\"{key_named}\"` is not a value — write the macro: `{key}:t!(\"{key_named}\")`"
                ),
                line,
            });
        }
        return Ok(ColonValue {
            value: Value::Quoted(read),
            start: text.inside_start(),
            end: text.end,
        });
    }

    // Unbalanced delimiters read to the end, leaving the malformed expression for rustc to reject.
    let end = value_end(source, start);
    let value = source[start..end].trim_end();
    check_hex_value(value, line)?;
    Ok(ColonValue {
        value: Value::Expr(value.to_string()),
        start,
        end,
    })
}

/// The string of the markup that starts at `start`, or why it cannot be read; `None` where none starts.
pub(super) fn read_string(
    source: &str,
    start: usize,
    line: usize,
    braces: Braces,
) -> Result<Option<WrittenText>, ParseError> {
    let text = read_text(source, start, source.len(), braces);
    match text.as_ref().and_then(|text| text.faults.first()) {
        Some(fault) => Err(ParseError {
            message: fault.message(),
            line,
        }),
        None => Ok(text),
    }
}

/// The keys whose `key(…)` form is a grammar of its own rather than a Rust value.
///
/// Three shapes, all of them space-separated and none of them Rust: `transition`'s clause list, the nested attribute lists of the state styles, and the track/edge/button lists (`cols(240 1fr auto)`, `stroke_width(0 0 1 0)`, `drag_button(secondary auxiliary)`). Everything else is a value and takes the colon — which is what makes the spelling say which world you are in.
pub(crate) fn is_directive(key: &str) -> bool {
    matches!(
        key,
        "transition"
            | "hover_style"
            | "active_style"
            | "disabled_style"
            | "focus_style"
            | "cols"
            | "stroke_width"
            | "drag_button"
    )
}

#[cfg(test)]
#[path = "view.header.test.rs"]
mod header_tests;

#[cfg(test)]
#[path = "view.continuation.test.rs"]
mod continuation_tests;

/// What a `[view "name" with:(name: Type, …)]` header says, its positions counted from where the header begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedViewHeader {
    /// The name placements call it by.
    pub name: String,
    /// Where `name` begins, past its quote.
    pub name_start: usize,
    /// The values its placements hand it.
    pub params: Vec<ViewParam>,
}

/// Reads the header of a named view, or says why it is none.
pub fn parse_named_view_header(header: &str) -> Result<NamedViewHeader, String> {
    const USAGE: &str = "a named view is `[view \"name\"]`, its name a quoted identifier, or `[view \"name\" with:(name: Type, …)]` where its placements hand it values";
    let malformed = || USAGE.to_string();
    let rest = crate::lexer::strip_named_view_header(header).ok_or_else(malformed)?;
    let quoted = rest.text.strip_prefix('"').ok_or_else(malformed)?;
    let (name, after) = quoted.split_once('"').ok_or_else(malformed)?;
    if !is_identifier(name) {
        return Err(malformed());
    }
    let name_start = rest.offset + 1;
    let list = after.trim();
    let params = match list.is_empty() {
        true => Vec::new(),
        false => {
            let list_start = name_start + name.len() + 1 + (after.len() - after.trim_start().len());
            let within = list
                .strip_prefix("with:(")
                .and_then(|list| list.strip_suffix(')'))
                .ok_or_else(malformed)?;
            view_params(within, list_start + "with:(".len())?
        }
    };
    Ok(NamedViewHeader {
        name: name.to_string(),
        name_start,
        params,
    })
}

/// Each `name: Type` of `list`, which begins at `start`.
fn view_params(list: &str, start: usize) -> Result<Vec<ViewParam>, String> {
    let mut params: Vec<ViewParam> = Vec::new();
    for (at, written) in comma_separated(list) {
        let (name, ty) = split_once_colon(written)
            .map(|(name, ty)| (name.trim(), ty))
            .filter(|(name, ty)| is_identifier(name) && !ty.trim().is_empty())
            .ok_or_else(|| {
                format!("`{written}` is no value a view is handed: write its name and its type, `value: RwSignal<f32>`")
            })?;
        if name == "props" {
            return Err("`props` is the component's own, which every named view reads already: name the value something else".to_string());
        }
        if params.iter().any(|param| param.name == name) {
            return Err(format!("`with:` names `{name}` twice"));
        }
        let ty_at = at + written.len() - ty.trim_start().len();
        params.push(ViewParam {
            name: name.to_string(),
            ty: ty.trim().to_string(),
            name_start: start + at,
            ty_start: start + ty_at,
        });
    }
    if params.is_empty() {
        return Err("`with:()` names no value: leave it out".to_string());
    }
    Ok(params)
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
