//! Where a link really goes, for words that read as an address of somewhere else.

use std::ops::Range;
use std::sync::Arc;

use telar::Uri;

/// What stands in the words of a paragraph for a box among them.
pub(crate) const HELD: &str = "\u{FFFC}";

/// The longest place written after a link, in letters: the end of a host, which says whose it is, is what stays of a longer one.
const LONGEST: usize = 48;

/// How far around a link its words are read on, in bytes: past the longest host there may be.
const REACH: usize = 256;

/// The place `uri` goes to, to write after the words of `text` in `link` that go there: `None` where those words read as no address, or as one of that same place.
///
/// What touches the words is read with them, since `bank[.com](…)` shows a single name. A name with a dot in it is taken for a host whatever its ending, so `README.md` going to a web page has its host written too: some endings of files are endings of hosts.
pub(crate) fn elsewhere(text: &str, link: Range<usize>, uri: &Uri) -> Option<String> {
    let place = Place::of(uri);
    let whole = around(text, &link);
    let (said, own) = visible(
        &text[whole.clone()],
        link.start - whole.start,
        link.end - whole.start,
    );
    if own.is_empty() {
        return None;
    }
    let is_reordered = text[link].contains(OVERRIDES);
    let mut read = names(&said).filter(|(range, _)| range.start < own.end && own.start < range.end);
    let misleads = is_reordered || read.any(|(_, name)| !place.is_read_in(name));
    misleads.then(|| place.shown())
}

/// The host `uri` goes to, for one that names a page of one.
pub(crate) fn site(uri: &Uri) -> Option<Arc<str>> {
    match Place::of(uri) {
        Place::Host { host, .. } => Some(host.into()),
        Place::Mail(_) | Place::Other(_) => None,
    }
}

/// What makes the letters after it run the other way, so an address may be read that is not written.
const OVERRIDES: [char; 2] = ['\u{202D}', '\u{202E}'];

/// `link` and what touches it in `text`, as far as a space on each side.
fn around(text: &str, link: &Range<usize>) -> Range<usize> {
    let parts = |letter: char| letter.is_whitespace() || HELD.contains(letter);
    let before = text[..link.start].char_indices().rev();
    let start = before
        .take_while(|&(at, letter)| !parts(letter) && link.start - at <= REACH)
        .last()
        .map_or(link.start, |(at, _)| at);
    let after = text[link.end..].char_indices();
    let end = after
        .take_while(|&(at, letter)| !parts(letter) && at <= REACH)
        .last()
        .map_or(link.end, |(at, letter)| link.end + at + letter.len_utf8());
    start..end
}

/// `text` as its reader sees it, without the letters that draw nothing and with those that look like the marks of an address written as them, and where what was between `from` and `to` stands there.
fn visible(text: &str, from: usize, to: usize) -> (String, Range<usize>) {
    let mut out = String::with_capacity(text.len());
    let (mut start, mut end) = (0, 0);
    for (at, letter) in text.char_indices() {
        if at == from {
            start = out.len();
        }
        if !draws_nothing(letter) {
            out.push(look_of(letter));
        }
        if at < to {
            end = out.len();
        }
    }
    (out, start..end.max(start))
}

/// Whether `letter` is one a font draws nothing for: a joiner, a mark of direction, a hyphen no line broke at.
fn draws_nothing(letter: char) -> bool {
    matches!(letter,
        '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
        | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}'
        | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}')
        || (letter.is_control() && !letter.is_whitespace())
}

/// `letter`, or the mark of an address it is drawn like: the full stops, slashes and wide letters a browser reads as the plain ones, and the few more that look the same.
fn look_of(letter: char) -> char {
    match letter {
        '\u{3002}' | '\u{FF61}' | '\u{2024}' | '\u{A78F}' | '\u{B7}' | '\u{2027}' | '\u{22C5}' => {
            '.'
        }
        '\u{2044}' | '\u{2215}' | '\u{29F8}' | '\u{2571}' => '/',
        '\u{A789}' | '\u{2236}' | '\u{FE55}' => ':',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(letter as u32 - 0xFF01 + 0x21).unwrap_or(letter),
        letter => letter,
    }
}

