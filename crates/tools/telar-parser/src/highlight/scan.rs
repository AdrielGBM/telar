//! The one pass over the bytes of a source that every zone is classified by: Rust wherever Rust is written, and the markup of `[view]` and `[style]` around it.

use std::ops::Range;

use super::SyntaxKind;
use crate::parser::{ControlFlowKeyword, continues_element, is_directive};

const KEYWORDS: [&str; 51] = [
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while",
];

/// Where a stretch of Rust ends, short of the limit it is given.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Until {
    /// At the limit.
    End,
    /// At a closing bracket that closes nothing the stretch opened.
    Close,
    /// At whitespace outside any bracket, where a markup value ends.
    Space,
}

/// Whether Rust is written on its own or inside markup, where a `$` reads a value and a number may carry a `%`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Context {
    Rust,
    Markup,
}

pub(super) struct Scan<'a> {
    src: &'a str,
    bytes: &'a [u8],
    arms: &'a [bool],
    line_starts: Vec<usize>,
    pub(super) out: Vec<(Range<usize>, SyntaxKind)>,
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_blank(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

impl<'a> Scan<'a> {
    pub(super) fn new(src: &'a str, arms: &'a [bool], line_starts: Vec<usize>) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            arms,
            line_starts,
            out: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, range: Range<usize>, kind: SyntaxKind) {
        if range.start < range.end {
            self.out.push((range, kind));
        }
    }

    fn at(&self, at: usize) -> Option<u8> {
        self.bytes.get(at).copied()
    }

    fn starts_with(&self, at: usize, text: &str) -> bool {
        self.src.as_bytes()[at.min(self.src.len())..].starts_with(text.as_bytes())
    }

    fn ident_end(&self, from: usize) -> usize {
        from + self.bytes[from..]
            .iter()
            .take_while(|&&byte| is_ident(byte))
            .count()
    }

    fn skip_blank(&self, from: usize, limit: usize) -> usize {
        from + self.bytes[from..limit]
            .iter()
            .take_while(|&&byte| is_blank(byte))
            .count()
    }

    /// Where the line holding `at` ends, before its newline and any carriage return.
    fn line_end(&self, at: usize) -> usize {
        let end = self.bytes[at..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(self.bytes.len(), |found| at + found);
        match end > at && self.bytes[end - 1] == b'\r' {
            true => end - 1,
            false => end,
        }
    }

    fn line_of(&self, at: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= at) - 1
    }

    fn char_len(&self, at: usize) -> usize {
        self.src[at..].chars().next().map_or(1, char::len_utf8)
    }

    pub(super) fn rust(
        &mut self,
        from: usize,
        limit: usize,
        until: Until,
        context: Context,
    ) -> usize {
        let mut at = from;
        let mut depth = 0usize;
        let mut after_fn = false;
        while at < limit {
            let byte = self.bytes[at];
            let next = self.at(at + 1);
            at = match byte {
                b' ' | b'\t' | b'\r' | b'\n' => {
                    if until == Until::Space && depth == 0 {
                        return at;
                    }
                    at + 1
                }
                b'/' if next == Some(b'/') => {
                    let end = self.line_end(at).min(limit);
                    self.push(at..end, SyntaxKind::Comment);
                    end
                }
                b'/' if next == Some(b'*') => {
                    let end = self.block_comment_end(at, limit);
                    self.push(at..end, SyntaxKind::Comment);
                    end
                }
                b'"' => {
                    let end = self.quoted_end(at + 1, limit);
                    self.push(at..end, SyntaxKind::String);
                    end
                }
                b'\'' => self.quote(at, limit),
                b'#' if next == Some(b'[')
                    || (next == Some(b'!') && self.at(at + 2) == Some(b'[')) =>
                {
                    let end = self.bracket_end(at, limit);
                    self.push(at..end, SyntaxKind::Attribute);
                    end
                }
                b'$' if context == Context::Markup && next.is_some_and(is_ident_start) => {
                    self.read(at)
                }
                b'0'..=b'9' if self.src[..at].ends_with('.') && !self.src[..at].ends_with("..") => {
                    self.ident_end(at)
                }
                b'0'..=b'9' => self.number(at, limit, context),
                byte if is_ident_start(byte) => {
                    if let Some(end) = self.prefixed_string(at, limit) {
                        self.push(at..end, SyntaxKind::String);
                        end
                    } else {
                        let end = self.word(at, after_fn);
                        after_fn = &self.src[at..end] == "fn";
                        end
                    }
                }
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    at + 1
                }
                b')' | b']' | b'}' => {
                    if depth == 0 && until == Until::Close {
                        return at;
                    }
                    depth = depth.saturating_sub(1);
                    at + 1
                }
                _ => at + self.char_len(at),
            };
        }
        limit
    }

    fn block_comment_end(&self, from: usize, limit: usize) -> usize {
        let mut depth = 0usize;
        let mut at = from;
        while at < limit {
            if self.starts_with(at, "/*") {
                depth += 1;
                at += 2;
            } else if self.starts_with(at, "*/") {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return at;
                }
            } else {
                at += 1;
            }
        }
        limit
    }

    /// Past the closing quote of a string whose text starts at `from`, escapes skipped.
    fn quoted_end(&self, from: usize, limit: usize) -> usize {
        let mut at = from;
        while at < limit {
            match self.bytes[at] {
                b'\\' => at += 2,
                b'"' => return at + 1,
                _ => at += 1,
            }
        }
        limit
    }

    /// Past the closing quote of a character literal opened at `quote`, or `None` where the quote opens a lifetime.
    fn char_end(&self, quote: usize, limit: usize) -> Option<usize> {
        let first = quote + 1;
        let close = match self.at(first).filter(|_| first < limit)? {
            b'\\' => {
                let from = (first + 2).min(limit);
                from + self.bytes[from..limit.min(self.line_end(first)).max(from)]
                    .iter()
                    .position(|&byte| byte == b'\'')?
            }
            b'\'' | b'\n' => return None,
            _ => first + self.char_len(first),
        };
        (close < limit && self.at(close) == Some(b'\'')).then_some(close + 1)
    }

    /// A character literal, or a lifetime, which is left plain.
    fn quote(&mut self, at: usize, limit: usize) -> usize {
        match self.char_end(at, limit) {
            Some(end) => {
                self.push(at..end, SyntaxKind::String);
                end
            }
            None if self.at(at + 1).is_some_and(is_ident_start) => self.ident_end(at + 1),
            None => at + 1,
        }
    }

    /// Past the end of a byte, C or raw string at `at`, or of a byte literal.
    fn prefixed_string(&self, at: usize, limit: usize) -> Option<usize> {
        if at > 0 && is_ident(self.bytes[at - 1]) {
            return None;
        }
        let prefix = ["br", "cr", "b", "c", "r"]
            .into_iter()
            .find(|prefix| self.src[at..limit].starts_with(prefix))?;
        let quote = at + prefix.len();
        if prefix.ends_with('r') {
            let hashes = self.bytes[quote..limit]
                .iter()
                .take_while(|&&byte| byte == b'#')
                .count();
            let open = quote + hashes;
            if open >= limit || self.at(open) != Some(b'"') {
                return None;
            }
            let closing = format!("\"{}", "#".repeat(hashes));
            return Some(
                self.src[open + 1..limit]
                    .find(&closing)
                    .map_or(limit, |found| open + 1 + found + closing.len()),
            );
        }
        match self.at(quote).filter(|_| quote < limit) {
            Some(b'"') => Some(self.quoted_end(quote + 1, limit)),
            Some(b'\'') if prefix == "b" => self.char_end(quote, limit),
            _ => None,
        }
    }

    fn bracket_end(&self, from: usize, limit: usize) -> usize {
        let mut depth = 0usize;
        let mut at = from;
        while at < limit {
            match self.bytes[at] {
                b'"' => {
                    at = self.quoted_end(at + 1, limit);
                    continue;
                }
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return at + 1;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        limit
    }

    /// A `$name` read, and a prop's read with its field, `$props.label`, whole.
    fn read(&mut self, at: usize) -> usize {
        let mut end = self.ident_end(at + 1);
        if &self.src[at + 1..end] == "props" && self.at(end) == Some(b'.') {
            let field_end = self.ident_end(end + 1);
            if field_end > end + 1 {
                end = field_end;
            }
        }
        self.push(at..end, SyntaxKind::Read);
        end
    }

    fn number(&mut self, at: usize, limit: usize, context: Context) -> usize {
        let mut end = at;
        while end < limit {
            let byte = self.bytes[end];
            let fraction = byte == b'.'
                && self.at(end + 1).is_some_and(|next| next.is_ascii_digit())
                && self.bytes[at..end].iter().all(|&seen| seen != b'.');
            if !(is_ident(byte) || fraction) {
                break;
            }
            end += 1;
        }
        if context == Context::Markup && self.at(end) == Some(b'%') {
            end += 1;
        }
        self.push(at..end, SyntaxKind::Number);
        end
    }

    fn word(&mut self, at: usize, after_fn: bool) -> usize {
        let start = match self.starts_with(at, "r#") && self.at(at + 2).is_some_and(is_ident_start)
        {
            true => at + 2,
            false => at,
        };
        let end = self.ident_end(start);
        let word = &self.src[start..end];
        if start == at && KEYWORDS.contains(&word) {
            self.push(at..end, SyntaxKind::Keyword);
            return end;
        }
        match self.at(end) {
            Some(b'!') if self.at(end + 1) != Some(b'=') => {
                self.push(at..end + 1, SyntaxKind::Function);
                return end + 1;
            }
            Some(b'(') => self.push(at..end, SyntaxKind::Function),
            _ if after_fn => self.push(at..end, SyntaxKind::Function),
            _ if names_a_type(word) => self.push(at..end, SyntaxKind::Type),
            _ => {}
        }
        end
    }

    pub(super) fn view_line(&mut self, start: usize, limit: usize) -> usize {
        let line_end = self.line_end(start).min(limit);
        let first = self.skip_blank(start, line_end);
        if first == line_end {
            return line_end;
        }
        if self.starts_with(first, "//") {
            self.push(first..line_end, SyntaxKind::Comment);
            return line_end;
        }
        if self.arms[self.line_of(first)] {
            return self.rust(first, line_end, Until::End, Context::Markup);
        }
        let word_end = self.ident_end(first);
        let ends_word = word_end > first
            && self
                .at(word_end)
                .is_none_or(|byte| word_end == line_end || is_blank(byte));
        if let Some(keyword) =
            ControlFlowKeyword::of(&self.src[first..word_end]).filter(|&keyword| {
                ends_word
                    || (keyword == ControlFlowKeyword::Else && self.starts_with(word_end, "//"))
            })
        {
            self.push(first..word_end, SyntaxKind::ControlFlow);
            let mut rest = word_end;
            let condition = self.skip_blank(word_end, line_end);
            if keyword == ControlFlowKeyword::Else
                && &self.src[condition..self.ident_end(condition)] == "if"
            {
                self.push(condition..condition + 2, SyntaxKind::ControlFlow);
                rest = condition + 2;
            }
            return self.rust(rest, line_end, Until::End, Context::Markup);
        }
        if continues_element(&self.src[first..line_end]) {
            return self.attributes(first, limit, false);
        }
        if ends_word && is_ident_start(self.bytes[first]) {
            self.push(first..word_end, SyntaxKind::Tag);
            return self.attributes(word_end, limit, false);
        }
        self.attributes(first, limit, false)
    }

    /// The attributes of an element, from `from` to the end of its line, or the `)` closing a directive when `closed`.
    fn attributes(&mut self, from: usize, limit: usize, closed: bool) -> usize {
        let mut at = from;
        loop {
            at = self.skip_blank(at, limit);
            let Some(byte) = self.at(at).filter(|_| at < limit) else {
                return at.min(limit);
            };
            if byte == b'\n' || byte == b'\r' || (closed && byte == b')') {
                return at;
            }
            let before = at;
            at = if self.string_starts(at) {
                self.markup_string(at, limit)
            } else if byte == b'@' {
                self.class(at)
            } else if is_ident_start(byte) {
                self.attribute(at, limit, closed)
            } else {
                self.value(at, limit)
            };
            if at == before {
                at += self.char_len(at);
            }
        }
    }

    fn attribute(&mut self, at: usize, limit: usize, closed: bool) -> usize {
        let key_end = self.ident_end(at);
        match self.at(key_end) {
            Some(b':') if self.at(key_end + 1) != Some(b':') => {
                self.push(at..key_end, SyntaxKind::Attribute);
                self.value(key_end + 1, limit)
            }
            Some(b'(') if is_directive(&self.src[at..key_end]) => {
                self.push(at..key_end, SyntaxKind::Attribute);
                let end = self.attributes(key_end + 1, limit, true);
                end + usize::from(self.at(end) == Some(b')'))
            }
            None => {
                self.push(at..key_end, SyntaxKind::Attribute);
                key_end
            }
            Some(byte) if byte.is_ascii_whitespace() || (closed && byte == b')') => {
                self.push(at..key_end, SyntaxKind::Attribute);
                key_end
            }
            Some(_) => self.value(at, limit),
        }
    }

    fn class(&mut self, at: usize) -> usize {
        let end = at
            + 1
            + self.bytes[at + 1..]
                .iter()
                .take_while(|&&byte| is_ident(byte) || byte == b'-')
                .count();
        if end > at + 1 {
            self.push(at..end, SyntaxKind::Class);
        }
        end
    }

    fn value(&mut self, at: usize, limit: usize) -> usize {
        match self.at(at).filter(|_| at < limit) {
            Some(b'(') => {
                let close = self.rust(at + 1, limit, Until::Close, Context::Markup);
                let after = close + usize::from(close < limit && self.at(close) == Some(b')'));
                match self.at(after) {
                    Some(byte) if after < limit && !byte.is_ascii_whitespace() => {
                        self.rust(after, limit, Until::Space, Context::Markup)
                    }
                    _ => after,
                }
            }
            Some(b'#') => {
                let end = at
                    + self.bytes[at..limit]
                        .iter()
                        .take_while(|&&byte| byte == b'#' || byte.is_ascii_alphanumeric())
                        .count();
                self.push(at..end, SyntaxKind::Number);
                end
            }
            Some(_) if self.string_starts(at) => self.markup_string(at, limit),
            Some(_) => self.rust(at, limit, Until::Space, Context::Markup),
            None => at,
        }
    }

    fn string_starts(&self, at: usize) -> bool {
        let quote = |at: usize| {
            self.at(at) == Some(b'"')
                || (self.at(at) == Some(b'r') && self.at(at + 1) == Some(b'"'))
        };
        quote(at) || (self.at(at) == Some(b't') && quote(at + 1))
    }

    /// A markup string: its text, and the Rust of each `{…}` it interpolates. A `t"…"` names a translation key, and a raw `r"…"` interpolates nothing.
    fn markup_string(&mut self, start: usize, limit: usize) -> usize {
        let key = self.at(start) == Some(b't');
        let quote = start + usize::from(key);
        let limit = limit.min(self.line_end(quote));
        if self.at(quote) == Some(b'r') {
            let end = self.src[quote + 2..limit]
                .find('"')
                .map_or(limit, |found| quote + 2 + found + 1);
            self.push(start..end, SyntaxKind::String);
            return end;
        }
        let mut text = start;
        let mut at = quote + 1;
        while at < limit {
            match self.bytes[at] {
                b'\\' => at += 2,
                b'"' => {
                    self.push(text..at + 1, SyntaxKind::String);
                    return at + 1;
                }
                b'{' if !key && self.at(at + 1) == Some(b'{') => at += 2,
                b'{' if !key => {
                    self.push(text..at + 1, SyntaxKind::String);
                    at = self.rust(at + 1, limit, Until::Close, Context::Markup);
                    text = at;
                    at += 1;
                }
                _ => at += 1,
            }
        }
        self.push(text..limit, SyntaxKind::String);
        limit
    }

    pub(super) fn style_line(&mut self, start: usize) {
        let line_end = self.line_end(start);
        let mut at = self.skip_blank(start, line_end);
        if at == line_end {
            return;
        }
        if self.starts_with(at, "//") {
            self.push(at..line_end, SyntaxKind::Comment);
            return;
        }
        if self.starts_with(at, "use ") {
            self.rust(at, line_end, Until::End, Context::Rust);
            return;
        }
        if self.starts_with(at, "pub ") {
            self.push(at..at + 3, SyntaxKind::Keyword);
            at = self.skip_blank(at + 3, line_end);
        }
        if self.at(at) == Some(b'@') {
            let end = self.class(at);
            if self.at(end) == Some(b':') {
                self.attributes(end + 1, line_end, false);
            }
            return;
        }
        let key_end = self.ident_end(at);
        if key_end > at && self.at(key_end) == Some(b':') {
            self.push(at..key_end, SyntaxKind::Attribute);
            self.rust(key_end + 1, line_end, Until::End, Context::Markup);
        }
    }
}

/// Whether a Rust name names a type, as Rust's own naming has it: capitalized, and not a constant in capitals.
fn names_a_type(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_uppercase())
        && (word.len() == 1 || word.chars().any(|c| c.is_ascii_lowercase()))
}
