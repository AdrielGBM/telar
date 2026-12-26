//! The names of a `.rsx` that hold a reactive value, and those its named views go by, with every place each is named: the one resolver behind the handle tokens, `$` completion, document-highlight, references and rename.
//!
//! A name counts only where the document says what it holds: a `[logic]` binding made by a reactive constructor or with a reactive type written on it, a prop declared with such a type, a `signals(…)` name inside its own preview, what a loop with a `key` or over a reading binds, what the pattern of an `if let` or a `match` that reads a signal binds, and a view `let` of the first kinds. A preview's `args(…)` names and the values a named view's `with:(…)` declares are resolved alongside them, as plain values where their type is none of a handle's, so they rename the same way. A name the view binds to anything else hides an outer one of the same name, and a name whose type only the compiler knows, a closure's parameter above all, is never taken for one.
//!
//! A preview builds in a fn of its own, so its body sees its own args but neither the component's `[logic]` nor its props.

use std::ops::Range;

use lsp_types::Range as TextRange;
use telar_parser::{
    ControlFlowKeyword, LoopItem, Section, clause_words, continues_element, is_preview_header,
    line_sections, match_arm_lines, parse_for_header, parse_named_view_header, section_opened_by,
};
use telar_project::naming::is_ident;
use telar_transpiler::{
    StructBody, arm_bindings, condition_bindings, let_bindings, scan_signals, struct_declaration,
};

use super::preview_header::{self, ArgList, TokenKind};
use crate::text::{name_range, utf16_to_byte};

/// The types a handle is held as, whichever way it reads or writes.
const HANDLE_TYPES: [&str; 5] = ["RwSignal", "ReadSignal", "Memo", "Reactive", "Binding"];

/// The calls, beside `signal` and `memo`, whose result is a handle.
const HANDLE_CONSTRUCTORS: [&str; 2] = ["Reactive::of", "Reactive::follow"];

/// Where a name is bound, which tells two bindings of the same name apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A `let` of `[logic]`, or of the Rust before any header.
    Logic,
    /// A field of the component's `struct Props`, named `props.<field>`.
    Prop,
    /// A named view, whose name the whole file shares: its header's, and every `view name`'s.
    View,
    /// A name a markup line declares, by that 0-based line: a preview header's `signals(…)` or `args(…)`, a named view's `with:(…)`, a loop with a `key` or over a reading, a pattern of a branch that reads a signal, a view `let`.
    Markup(u32),
}

/// What a bound name holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// A reactive value: written `$name` to read it, bare to hand it on or write to it.
    Handle,
    /// A plain value.
    Value,
    /// A subtree, placed with `view name`.
    View,
}

/// A name the document binds, resolved here rather than by rust-analyzer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub name: String,
    pub origin: Origin,
    pub holds: Holds,
}

/// How an occurrence spells its binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spelling {
    /// `$name` in markup.
    Read,
    /// `name` in markup, with no `$`.
    Bare,
    /// `name` where it stands for the value it reads: in the `key` of the loop that binds it, or in the guard of the arm that does.
    Value,
    /// A name in a preview header's `signals(…)`, `args(…)` or `controls(…)`, or in the header of a named view.
    Header,
    /// The name in the Rust of `[logic]`: its declaration and its uses.
    Rust,
}

/// One place a binding is named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    pub binding: Binding,
    pub spelling: Spelling,
    /// 0-based line.
    pub line: u32,
    /// Where the token begins on the line: at the `$` of a read, the `props.` of a prop.
    pub token_start: usize,
    /// Where the name itself begins, past any `$` or `props.`.
    pub name_start: usize,
}

impl Occurrence {
    fn name_end(&self) -> usize {
        self.name_start + self.binding.name.len()
    }

    fn covers(&self, line: u32, cursor: usize) -> bool {
        self.line == line && cursor >= self.token_start && cursor <= self.name_end()
    }

    /// The bytes of the line the whole token spans, `$` or `props.` included.
    pub fn token(&self) -> Range<usize> {
        self.token_start..self.name_end()
    }
}

