//! Where a Rust literal or comment ends, for whatever reads past the Rust in a `.rsx`.

/// A literal or a comment read past.
pub(crate) struct Passed {
    /// Past its end, or the limit of the reading where it is never closed.
    pub(crate) end: usize,
    pub(crate) is_closed: bool,
}

impl Passed {
    fn to(end: Option<usize>, limit: usize) -> Self {
        Self {
            end: end.unwrap_or(limit),
            is_closed: end.is_some(),
        }
    }
}

/// Past the end of the literal that starts at `at`, `limit` where it is never closed, or `None` where none starts: a lifetime's quote opens none, nor does a prefix that ends a longer name.
pub fn literal_end(source: &str, at: usize, limit: usize) -> Option<usize> {
    literal(source, at, limit).map(|literal| literal.end)
}

/// Past the end of the comment that starts at `at`, the newline after a `//` left out, `limit` where a `/*` is never closed, or `None` where none starts.
pub fn comment_end(source: &str, at: usize, limit: usize) -> Option<usize> {
    comment(source, at, limit).map(|comment| comment.end)
}

/// The literal that starts at `at`, as [`literal_end`] finds it.
pub(crate) fn literal(source: &str, at: usize, limit: usize) -> Option<Passed> {
    let bytes = &source.as_bytes()[..limit];
    match bytes.get(at)? {
        b'"' => Some(Passed::to(quoted_end(bytes, at + 1), limit)),
        b'\'' => char_end(source, at, limit).map(|end| Passed::to(Some(end), limit)),
        b'b' | b'c' | b'r' if at == 0 || !is_name_byte(bytes[at - 1]) => {
            prefixed(source, at, limit)
        }
        _ => None,
    }
}

/// The comment that starts at `at`, as [`comment_end`] finds it.
pub(crate) fn comment(source: &str, at: usize, limit: usize) -> Option<Passed> {
    let bytes = &source.as_bytes()[..limit];
    match bytes.get(at..at + 2)? {
        b"//" => {
            let newline = bytes[at..].iter().position(|&byte| byte == b'\n');
            let end = newline.map_or(limit, |found| at + found);
            Some(Passed::to(Some(end), limit))
        }
        b"/*" => Some(Passed::to(block_comment_end(bytes, at), limit)),
        _ => None,
    }
}

/// Past the block comment that opens at `open`, those inside it included.
fn block_comment_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut at = open;
    while let Some(pair) = bytes.get(at..at + 2) {
        match pair {
            b"/*" => depth += 1,
            b"*/" => depth -= 1,
            _ => {
                at += 1;
                continue;
            }
        }
        at += 2;
        if depth == 0 {
            return Some(at);
        }
    }
    None
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Past the closing quote of a string whose text starts at `from`, escapes skipped.
fn quoted_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

fn char_end(source: &str, quote: usize, limit: usize) -> Option<usize> {
    let within = &source[..limit];
    let first = quote + 1;
    let close = match within[first..].chars().next()? {
        '\\' => {
            let from = first + 2;
            let line = within.get(from..)?.split('\n').next()?;
            from + line.find('\'')?
        }
        '\'' | '\n' => return None,
        held => first + held.len_utf8(),
    };
    within[close..].starts_with('\'').then_some(close + 1)
}

fn prefixed(source: &str, at: usize, limit: usize) -> Option<Passed> {
    let within = &source[at..limit];
    let prefix = ["br", "cr", "b", "c", "r"]
        .into_iter()
        .find(|prefix| within.starts_with(prefix))?;
    let after = &within[prefix.len()..];
    let quote = at + prefix.len();
    if prefix.ends_with('r') {
        let text = after.trim_start_matches('#');
        let hashes = &after[..after.len() - text.len()];
        let text = text.strip_prefix('"')?;
        let closing = format!("\"{hashes}");
        let closed = text.find(&closing);
        let end = closed.map(|at| limit - text.len() + at + closing.len());
        return Some(Passed::to(end, limit));
    }
    match after.chars().next()? {
        '"' => Some(Passed::to(
            quoted_end(&source.as_bytes()[..limit], quote + 1),
            limit,
        )),
        '\'' if prefix == "b" => {
            char_end(source, quote, limit).map(|end| Passed::to(Some(end), limit))
        }
        _ => None,
    }
}