/// What `said` reads as an address in, each with where: the hosts of it, whole addresses of mail, and what follows a scheme.
fn names(said: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    let parts = |letter: char| {
        letter.is_whitespace()
            || "<>\"'`()[]{}|,;\u{AB}\u{BB}\u{201C}\u{201D}\u{2018}\u{2019}".contains(letter)
    };
    let mut from = 0;
    let words = said.split(parts).map(move |word| {
        let at = from + said[from..].find(word).unwrap_or(0);
        from = at + word.len();
        (at, word)
    });
    words.filter_map(|(at, word)| {
        let name = name_in(word)?;
        let start = at + (name.as_ptr() as usize - word.as_ptr() as usize);
        Some((start..start + name.len(), name))
    })
}

/// The part of `word` that says whose address it is: a host, or what a scheme and an `@` make of it.
fn name_in(word: &str) -> Option<&str> {
    let word = word.trim_matches(|letter: char| ".:!?*_~\u{2026}".contains(letter));
    let (has_scheme, rest) = match word.split_once("://") {
        Some((_, rest)) => (true, rest),
        None => (false, word.strip_prefix("mailto:").unwrap_or(word)),
    };
    let head = rest.trim_start_matches(['/', '\\']);
    let head = head.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    let is_address = has_scheme || head.contains('@') || is_host(without_port(head));
    (is_address && !head.is_empty()).then_some(head)
}

/// Whether `name` reads as a host: names with a dot between each two, the last of them of letters, or the four numbers of one.
fn is_host(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    let named = |label: &&str| {
        !label.is_empty()
            && label
                .chars()
                .all(|letter| letter.is_alphanumeric() || matches!(letter, '-' | '_' | '%'))
    };
    let Some(last) = labels.last().filter(|_| labels.iter().all(named)) else {
        return false;
    };
    let is_number = |label: &&str| label.chars().all(|letter| letter.is_ascii_digit());
    match labels.len() {
        1 => name.eq_ignore_ascii_case("localhost"),
        4 if labels.iter().all(is_number) => true,
        _ => {
            last.chars().count() > 1 && !last.chars().any(|letter| letter.is_ascii_digit())
                || last.starts_with("xn--")
        }
    }
}

fn without_port(name: &str) -> &str {
    match name.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|digit| digit.is_ascii_digit()) => host,
        _ => name,
    }
}

/// Where an address goes, as far as whose it is.
enum Place {
    /// A page, by its host as the network is asked for it.
    Host {
        host: String,
        /// Whether the address says a name before its host, which reads as one.
        has_user: bool,
    },
    /// A mailbox.
    Mail(String),
    /// Anywhere else, by the whole address.
    Other(String),
}

impl Place {
    fn of(uri: &Uri) -> Self {
        let whole = uri.as_str();
        let rest = &whole[uri.scheme().len() + 1..];
        if uri.scheme().eq_ignore_ascii_case("mailto") {
            let mailbox = rest.split('?').next().unwrap_or_default();
            return Self::Mail(mailbox.to_ascii_lowercase());
        }
        let starts_host = |letter: char| matches!(letter, '/' | '\\');
        if !uri.is_web() && !rest.starts_with("//") {
            return Self::Other(whole.to_owned());
        }
        let authority = rest.trim_start_matches(starts_host);
        let authority = authority
            .split(['/', '\\', '?', '#'])
            .next()
            .unwrap_or_default();
        let host = authority.rsplit('@').next().unwrap_or_default();
        Self::Host {
            host: network_name(without_port(host)),
            has_user: host.len() < authority.len(),
        }
    }

    /// Whether `name`, as a person reads it, is this place.
    fn is_read_in(&self, name: &str) -> bool {
        match self {
            Self::Host { has_user: true, .. } | Self::Other(_) => false,
            Self::Host { host, .. } => {
                let plain = |name: &str| name.strip_prefix("www.").unwrap_or(name).to_owned();
                name.is_ascii() && plain(&network_name(without_port(name))) == plain(host)
            }
            Self::Mail(mailbox) => name.eq_ignore_ascii_case(mailbox),
        }
    }