/// Every place `source` names a binding it resolves, in document order.
pub fn occurrences(source: &str) -> Vec<Occurrence> {
    Document::of(source).walk(None).occurrences
}

/// The binding named at the cursor.
pub fn binding_at(source: &str, line: u32, character: u32) -> Option<Binding> {
    occurrence_at(source, line, character).map(|occurrence| occurrence.binding)
}

/// Every place `binding` is named, as the range of its name, past any `$` or `props.`.
pub fn binding_ranges(source: &str, binding: &Binding) -> Vec<TextRange> {
    let lines: Vec<&str> = source.lines().collect();
    occurrences(source)
        .into_iter()
        .filter(|occurrence| &occurrence.binding == binding)
        .map(|occurrence| name_range_of(&lines, &occurrence))
        .collect()
}

/// The range of the name at the cursor, for `prepareRename`.
pub fn name_range_at(source: &str, line: u32, character: u32) -> Option<TextRange> {
    let lines: Vec<&str> = source.lines().collect();
    occurrence_at(source, line, character).map(|occurrence| name_range_of(&lines, &occurrence))
}

/// The handles a `$` can read on 0-based `line`, by name.
pub fn readable_at(source: &str, line: u32) -> Vec<String> {
    Document::of(source).walk(Some(line)).readable
}

fn occurrence_at(source: &str, line: u32, character: u32) -> Option<Occurrence> {
    let text = source.lines().nth(line as usize)?;
    let cursor = utf16_to_byte(text, character);
    occurrences(source)
        .into_iter()
        .find(|occurrence| occurrence.covers(line, cursor))
}

fn name_range_of(lines: &[&str], occurrence: &Occurrence) -> TextRange {
    name_range(
        occurrence.line,
        lines[occurrence.line as usize],
        occurrence.name_start,
        occurrence.binding.name.len(),
    )
}

/// A document read once: its lines, what section each is in, which are `match` arms, and what its `[logic]` binds.
struct Document<'a> {
    lines: Vec<&'a str>,
    sections: Vec<Section>,
    arms: Vec<bool>,
    logic: Vec<String>,
    props: Vec<Prop>,
}

/// A prop declared with a handle type, and where its declaration names it.
struct Prop {
    name: String,
    line: u32,
    start: usize,
}

/// What a walk of the markup found.
struct Walked {
    occurrences: Vec<Occurrence>,
    readable: Vec<String>,
}

impl<'a> Document<'a> {
    fn of(source: &'a str) -> Self {
        let lines: Vec<&str> = source.lines().collect();
        let sections = line_sections(source);
        let logic: String = lines
            .iter()
            .zip(&sections)
            .filter(|(_, section)| is_logic(**section))
            .flat_map(|(line, _)| [line, "\n"])
            .collect();
        Self {
            props: reactive_props(&lines, &sections, &logic),
            logic: logic_handles(&logic),
            arms: match_arm_lines(source),
            lines,
            sections,
        }
    }

    fn walk(&self, probe: Option<u32>) -> Walked {
        let mut walk = Walk {
            document: self,
            region: Region::default(),
            scopes: Vec::new(),
            matches: Vec::new(),
            occurrences: self.logic_occurrences(),
        };
        let mut readable = Vec::new();
        for (i, (line, section)) in self.lines.iter().zip(&self.sections).enumerate() {
            let li = i as u32;
            let trimmed = line.trim();
            if section_opened_by(trimmed).is_some() {
                walk.enter(li, line);
            } else if *section == Section::View {
                if probe == Some(li) {
                    walk.leave_scopes_above(line);
                    readable = walk.readable();
                }
                walk.line(li, line);
            }
        }
        let mut occurrences = walk.occurrences;
        occurrences.sort_by_key(|occurrence| (occurrence.line, occurrence.token_start));
        Walked {
            occurrences,
            readable,
        }
    }

