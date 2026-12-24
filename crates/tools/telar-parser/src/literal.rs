//! Where a Rust string, character or byte literal ends, for whatever reads past the Rust in a `.rsx`.

/// Past the end of the literal that starts at `at`, `limit` where it is never closed, or `None` where none starts: a lifetime's quote opens none, nor does a prefix that ends a longer name.
pub(crate) fn literal_end(source: &str, at: usize, limit: usize) -> Option<usize> {
    let bytes = &source.as_bytes()[..limit];
    match bytes.get(at)? {
        b'"' => Some(quoted_end(bytes, at + 1)),
        b'\'' => char_end(source, at, limit),
        b'b' | b'c' | b'r' if at == 0 || !is_name_byte(bytes[at - 1]) => {
            prefixed_end(source, at, limit)
        }
        _ => None,
    }
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Past the closing quote of a string whose text starts at `from`, escapes skipped.
fn quoted_end(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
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

fn prefixed_end(source: &str, at: usize, limit: usize) -> Option<usize> {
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
        return Some(closed.map_or(limit, |at| limit - text.len() + at + closing.len()));
    }
    match after.chars().next()? {
        '"' => Some(quoted_end(&source.as_bytes()[..limit], quote + 1)),
        '\'' if prefix == "b" => char_end(source, quote, limit),
        _ => None,
    }
}