    /// The place as it is written after the words of a link, the start of a host too long left out, and the end of anything else.
    fn shown(self) -> String {
        let (Self::Host { host: name, .. } | Self::Mail(name)) = self else {
            let Self::Other(whole) = self else {
                unreachable!("every place but an address of its own has a name");
            };
            return match whole.len() > LONGEST {
                true => format!("{}\u{2026}", &whole[..LONGEST]),
                false => whole,
            };
        };
        match name.len() > LONGEST {
            true => format!("\u{2026}{}", &name[name.len() - LONGEST..]),
            false => name,
        }
    }
}

/// `host` as the network is asked for it: percent signs read, in lower case, and what is not ASCII written in the letters that are, as a browser does, so no letter that looks like another passes for it.
fn network_name(host: &str) -> String {
    let mut bytes = Vec::with_capacity(host.len());
    let mut rest = host.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let escaped = match (first, after) {
            (b'%', [high, low, ..]) => std::str::from_utf8(&[*high, *low])
                .ok()
                .and_then(|digits| u8::from_str_radix(digits, 16).ok()),
            _ => None,
        };
        bytes.push(escaped.unwrap_or(first));
        rest = if escaped.is_some() {
            &after[2..]
        } else {
            after
        };
    }
    let Ok(written) = String::from_utf8(bytes) else {
        return host.to_ascii_lowercase();
    };
    let (seen, _) = visible(&written.to_lowercase(), 0, 0);
    if seen.contains(|letter: char| letter.is_whitespace() || letter.is_control()) {
        return host.to_ascii_lowercase();
    }
    let labels: Vec<String> = seen
        .trim_end_matches('.')
        .split('.')
        .map(ascii_label)
        .collect();
    labels.join(".")
}

/// `label` of a host in ASCII letters: as it is, or in the Punycode (RFC 3492) a name server knows it by.
fn ascii_label(label: &str) -> String {
    if label.is_ascii() {
        return label.to_owned();
    }
    const BASE: u32 = 36;
    let threshold = |at: u32, bias: u32| at.saturating_sub(bias).clamp(1, 26);
    let digit = |value: u32| match value {
        0..26 => char::from(b'a' + value as u8),
        _ => char::from(b'0' + (value - 26) as u8),
    };
    let letters: Vec<u32> = label.chars().map(u32::from).collect();
    let mut out = String::from("xn--");
    out.extend(label.chars().filter(char::is_ascii));
    let plain = letters.iter().filter(|letter| **letter < 128).count() as u32;
    if plain > 0 {
        out.push('-');
    }
    let (mut next, mut delta, mut bias, mut done) = (128_u32, 0_u32, 72_u32, plain);
    while (done as usize) < letters.len() {
        let Some(lowest) = letters
            .iter()
            .copied()
            .filter(|letter| *letter >= next)
            .min()
        else {
            break;
        };
        delta = delta.saturating_add((lowest - next).saturating_mul(done + 1));
        next = lowest;
        for &letter in &letters {
            if letter < next {
                delta = delta.saturating_add(1);
            }
            if letter != next {
                continue;
            }
            let (mut left, mut at) = (delta, BASE);
            while left >= threshold(at, bias) {
                let least = threshold(at, bias);
                out.push(digit(least + (left - least) % (BASE - least)));
                left = (left - least) / (BASE - least);
                at += BASE;
            }
            out.push(digit(left));
            let mut spread = if done == plain {
                delta / 700
            } else {
                delta / 2
            };
            spread += spread / (done + 1);
            let mut steps = 0;
            while spread > 455 {
                spread /= BASE - 1;
                steps += BASE;
            }
            bias = steps + 36 * spread / (spread + 38);
            delta = 0;
            done += 1;
        }
        delta = delta.saturating_add(1);
        next += 1;
    }
    out
}

#[cfg(test)]
#[path = "true_address.test.rs"]
mod tests;