    /// Where the Rust of `[logic]` names each of its handles and each prop handle: a whole word that is no field of something else, and `props.<field>` or the field's declaration.
    fn logic_occurrences(&self) -> Vec<Occurrence> {
        let mut out = Vec::new();
        for (i, (line, section)) in self.lines.iter().zip(&self.sections).enumerate() {
            if !is_logic(*section) {
                continue;
            }
            for name in &self.logic {
                for start in whole_words(line, name).filter(|&at| !follows(line, at, ".")) {
                    out.push(Occurrence {
                        binding: logic_binding(name),
                        spelling: Spelling::Rust,
                        line: i as u32,
                        token_start: start,
                        name_start: start,
                    });
                }
            }
            for prop in &self.props {
                for start in whole_words(line, &prop.name).filter(|&at| follows(line, at, "props."))
                {
                    out.push(prop_occurrence(
                        prop,
                        Spelling::Rust,
                        i as u32,
                        start - 6,
                        start,
                    ));
                }
            }
        }
        for prop in &self.props {
            out.push(prop_occurrence(
                prop,
                Spelling::Rust,
                prop.line,
                prop.start,
                prop.start,
            ));
        }
        out
    }
}

fn is_logic(section: Section) -> bool {
    matches!(section, Section::Logic | Section::Unknown)
}

fn logic_binding(name: &str) -> Binding {
    Binding {
        name: name.to_string(),
        origin: Origin::Logic,
        holds: Holds::Handle,
    }
}

fn view_binding(name: &str) -> Binding {
    Binding {
        name: name.to_string(),
        origin: Origin::View,
        holds: Holds::View,
    }
}

fn prop_occurrence(
    prop: &Prop,
    spelling: Spelling,
    line: u32,
    token_start: usize,
    name_start: usize,
) -> Occurrence {
    Occurrence {
        binding: Binding {
            name: prop.name.clone(),
            origin: Origin::Prop,
            holds: Holds::Handle,
        },
        spelling,
        line,
        token_start,
        name_start,
    }
}

/// The names a block binds, seen by every line indented at least `from_indent`. A name bound to something this module does not resolve is `None`: it only hides an outer one.
struct Scope {
    from_indent: usize,
    names: Vec<(String, Option<Binding>)>,
}

/// The stretch of markup a header opens: the component's views, which see its `[logic]` and props, and a named one what it is handed too, or a preview, which sees its own args.
#[derive(Default)]
struct Region {
    component: bool,
    args: Vec<Binding>,
}

struct Walk<'d, 'a> {
    document: &'d Document<'a>,
    region: Region,
    scopes: Vec<Scope>,
    /// The `match`es the walk is inside, by their indent, and whether each reads a signal.
    matches: Vec<(usize, bool)>,
    occurrences: Vec<Occurrence>,
}

impl Walk<'_, '_> {
    fn enter(&mut self, li: u32, header: &str) {
        self.scopes.clear();
        if !is_preview_header(header.trim()) {
            self.region = Region {
                component: true,
                args: self.named_view(li, header),
            };
            return;
        }
        let tokens = preview_header::header_tokens(header);
        let declared: Vec<Binding> = tokens
            .iter()
            .filter_map(|token| {
                let holds = match token.kind {
                    TokenKind::ArgName(ArgList::Signals) => Holds::Handle,
                    TokenKind::ArgName(ArgList::Args) => Holds::Value,
                    _ => return None,
                };
                Some(Binding {
                    name: header[token.start..token.start + token.len].to_string(),
                    origin: Origin::Markup(li),
                    holds,
                })
            })
            .collect();
        for token in tokens {
            let name = &header[token.start..token.start + token.len];
            let Some(binding) = declared
                .iter()
                .find(|binding| binding.name == name)
                .filter(|_| matches!(token.kind, TokenKind::ArgName(_)))
            else {
                continue;
            };
            self.occurrences.push(Occurrence {
                binding: binding.clone(),
                spelling: Spelling::Header,
                line: li,
                token_start: token.start,
                name_start: token.start,
            });
        }
        self.region = Region {
            component: false,
            args: declared,
        };
    }

