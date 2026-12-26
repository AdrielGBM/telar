//! Addresses written with no mark of a link, which are links all the same.

use std::ops::Range;
use std::rc::Rc;

use linkify::{LinkFinder, LinkKind};

use super::emphasis::is_east_asian;
use super::{Held, Link, Run};

/// `runs` of `text` with each web or mail address in their words a link of its own. Code, and what already goes somewhere, is left as it is.
pub(super) fn linked(text: &str, runs: Vec<Run>) -> Rc<[Run]> {
    let mut out = Vec::with_capacity(runs.len());
    for run in runs {
        let words = &text[run.range.clone()];
        let may_hold = words.contains("://") || words.contains("www.") || words.contains('@');
        if run.held.is_some() || run.marks.code || !may_hold {
            out.push(run);
            continue;
        }
        let from = run.range.start;
        let mut at = from;
        for (range, address) in addresses(words) {
            let range = from + range.start..from + range.end;
            if at < range.start {
                out.push(Run {
                    range: at..range.start,
                    ..run.clone()
                });
            }
            at = range.end;
            out.push(Run {
                range,
                marks: run.marks,
                held: Some(Held::Link(Link {
                    address: address.into(),
                    title: None,
                })),
            });
        }
        if at < run.range.end {
            out.push(Run {
                range: at..run.range.end,
                ..run
            });
        }
    }
    out.into()
}

/// Where the addresses in `words` are, each with where it goes. Without a scheme only `www.` says that a name is an address, since `main.rs` could be one too.
fn addresses(words: &str) -> Vec<(Range<usize>, String)> {
    let mut finder = LinkFinder::new();
    finder.url_must_have_scheme(!words.contains("www."));
    finder
        .links(words)
        .filter_map(|link| {
            let is_mail = *link.kind() == LinkKind::Email;
            let has_scheme = has_web_scheme(link.as_str());
            let name = match has_scheme {
                true => link.as_str(),
                false => after_east_asian_words(link.as_str()),
            };
            let prefix = match is_mail {
                true if name.starts_with('@') => return None,
                true => "mailto:",
                false if has_scheme => "",
                false if name.starts_with("www.") => "http://",
                false => return None,
            };
            let from = link.end() - name.len();
            let name = before_east_asian_words(name);
            Some((from..from + name.len(), format!("{prefix}{name}")))
        })
        .collect()
}

fn has_web_scheme(address: &str) -> bool {
    address.split_once("://").is_some_and(|(scheme, _)| {
        ["http", "https"]
            .iter()
            .any(|web| scheme.eq_ignore_ascii_case(web))
    })
}

/// `address`, which has no scheme, without the words written right before it with no space, as Chinese and Japanese are.
fn after_east_asian_words(address: &str) -> &str {
    let name = address.find(['@', '.']).unwrap_or(address.len());
    let last = address[..name]
        .char_indices()
        .rfind(|&(_, letter)| is_east_asian(letter));
    last.map_or(address, |(at, letter)| &address[at + letter.len_utf8()..])
}

/// `address` up to the words written right after it with no space: from their first punctuation on, or from their first letter where a host written in Latin letters ends.
fn before_east_asian_words(address: &str) -> &str {
    let host = address.find("://").map_or(0, |at| at + "://".len());
    let host_end = address[host..]
        .find(['/', '?', '#'])
        .map_or(address.len(), |at| host + at);
    let end = address.char_indices().find(|&(at, letter)| {
        is_east_asian(letter)
            && (!letter.is_alphanumeric()
                || (at < host_end
                    && address[host..at].contains('.')
                    && address[host..at].is_ascii()))
    });
    end.map_or(address, |(at, _)| &address[..at])
}
