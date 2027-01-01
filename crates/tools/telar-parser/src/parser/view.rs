//! `[view]` section: the indentation-based element tree (elements, `if`/`for`/`let` nodes).

use std::ops::Range;

use super::header::{Tokens, comma_separated, top_level_position};
use super::style::check_hex_value;
use super::{Parser, split_once_colon};
use crate::ast::*;
use crate::error::ParseError;
use crate::lexer::{Line, Section, lex};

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
        let header = &self.lines[self.pos..extent.end];
        let continuation_starts: Vec<usize> = extent
            .continuations
            .iter()
            .map(|&at| self.lines[at].content_start - head.content_start)
            .collect();
        let mut element = parse_element_header(
            &join_header(header),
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
enum NodeKind {
    Comment,
    If,
    For,
    Match,
    Let,
    Element,
}

impl NodeKind {
    fn of(content: &str) -> Self {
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

/// The lines an element header spans, from the one it begins on.
struct HeaderExtent {
    /// Index past the header's last line.
    end: usize,
    /// The indices of the lines that continue its attribute list, as opposed to those a value's open delimiters carried it onto.
    continuations: Vec<usize>,
}

/// How far the element header that begins at `lines[start]` runs: on while a value's delimiters are still open, and over each following line indented deeper than the element that opens with an attribute, blank lines between them included.
fn header_extent(lines: &[Line], start: usize) -> HeaderExtent {
    let indent = lines[start].indent;
    let mut delimiters = Delimiters::default();
    lines[start]
        .content
        .chars()
        .for_each(|c| delimiters.feed(c));
    let mut end = start + 1;
    let mut continuations = Vec::new();
    loop {
        let next = if delimiters.is_open() {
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
        delimiters.feed('\n');
        line.content.chars().for_each(|c| delimiters.feed(c));
        end = next + 1;
    }
    HeaderExtent { end, continuations }
}

/// Joins the lines of one header into the text it is tokenized from.
///
/// The join reproduces the source byte for byte from the first line's content on — the gap between one line's content and the next becomes a newline and spaces of exactly the width it occupied — so every span still points at the `.rsx` byte the author typed and every newline at a line they broke, which is what keeps a diagnostic on the right line and column when the attribute sits three lines below its tag.
fn join_header(lines: &[Line]) -> String {
    let mut content = lines[0].content.clone();
    let mut end = lines[0].content_start + content.len();
    for next in &lines[1..] {
        let gap = next.content_start - end;
        content.push('\n');
        content.push_str(&" ".repeat(gap - 1));
        content.push_str(&next.content);
        end = next.content_start + next.content.len();
    }
    content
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
            let chars: Vec<char> = value.chars().collect();
            let (words, ..) =
                read_colon_value(&chars, name, 0, 0).map_err(|error| error.message)?;
            if clause.copies.replace(words).is_some() {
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
/// `content` is the header as [`join_header`] joins it, `line` the line it begins on, and `continuation_starts` the byte offsets within it where a continuation line begins, which mark the attribute opening each.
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

    let chars: Vec<char> = content.chars().collect();
    let line_at = |idx: usize| line + chars[..idx].iter().filter(|&&c| c == '\n').count();
    let mut i = 0;
    let len = chars.len();
    let mut first = true;

    while i < len {
        while i < len && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let token_line = line_at(i);
        let opens_line = continuation_starts.contains(&byte_at(&chars, i));

        if let Some((str_at, is_key)) = string_start(&chars, i) {
            let (text, next, content_at) =
                read_string_value(&chars, str_at).ok_or_else(|| ParseError {
                    message: "unterminated string literal".to_string(),
                    line: token_line,
                })?;
            if element.content.is_some() {
                return Err(ParseError {
                    message: "an element takes one content string, found a second".to_string(),
                    line: token_line,
                });
            }
            element.content = Some(text);
            element.content_start = content_start + byte_at(&chars, content_at);
            element.content_i18n = is_key;
            i = next;
            continue;
        }

        let token_start = i;
        let mut j = i;
        let mut colon_at: Option<usize> = None;
        let mut paren_at: Option<usize> = None;
        while j < len && !chars[j].is_whitespace() {
            if chars[j] == ':' {
                if chars.get(j + 1) == Some(&':') {
                    j += 2;
                    continue;
                }
                colon_at = Some(j);
                break;
            }
            // `key(…)` is the directive form, and nothing else. A directive has a grammar of its own — space-separated clauses, or a nested attribute list — so it is not Rust and cannot go through the colon. Every value does: `key:expr`, parenthesized when it holds a top-level space.
            if chars[j] == '(' {
                let key: String = chars[token_start..j].iter().collect();
                if key.is_empty() || (first && !is_directive(&key)) {
                    let tag = if first { &key } else { &element.tag };
                    return Err(ParseError {
                        message: unnamed_parens(tag, first, &chars, j),
                        line: token_line,
                    });
                }
                if !is_directive(key.trim()) {
                    return Err(ParseError {
                        message: format!(
                            "`{0}(…)` is the directive form, and `{0}` is a value — write `{0}:(…)`",
                            key.trim()
                        ),
                        line: token_line,
                    });
                }
                paren_at = Some(j);
                break;
            }
            j += 1;
        }

        if let Some(paren) = paren_at {
            let key: String = chars[token_start..paren].iter().collect();
            let (value, next) = read_balanced_parens(&chars, paren).ok_or_else(|| ParseError {
                message: "unterminated `(` in attribute value".to_string(),
                line: token_line,
            })?;
            // To the first non-space char inside the parens, matching the colon form.
            let mut vs = paren + 1;
            while vs < len && chars[vs].is_whitespace() {
                vs += 1;
            }
            push_attribute(
                &mut element,
                Attr {
                    key: key.trim().to_string(),
                    value: Value::Directive(value.trim().to_string()),
                    value_start: content_start + byte_at(&chars, vs),
                },
                token_line,
                opens_line,
            )?;
            i = next;
            continue;
        }

        if let Some(colon) = colon_at {
            let key: String = chars[token_start..colon].iter().collect();
            let (value, next, text_at) =
                read_colon_value(&chars, key.trim(), colon + 1, token_line)?;
            push_attribute(
                &mut element,
                Attr {
                    key: key.trim().to_string(),
                    value,
                    value_start: content_start + byte_at(&chars, text_at),
                },
                token_line,
                opens_line,
            )?;
            i = next;
            continue;
        }

        let token: String = chars[token_start..j].iter().collect();
        i = j;

        if first {
            if token.starts_with('[') {
                return Err(ParseError {
                    message: format!(
                        "`{token}` opens no section: a header is one of the sections of the file, on one line that ends with its `]`, e.g. `[preview \"Name\"]`"
                    ),
                    line: token_line,
                });
            }
            element.tag = token;
            first = false;
            continue;
        }

        if let Some(class) = token.strip_prefix('@') {
            element.classes.push(class.to_string());
        } else {
            push_attribute(
                &mut element,
                Attr {
                    key: token,
                    value: Value::Flag,
                    value_start: content_start + byte_at(&chars, token_start),
                },
                token_line,
                opens_line,
            )?;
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

/// What a `(…)` at `open` of a header, after no attribute's name, should have been: the words of a `text` or a `span`, the value of an attribute, or, when it is `called` on the tag itself, nothing.
fn unnamed_parens(tag: &str, called: bool, chars: &[char], open: usize) -> String {
    let (inner, end) = read_balanced_parens(chars, open)
        .unwrap_or_else(|| (chars[open + 1..].iter().collect(), chars.len()));
    let inner = inner.trim();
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
    let interpolated = format!("{{{}}}", inner.replace('\\', "\\\\").replace('"', "\\\""));
    let around: String = chars[..open]
        .iter()
        .chain(&[' '])
        .chain(&chars[end..])
        .collect();
    let has_its_string =
        parse_element_header(&around, 0, 0, &[]).is_ok_and(|element| element.content.is_some());
    let literal: Vec<char> = inner.chars().collect();
    let is_a_string = string_start(&literal, 0)
        .and_then(|(at, _)| read_string_value(&literal, at))
        .is_some_and(|(_, end, _)| end == literal.len());
    if inner.contains('}') && !is_a_string {
        let (named, hole) = match inner.contains('$') {
            true => (
                format!(
                    "`let words = memo(move || …)` on the line above, of `{inner}` with `x.get()` for `$x`"
                ),
                "{$words}",
            ),
            false => (
                format!("`let words = {inner}` on the line above"),
                "{words}",
            ),
        };
        let used = match has_its_string {
            true => format!("`{hole}` inside the string it has"),
            false => format!("`{tag} \"{hole}\"`"),
        };
        return format!(
            "a `{{…}}` in the words of a `{tag}` ends at its first `}}`: write {named}, and {used}"
        );
    }
    if has_its_string {
        return format!(
            "a `{tag}` takes its words as one string, and this one has it: write `{interpolated}` inside that string, or name the attribute it is the value of, `key:({inner})`"
        );
    }
    let words = match inner {
        "" => "\"…\"".to_string(),
        _ if is_a_string => inner.to_string(),
        _ => format!("\"{interpolated}\""),
    };
    format!("the words of a `{tag}` are a string: write `{tag} {words}`")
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

/// Reads the value of a `key:value` pair starting at `val_start`, just past the colon: a quoted string, or a Rust expression running to the next space at delimiter depth 0. Returns the value, the index past it, and the char index where its text begins. A value never runs past the end of `chars`, so a caller reading inside a delimiter passes the slice up to its closing one.
pub(super) fn read_colon_value(
    chars: &[char],
    key: &str,
    val_start: usize,
    line: usize,
) -> Result<(Value, usize, usize), ParseError> {
    if chars.get(val_start) == Some(&'|') {
        // A closure holds spaces at depth 0, so a bare one would run to end of line and swallow the attributes after it. Parenthesized, it is one value like any other.
        return Err(ParseError {
            message: format!(
                "`{key}:|…| …` runs to end of line and would swallow the attributes after it — parenthesize it: `{key}:(|…| …)`"
            ),
            line,
        });
    }

    if let Some((str_at, is_key)) = string_start(chars, val_start) {
        let (text, next, content_at) =
            read_string_value(chars, str_at).ok_or_else(|| ParseError {
                message: "unterminated string literal in attribute value".to_string(),
                line,
            })?;
        if is_key {
            // A value is a Rust expression, and `t!` is the macro the Rust side already uses: it validates the key against the catalog at compile time. The content position keeps `t"…"`, because there the literal is the syntax.
            return Err(ParseError {
                message: format!(
                    "`{key}:t\"{text}\"` is not a value — write the macro: `{key}:t!(\"{text}\")`"
                ),
                line,
            });
        }
        return Ok((Value::Quoted(text), next, content_at));
    }

    // Unbalanced delimiters read to the end, leaving the malformed expression for rustc to reject.
    let k = value_end(chars, val_start);
    let mut value: String = chars[val_start..k].iter().collect();
    value.truncate(value.trim_end().len());
    check_hex_value(&value, line)?;
    Ok((Value::Expr(value), k, val_start))
}

/// Byte offset within the original `content` string of the char at index `idx` (sum of the UTF-8 widths of the preceding chars). Converts a `Vec<char>` index into a source byte offset.
pub(super) fn byte_at(chars: &[char], idx: usize) -> usize {
    chars[..idx].iter().map(|c| c.len_utf8()).sum()
}

/// Reads a double-quoted string starting at `start`; interprets the C-style escapes `\"`, `\\`, `\n`, `\t`, `\r`, `\0` into their real characters (so a literal `"` inside content is written `\"`) and returns the decoded text plus the index past the closing quote. An unknown escape (`\d`) keeps both chars verbatim. `pub(super)` because `preview::parse_preview_header` reads the quoted preview name with it too.
pub(super) fn read_quoted(chars: &[char], start: usize) -> Option<(String, usize)> {
    debug_assert_eq!(chars.get(start), Some(&'"'));
    let mut i = start + 1;
    let mut out = String::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            match chars.get(i + 1) {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('0') => out.push('\0'),
                // Unknown escape: keep the backslash and the following char literally.
                Some(&other) => {
                    out.push('\\');
                    out.push(other);
                }
                // Dangling backslash at end of input: unterminated.
                None => return None,
            }
            i += 2;
            continue;
        }
        if c == '"' {
            return Some((out, i + 1));
        }
        out.push(c);
        i += 1;
    }
    None
}

/// Reads a raw string `r"…"` (`chars[start] == 'r'`, `chars[start + 1] == '"'`): the content is taken verbatim up to the next `"`, with NO escape processing, so `\` is a literal backslash — handy for Windows paths, regexes, or code snippets. A raw string cannot itself contain a `"`; use the escaped form (`"…\"…"`) for that. Returns the content and the index past the closing quote.
pub(super) fn read_raw_quoted(chars: &[char], start: usize) -> Option<(String, usize)> {
    debug_assert_eq!(chars.get(start), Some(&'r'));
    debug_assert_eq!(chars.get(start + 1), Some(&'"'));
    let mut i = start + 2;
    let mut out = String::new();
    while i < chars.len() {
        if chars[i] == '"' {
            return Some((out, i + 1));
        }
        out.push(chars[i]);
        i += 1;
    }
    None
}

/// Detects a string value starting at `i`: a plain `"…"`, raw `r"…"`, or an i18n key `t"…"`. Returns the index [`read_string_value`] should read from (past any `t` prefix) and whether it is an i18n key. `None` when no string begins at `i`. Only `t` *immediately* followed by a quote is a key marker, so a tag/token like `text` is never mistaken for one.
pub(super) fn string_start(chars: &[char], i: usize) -> Option<(usize, bool)> {
    let is_str = |k: usize| {
        chars.get(k) == Some(&'"') || (chars.get(k) == Some(&'r') && chars.get(k + 1) == Some(&'"'))
    };
    if is_str(i) {
        Some((i, false))
    } else if chars.get(i) == Some(&'t') && is_str(i + 1) {
        Some((i + 1, true))
    } else {
        None
    }
}

/// Reads a string value at `k` — an escaped `"…"` or a raw `r"…"`. Returns `(content, index past it, char index where the content begins)`, the last for source-map offsets. `None` if `k` is not a string start.
pub(super) fn read_string_value(chars: &[char], k: usize) -> Option<(String, usize, usize)> {
    if chars.get(k) == Some(&'"') {
        read_quoted(chars, k).map(|(s, next)| (s, next, k + 1))
    } else if chars.get(k) == Some(&'r') && chars.get(k + 1) == Some(&'"') {
        read_raw_quoted(chars, k).map(|(s, next)| (s, next, k + 2))
    } else {
        None
    }
}
/// The one delimiter rule of every header scan: `(` `[` `{` nest and a `"…"` string is opaque, so a space inside either never ends a token and a bracket inside a string is text.
#[derive(Default)]
pub(super) struct Delimiters {
    depth: i32,
    in_str: bool,
    escaped: bool,
}

impl Delimiters {
    pub(super) fn feed(&mut self, c: char) {
        if self.in_str {
            match (self.escaped, c) {
                (true, _) => self.escaped = false,
                (false, '\\') => self.escaped = true,
                (false, '"') => self.in_str = false,
                _ => {}
            }
            return;
        }
        match c {
            '"' => self.in_str = true,
            '(' | '[' | '{' => self.depth += 1,
            ')' | ']' | '}' => self.depth -= 1,
            _ => {}
        }
    }

    pub(super) fn at_top_level(&self) -> bool {
        self.depth <= 0 && !self.in_str
    }

    pub(super) fn is_open(&self) -> bool {
        self.depth > 0
    }
}

/// The index of the first whitespace at top level at or after `from`, or the end of `chars`: where a space-separated token starting at `from` ends.
pub(super) fn value_end(chars: &[char], from: usize) -> usize {
    let mut state = Delimiters::default();
    for (offset, &c) in chars[from..].iter().enumerate() {
        if c.is_whitespace() && state.at_top_level() {
            return from + offset;
        }
        state.feed(c);
    }
    chars.len()
}

/// Reads a balanced `( … )` group starting at `open` (which must be `(`). Returns the inner text with the outer parens stripped, plus the index past the closing `)`. Nested parens are balanced and parens inside a `"…"` string literal are ignored, so a closure body like `|| f(x)` is captured whole. `None` if unbalanced.
pub(super) fn read_balanced_parens(chars: &[char], open: usize) -> Option<(String, usize)> {
    debug_assert_eq!(chars.get(open), Some(&'('));
    let mut depth = 0usize;
    let mut in_str = false;
    let mut out = String::new();
    let mut i = open;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if c == '\\'
                && let Some(&n) = chars.get(i + 1)
            {
                out.push(n);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                out.push(c);
            }
            // The outermost `(` and its matching `)` are delimiters, not part of the value.
            '(' => {
                depth += 1;
                if depth > 1 {
                    out.push(c);
                }
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((out, i + 1));
                }
                out.push(c);
            }
            _ => out.push(c),
        }
        i += 1;
    }
    None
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