    /// Names what the header of a named view does, the view and each value it is handed, answering the values; nothing for any other header.
    fn named_view(&mut self, li: u32, header: &str) -> Vec<Binding> {
        let Ok(view) = parse_named_view_header(header.trim()) else {
            return Vec::new();
        };
        let lead = indent_of(header);
        let mut declare = |binding: &Binding, at: usize| {
            self.occurrences.push(Occurrence {
                binding: binding.clone(),
                spelling: Spelling::Header,
                line: li,
                token_start: lead + at,
                name_start: lead + at,
            });
        };
        declare(&view_binding(&view.name), view.name_start);
        view.params
            .into_iter()
            .map(|param| {
                let binding = Binding {
                    holds: match holds_handle(&param.ty) {
                        true => Holds::Handle,
                        false => Holds::Value,
                    },
                    name: param.name,
                    origin: Origin::Markup(li),
                };
                declare(&binding, param.name_start);
                binding
            })
            .collect()
    }

    fn leave_scopes_above(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let indent = indent_of(line);
        while self
            .scopes
            .last()
            .is_some_and(|scope| scope.from_indent > indent)
        {
            self.scopes.pop();
        }
        self.matches
            .retain(|(match_indent, _)| *match_indent < indent);
    }

    /// Whether the innermost `match` around the line reads a signal, so its arms bind readings.
    fn is_matching_a_reading(&self) -> bool {
        self.matches.last().is_some_and(|(_, reads)| *reads)
    }

    fn line(&mut self, li: u32, line: &str) {
        let content = line.trim();
        if content.is_empty() || content.starts_with("//") {
            return;
        }
        self.leave_scopes_above(line);
        let indent = indent_of(line);
        if self.document.arms[li as usize] {
            let names = arm_bindings(content).unwrap_or_default();
            if !self.is_matching_a_reading() {
                self.hide(indent + 1, names);
                return;
            }
            self.bind(li, indent + 1, names.clone());
            let guard = line.find(" if ").unwrap_or(line.len());
            self.scan(li, line, 0..guard);
            self.scan_values(li, line, guard..line.len(), &names);
            return;
        }
        let (keyword, rest) = content.split_once(' ').unwrap_or((content, ""));
        match keyword {
            "for" => {
                let Ok(header) = parse_for_header(rest) else {
                    return self.scan(li, line, 0..line.len());
                };
                let names = arm_bindings(&header.pattern).unwrap_or_default();
                match header.item() {
                    LoopItem::Signal => self.bind(li, indent + 1, names.clone()),
                    LoopItem::Value => self.hide(indent + 1, names.clone()),
                }
                let key = header
                    .key_expr
                    .map(|key| format!(" key {key}"))
                    .and_then(|key| Some((line.find(&key)?, key.len())))
                    .map_or(line.len()..line.len(), |(at, len)| at..at + len);
                self.scan(li, line, 0..key.start);
                self.scan_values(li, line, key.clone(), &names);
                self.scan(li, line, key.end..line.len());
            }
            "match" => {
                let clause = line.find(" as ").unwrap_or(line.len());
                self.matches.push((indent, line[..clause].contains('$')));
                let named = line[clause..].split_whitespace().nth(1);
                self.scan(li, line, 0..clause);
                self.hide(indent, named.map(str::to_string).into_iter().collect());
                self.scan(li, line, clause..line.len());
                self.scopes.pop();
            }
            "if" | "else" => {
                let condition = rest.strip_prefix("if ").unwrap_or(rest);
                let names = condition_bindings(condition).unwrap_or_default();
                let reads = condition.contains('$');
                self.scan_around_pattern(li, line, |walk| match reads {
                    true => walk.bind(li, indent + 1, names),
                    false => walk.hide(indent + 1, names),
                });
            }
            "let" => {
                let bare = content.replace('$', "");
                let names = let_bindings(&bare).unwrap_or_default();
                let handle = is_handle_let(&bare);
                self.scan_around_pattern(li, line, |walk| match handle {
                    true => walk.bind(li, indent, names),
                    false => walk.hide(indent, names),
                });
            }
            "view" => {
                let name: String = rest
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                let start = line.len() - rest.trim_start().len();
                let end = start + name.len();
                if is_ident(&name) {
                    self.occurrences.push(Occurrence {
                        binding: view_binding(&name),
                        spelling: Spelling::Bare,
                        line: li,
                        token_start: start,
                        name_start: start,
                    });
                }
                self.scan(li, line, end..line.len());
            }
            _ => self.scan(li, line, 0..line.len()),
        }
    }

    /// Binds names to handles declared on line `li`.
    fn bind(&mut self, li: u32, from_indent: usize, names: Vec<String>) {
        let names = names
            .into_iter()
            .map(|name| {
                let binding = Binding {
                    name: name.clone(),
                    origin: Origin::Markup(li),
                    holds: Holds::Handle,
                };
                (name, Some(binding))
            })
            .collect();
        self.push(from_indent, names);
    }

    /// Binds names to what this module does not resolve, which hides an outer binding of each.
    fn hide(&mut self, from_indent: usize, names: Vec<String>) {
        let names = names.into_iter().map(|name| (name, None)).collect();
        self.push(from_indent, names);
    }

    fn push(&mut self, from_indent: usize, names: Vec<(String, Option<Binding>)>) {
        if !names.is_empty() {
            self.scopes.push(Scope { from_indent, names });
        }
    }

    /// Scans a line that binds what it names before its `=`: what it names after is resolved in the scope around it, the pattern in the scope `bind` opens.
    fn scan_around_pattern(&mut self, li: u32, line: &str, bind: impl FnOnce(&mut Self)) {
        let pattern_end = assignment_at(line).unwrap_or(0);
        self.scan(li, line, pattern_end..line.len());
        bind(self);
        self.scan(li, line, 0..pattern_end);
    }

    /// Reads the part of a line that sees what its own pattern took for each of `names`, not the reading the body under it gets.
    fn scan_values(&mut self, li: u32, line: &str, range: Range<usize>, names: &[String]) {
        let from = self.occurrences.len();
        self.scan(li, line, range);
        for occurrence in &mut self.occurrences[from..] {
            if names.contains(&occurrence.binding.name) {
                occurrence.spelling = Spelling::Value;
            }
        }
    }

    /// What `name` is bound to here: `None` when it is unbound or bound to something unresolved.
    fn resolve(&self, name: &str) -> Option<Binding> {
        if let Some(found) = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.names.iter().rev().find(|(bound, _)| bound == name))
        {
            return found.1.clone();
        }
        if let Some(arg) = self.region.args.iter().find(|arg| arg.name == name) {
            return Some(arg.clone());
        }
        (self.region.component && self.document.logic.iter().any(|bound| bound == name))
            .then(|| logic_binding(name))
    }

    fn readable(&self) -> Vec<String> {
        let scoped = self
            .scopes
            .iter()
            .flat_map(|scope| scope.names.iter().map(|(name, _)| name));
        let args = self.region.args.iter().map(|arg| &arg.name);
        let logic = self.document.logic.iter().filter(|_| self.region.component);
        let mut names: Vec<String> = Vec::new();
        for name in logic.chain(args).chain(scoped) {
            let handle = self
                .resolve(name)
                .is_some_and(|binding| binding.holds == Holds::Handle);
            if handle && !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }

    fn scan(&mut self, li: u32, line: &str, within: Range<usize>) {
        let opens_with_pattern = self.document.arms[li as usize];
        let clauses = match opens_with_pattern {
            true => Vec::new(),
            false => clause_words_of(line),
        };
        for mention in mentions(line, opens_with_pattern) {
            if !within.contains(&mention.name_start) || clauses.contains(&mention.name_start) {
                continue;
            }
            let spelling = match mention.sigil_start == mention.name_start {
                true => Spelling::Bare,
                false => Spelling::Read,
            };
            let end = mention.name_start + mention.name.len();
            if mention.name == "props" && self.region.component {
                let prop = field_after(&line[end..])
                    .and_then(|field| self.document.props.iter().find(|prop| prop.name == field));
                if let Some(prop) = prop {
                    self.occurrences.push(prop_occurrence(
                        prop,
                        spelling,
                        li,
                        mention.sigil_start,
                        end + 1,
                    ));
                }
                continue;
            }
            if let Some(binding) = self.resolve(&mention.name) {
                self.occurrences.push(Occurrence {
                    binding,
                    spelling,
                    line: li,
                    token_start: mention.sigil_start,
                    name_start: mention.name_start,
                });
            }
        }
    }
}

/// Where the line of a `for` or a `match` writes a word that opens a clause of it.
fn clause_words_of(line: &str) -> Vec<usize> {
    let content = line.trim_start();
    let (word, rest) = content.split_once(' ').unwrap_or((content, ""));
    let after = line.len() - rest.len();
    ControlFlowKeyword::of(word)
        .map(|keyword| clause_words(keyword, rest))
        .unwrap_or_default()
        .into_iter()
        .map(|word| after + word.start)
        .collect()
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// A place in a markup line that may name a binding: a `$name` read or a bare `name`.
struct Mention {
    sigil_start: usize,
    name_start: usize,
    name: String,
}

/// Every `$ident` and every bare identifier in `line` that can name a binding: not a path or field segment, an attribute key, the element or keyword opening the line, or text in a string. A line that opens with an attribute continues an element's header, so its first token is an attribute like any other, and one that `opens_with_pattern` is a `match` arm.
fn mentions(line: &str, opens_with_pattern: bool) -> Vec<Mention> {
    let bytes = line.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let body = line.trim_start();
    let lead = line.len() - body.len();
    let first_token_end = match opens_with_pattern || continues_element(body) {
        true => lead,
        false => body
            .find(char::is_whitespace)
            .map_or(line.len(), |end| lead + end),
    };
    let mut out = Vec::new();
    let (mut in_str, mut depth, mut escaped) = (false, 0u32, false);
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if in_str && b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            in_str = !in_str;
            depth = 0;
        } else if in_str && b == b'{' {
            depth += 1;
        } else if in_str && b == b'}' {
            depth = depth.saturating_sub(1);
        } else if (!in_str || depth > 0) && (b == b'$' || is_ident(b)) {
            let sigil = b == b'$';
            let start = if sigil { i + 1 } else { i };
            let mut end = start;
            while end < bytes.len() && is_ident(bytes[end]) {
                end += 1;
            }
            let word_ok = end > start
                && (sigil || !bytes[start].is_ascii_digit())
                && (sigil || bare_position_ok(bytes, start, end, first_token_end));
            if word_ok {
                out.push(Mention {
                    sigil_start: i,
                    name_start: start,
                    name: line[start..end].to_string(),
                });
            }
            i = end.max(i + 1);
            continue;
        }
        i += 1;
    }
    out
}

fn bare_position_ok(bytes: &[u8], start: usize, end: usize, first_token_end: usize) -> bool {
    if end <= first_token_end {
        return false;
    }
    let before = start.checked_sub(1).map(|at| bytes[at]);
    if matches!(before, Some(b'.' | b'@' | b'#'))
        || (before == Some(b':') && start >= 2 && bytes[start - 2] == b':')
    {
        return false;
    }
    let is_key = bytes.get(end) == Some(&b':') && bytes.get(end + 1) != Some(&b':');
    !is_key
}

/// Where `name` begins as a whole word in `line`.
fn whole_words<'a>(line: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    let bytes = line.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    line.match_indices(name)
        .map(|(at, _)| at)
        .filter(move |&at| {
            let end = at + name.len();
            !name.is_empty()
                && (at == 0 || !is_ident(bytes[at - 1]))
                && (end == bytes.len() || !is_ident(bytes[end]))
        })
}

/// Whether `prefix` ends right before byte `at` of `line`.
fn follows(line: &str, at: usize, prefix: &str) -> bool {
    line[..at].ends_with(prefix)
}

/// The field a `.field` at the start of `rest` names.
fn field_after(rest: &str) -> Option<&str> {
    let field = rest.strip_prefix('.')?;
    let len = field
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(field.len());
    (len > 0).then(|| &field[..len])
}

/// The names `logic` binds to a handle, at whatever depth.
fn logic_handles(logic: &str) -> Vec<String> {
    let mut names: Vec<String> = scan_signals(logic).into_iter().map(|s| s.name).collect();
    for line in logic.lines() {
        let statement = line.trim();
        if let Some(name) = let_name(statement).filter(|_| is_handle_let(statement))
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// Whether a `let` statement binds a handle: a constructor that returns one, or a handle type written on the binding.
fn is_handle_let(statement: &str) -> bool {
    if !scan_signals(statement).is_empty() {
        return true;
    }
    let Some((binding, value)) = let_parts(statement) else {
        return false;
    };
    let annotated = binding
        .split_once(':')
        .is_some_and(|(_, written)| holds_handle(written));
    annotated
        || HANDLE_CONSTRUCTORS.iter().any(|name| {
            value
                .strip_prefix(name)
                .is_some_and(|call| call.starts_with('(') || call.starts_with("::<"))
        })
}

/// The one name a `let` binds, when it binds a single one.
fn let_name(statement: &str) -> Option<String> {
    let (binding, _) = let_parts(statement)?;
    let pattern = binding.split(':').next()?.trim();
    let name = pattern.strip_prefix("mut ").unwrap_or(pattern).trim();
    is_ident(name).then(|| name.to_string())
}

/// A `let` statement's pattern, with its type, and the value it is given: split at the first `=` outside the type's brackets.
fn let_parts(statement: &str) -> Option<(&str, &str)> {
    let rest = statement.strip_prefix("let ")?;
    let at = assignment_at(rest)?;
    Some((rest[..at].trim(), rest[at + 1..].trim()))
}

/// The byte index of the first `=` that assigns, outside brackets and a type's angle brackets: not part of `==`, `=>`, `<=`, `>=` or `!=`.
fn assignment_at(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' | b'(' | b'[' => depth += 1,
            b'>' if i > 0 && bytes[i - 1] == b'-' => {}
            b'>' | b')' | b']' => depth -= 1,
            b'=' if depth == 0
                && !matches!(bytes.get(i + 1), Some(b'=' | b'>'))
                && !(i > 0 && matches!(bytes[i - 1], b'=' | b'!' | b'<' | b'>')) =>
            {
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

/// The props declared with a handle type: the fields of the `struct Props` in the Rust of `[logic]`, with where each is declared.
fn reactive_props(lines: &[&str], sections: &[Section], logic: &str) -> Vec<Prop> {
    let Some(StructBody::Named(body)) =
        struct_declaration(logic, "Props").map(|declared| declared.body)
    else {
        return Vec::new();
    };
    let mut next = 0;
    lines
        .iter()
        .zip(sections)
        .enumerate()
        .filter(|(_, (_, section))| is_logic(**section))
        .filter_map(|(i, (line, _))| {
            let from = next;
            next += line.len() + 1;
            let column = body.start.saturating_sub(from);
            let declared = line.get(column..line.len().min(body.end.saturating_sub(from)))?;
            let field = without_visibility(declared.trim_start());
            let (name, written) = field.split_once(':')?;
            let written = written.split(['=', ',']).next().unwrap_or_default();
            let name = name.trim();
            (is_ident(name) && holds_handle(written)).then(|| Prop {
                name: name.to_string(),
                line: i as u32,
                start: column + declared.len() - field.len(),
            })
        })
        .collect()
}

fn without_visibility(line: &str) -> &str {
    ["pub(crate) ", "pub(super) ", "pub "]
        .iter()
        .find_map(|visibility| line.strip_prefix(visibility))
        .unwrap_or(line)
}

/// Whether a written type holds a handle: one of [`HANDLE_TYPES`], by any path, or an `Option` of one.
fn holds_handle(written: &str) -> bool {
    let written = written.trim();
    let outer = written.split('<').next().unwrap_or_default().trim();
    let name = outer.rsplit("::").next().unwrap_or(outer);
    match name {
        "Option" => written
            .split_once('<')
            .and_then(|(_, inner)| inner.rsplit_once('>'))
            .is_some_and(|(inner, _)| holds_handle(inner)),
        name => HANDLE_TYPES.contains(&name),
    }
}

#[cfg(test)]
#[path = "handles.test.rs"]
mod tests;
