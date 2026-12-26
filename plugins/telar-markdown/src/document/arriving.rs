//! What is drawn of a text still arriving: as much of its end as says by itself what it is, with what is open there closed.
//!
//! A mark is read as one only once what follows it says so, so a text cut anywhere shows marks its next letters take away. The end that is still undecided is held back, and emphasis, code and links left open are read as if they ended where the text does. Nothing past the last block is touched, and a text that is whole is read as it is written.

use std::rc::Rc;

use super::{Block, BlockKind, Blocks, Held, Item, Row, Run, Words};

/// What may open a bare address, any beginning of which is held back.
const ADDRESSES: [&str; 3] = ["https://", "http://", "www."];
/// The longest name of a character, as `&CounterClockwiseContourIntegral;` is written, and its `&`.
const LONGEST_ENTITY: usize = 33;
/// What closes a link whose address has not arrived, which is taken off again: its words go nowhere yet.
const LINK_END: &str = "]()";

/// How much of `source` is drawn, read as prose.
pub(crate) fn decided(source: &str) -> &str {
    let start = line_start(source);
    let line = &source[start..];
    let content = past_containers(line);
    let above = table_lines_above(source, start);
    let undecided = match content.starts_with('|') || content.is_empty() {
        true => match above.len() {
            0 if !content.is_empty() => Some(start),
            1 => Some(above[0]),
            _ => None,
        },
        false => None,
    };
    if let Some(from) = undecided {
        return &source[..from];
    }
    if !line.trim().is_empty() && is_undecided(content) {
        return &source[..start];
    }
    let mut drawn = source;
    loop {
        let held = undecided_words(drawn);
        if held.len() == drawn.len() {
            return drawn;
        }
        drawn = held;
    }
}

/// How much of `source`, which ends inside a block of code, is drawn: all of it but what may be the start of its closing fence.
pub(crate) fn decided_code(source: &str) -> &str {
    let start = line_start(source);
    let line = past_containers(&source[start..]).trim_end();
    let is_fence = !line.is_empty() && ['`', '~'].iter().any(|mark| all(line, &[*mark]));
    &source[..if is_fence { start } else { source.len() }]
}

fn line_start(source: &str) -> usize {
    source.rfind('\n').map_or(0, |end| end + 1)
}

fn all(text: &str, marks: &[char]) -> bool {
    text.chars().all(|letter| marks.contains(&letter))
}

/// What `line` holds past the marks of the quotes and the items it is in.
fn past_containers(line: &str) -> &str {
    let mut rest = line.trim_start();
    loop {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let marker = match rest.as_bytes().get(digits) {
            Some(b'>') if digits == 0 => {
                rest = rest[1..].trim_start();
                continue;
            }
            Some(b'-' | b'+' | b'*') if digits == 0 => 1,
            Some(b'.' | b')') if (1..10).contains(&digits) => digits + 1,
            _ => return rest,
        };
        match rest[marker..].starts_with([' ', '\t']) {
            true => rest = rest[marker..].trim_start(),
            false => return rest,
        }
    }
}

/// Where each line starts that opens a table's row right above the line at `start`, the last first; no more of them than say whether a table goes on there.
fn table_lines_above(source: &str, start: usize) -> Vec<usize> {
    let mut above = Vec::new();
    let mut end = start;
    while above.len() < 2 && end > 0 {
        let start = line_start(&source[..end - 1]);
        if !past_containers(&source[start..end]).starts_with('|') {
            break;
        }
        above.push(start);
        end = start;
    }
    above
}

/// Whether a line that holds `content` so far may still be anything but words: the marks of a block, a fence, an alert's name, a box to tick, or a definition.
fn is_undecided(content: &str) -> bool {
    let content = content.trim_end();
    let is_number = content.trim_end_matches(['.', ')']);
    all(
        content,
        &['#', '-', '=', '*', '_', '+', ':', '|', '`', '~', ' ', '\t'],
    ) || content.len() - is_number.len() <= 1 && is_number.bytes().all(|b| b.is_ascii_digit())
        || ["```", "~~~", "[!"]
            .iter()
            .any(|mark| content.starts_with(mark))
        || ["[", "[x", "[X", "[ ]", "[x]", "[X]"].contains(&content)
        || content.starts_with('[') && !content.starts_with("[^") && content.contains("]:")
}

/// `text` without the words at its end that more of it may read as something else.
fn undecided_words(text: &str) -> &str {
    let paragraph = text.rfind("\n\n").map_or(0, |end| end + 2);
    let words = &text[paragraph..];
    let until = |at: usize| &text[..paragraph + at];
    let marks = words.trim_end_matches(['*', '_', '~', '`', '[', '\\', '<']);
    if marks.len() < words.len() {
        return until(marks.len());
    }
    let bang = words.strip_suffix('!');
    if let Some(before) = bang.filter(|before| !before.ends_with(char::is_alphanumeric)) {
        return until(before.len());
    }
    let last = |opening: &str| words.rfind(opening).map(|at| (at, &words[at..]));
    let is_entity = |tail: &str| {
        let name = tail[1..].strip_prefix('#').unwrap_or(&tail[1..]);
        tail.len() <= LONGEST_ENTITY && name.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    let held = [
        last("&").filter(|(_, tail)| is_entity(tail)),
        last("<!--").filter(|(_, tail)| !tail.contains("-->")),
        last("<").filter(|(_, tail)| is_open_tag(tail)),
        last("![").filter(|(_, tail)| is_open_picture(tail)),
        last("[^").filter(|(_, tail)| tail.find(']').is_none_or(|end| end + 1 == tail.len())),
        last("[").filter(|(_, tail)| is_number_mark(tail)),
        open_address(words),
    ];
    held.into_iter()
        .flatten()
        .map(|(at, _)| at)
        .min()
        .map_or(text, until)
}

/// Whether `tail`, from a `[` on, is as much as has arrived of a number between brackets, as `[2]` cites a source.
fn is_number_mark(tail: &str) -> bool {
    let number = tail[1..].strip_suffix(']').unwrap_or(&tail[1..]);
    number
        .chars()
        .all(|c| c.is_ascii_digit() || c == ',' || c == ' ')
}

/// Whether `tail`, from a `<` on, may be a tag or an address between angle brackets that has not ended.
fn is_open_tag(tail: &str) -> bool {
    let name = tail[1..].trim_start_matches(['/', '!']);
    let is_break = name
        .get(..2)
        .is_some_and(|name| name.eq_ignore_ascii_case("br"))
        && all(&name[2..], &[' ', '/']);
    let is_word = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && !tail.contains(|c: char| c == '>' || c.is_whitespace());
    name.is_empty() || is_break || is_word
}

/// Whether `tail`, from a `![` on, is a picture whose address has not ended.
fn is_open_picture(tail: &str) -> bool {
    let Some(end) = tail.find(']') else {
        return true;
    };
    match tail[end + 1..].strip_prefix('(') {
        Some(address) => address_end(address).is_none(),
        None => end + 1 == tail.len(),
    }
}

/// The bare address `words` end in, or what may be the start of one: not the address of a link that is written to its end.
fn open_address(words: &str) -> Option<(usize, &str)> {
    let opens = |c: char| c.is_whitespace() || "()<>[]{}\"'*_~|`".contains(c);
    let is_start = |tail: &str| {
        ADDRESSES.iter().any(|opening| {
            let shared = opening.len().min(tail.len());
            let (tail, opening) = (tail.as_bytes(), opening.as_bytes());
            shared > 0 && tail[..shared].eq_ignore_ascii_case(&opening[..shared])
        })
    };
    let word = words.rfind(char::is_whitespace);
    let word = word.map_or(0, |at| {
        at + words[at..].chars().next().map_or(0, char::len_utf8)
    });
    let starts = words[word..].char_indices().filter(|(_, c)| opens(*c));
    let starts = starts.map(|(at, c)| word + at + c.len_utf8());
    std::iter::once(word)
        .chain(starts)
        .map(|at| (at, &words[at..]))
        .find(|(at, tail)| {
            let is_closed_link = words[..*at].ends_with("](") && address_end(tail).is_some();
            is_start(tail) && !is_closed_link
        })
}

/// Where the address and the title of a link end, past the `)` that closes them; `address` starts past its `(`.
fn address_end(address: &str) -> Option<usize> {
    let mut depth = 1;
    let mut quoted = None;
    let mut letters = address.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '\\' => {
                letters.next();
            }
            quote @ ('"' | '\'') => match quoted {
                Some(open) if open == quote => quoted = None,
                None if address[..at].ends_with(char::is_whitespace) => quoted = Some(quote),
                _ => {}
            },
            _ if quoted.is_some() => {}
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// What is open in a stretch of prose: a run of marks, or a bracket.
enum Open {
    Marks { mark: char, count: usize },
    Bracket,
}

/// `text` with what is open in its last words, those from the byte `from` on, closed where they end; `None` where nothing is.
pub(crate) fn closed(text: &str, from: usize) -> Option<String> {
    let words = text[from..].trim_end();
    let mut open: Vec<Open> = Vec::new();
    let mut end = words.len();
    let mut closing = String::new();
    let mut at = 0;
    while let Some(letter) = words[at..].chars().next() {
        let after = at + letter.len_utf8();
        let run = words[at..].chars().take_while(|c| *c == letter).count();
        at = match letter {
            '\\' => after + words[after..].chars().next().map_or(0, char::len_utf8),
            '`' => match code_end(&words[at + run..], run) {
                Some(end) => at + run + end,
                None => {
                    closing = "`".repeat(run);
                    break;
                }
            },
            '[' => {
                // One written right after a word, as an index is, is no link's.
                if !words[..at].ends_with(char::is_alphanumeric) {
                    open.push(Open::Bracket);
                }
                after
            }
            ']' => match open.iter().rposition(|open| matches!(open, Open::Bracket)) {
                Some(bracket) => {
                    open.truncate(bracket);
                    let rest = &words[after..];
                    let link_end = match rest.chars().next() {
                        Some('(') => address_end(&rest[1..]).map(|end| end + 1),
                        Some('[') => rest.find(']').map(|end| end + 1),
                        Some(_) => Some(0),
                        None => None,
                    };
                    match link_end {
                        Some(end) => after + end,
                        None => {
                            end = at;
                            closing = LINK_END.to_owned();
                            break;
                        }
                    }
                }
                None => after,
            },
            '*' | '_' | '~' => {
                mark(&mut open, letter, run, &words[..at], &words[at + run..]);
                at + run
            }
            _ => after,
        };
    }
    let mut may_be_link = closing.is_empty();
    for open in open.iter().rev() {
        match open {
            Open::Marks { mark, count } => closing.extend(std::iter::repeat_n(*mark, *count)),
            Open::Bracket if may_be_link => {
                closing.push_str(LINK_END);
                may_be_link = false;
            }
            Open::Bracket => {}
        }
    }
    (!closing.is_empty()).then(|| format!("{}{closing}", &text[..from + end]))
}

/// Where a run of just `ticks` backticks ends in `code`.
fn code_end(code: &str, ticks: usize) -> Option<usize> {
    let mut at = 0;
    loop {
        at += code[at..].find('`')?;
        let run = code[at..].bytes().take_while(|b| *b == b'`').count();
        at += run;
        if run == ticks {
            return Some(at);
        }
    }
}

/// Takes in a run of `count` marks between `before` and `after`: it closes what it can of what is `open`, and opens what is left of it where it may.
fn mark(open: &mut Vec<Open>, letter: char, mut count: usize, before: &str, after: &str) {
    let is_space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let is_sign = |c: Option<char>| c.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace());
    let (previous, next) = (before.chars().next_back(), after.chars().next());
    let may_open = !is_space(next) && (!is_sign(next) || is_space(previous) || is_sign(previous));
    let may_close = !is_space(previous) && (!is_sign(previous) || is_space(next) || is_sign(next));
    let inside_word = letter == '_' && may_open && may_close;
    while may_close && !inside_word && count > 0 {
        let above = open.iter().rposition(|open| matches!(open, Open::Bracket));
        let same = open
            .iter()
            .rposition(|open| matches!(open, Open::Marks { mark, .. } if *mark == letter));
        let Some(at) = same.filter(|at| above.is_none_or(|above| *at > above)) else {
            break;
        };
        open.truncate(at + 1);
        if let Some(Open::Marks { count: held, .. }) = open.last_mut() {
            let closed = count.min(*held);
            count -= closed;
            *held -= closed;
            if *held == 0 {
                open.pop();
            }
        }
    }
    if may_open && !inside_word && count > 0 {
        open.push(Open::Marks {
            mark: letter,
            count,
        });
    }
}

/// The last block of `blocks` that holds none, the one a text ends in.
fn last_leaf(blocks: &Blocks) -> Option<&Block> {
    let last = blocks.last()?;
    let within = match &last.kind {
        BlockKind::Quote { blocks, .. } | BlockKind::Footnote { blocks, .. } => blocks,
        BlockKind::List { items, .. } => &items.last()?.blocks,
        _ => return Some(last),
    };
    last_leaf(within).or(Some(last))
}

/// Whether `blocks` end in a block of code still open.
pub(crate) fn ends_in_code(blocks: &Blocks) -> bool {
    last_leaf(blocks).is_some_and(|leaf| matches!(leaf.kind, BlockKind::Code { closed: false, .. }))
}

/// The byte the last words of `text`, read as `blocks`, start at: a paragraph's, a title's or a cell's.
pub(crate) fn last_words_start(text: &str, blocks: &Blocks) -> Option<usize> {
    let leaf = last_leaf(blocks)?;
    match &leaf.kind {
        BlockKind::Words(_) | BlockKind::Heading { .. } => Some(leaf.source.start),
        BlockKind::Table { .. } => {
            let row = text.trim_end();
            let start = line_start(row).max(leaf.source.start);
            let mut bars = row[start..].rmatch_indices('|').map(|(at, _)| start + at);
            let cell = bars.find(|bar| !row[..*bar].ends_with('\\'));
            Some(cell.map_or(start, |bar| bar + 1))
        }
        _ => None,
    }
}

/// The last words of `blocks`.
fn last_words(blocks: &Blocks) -> Option<&Words> {
    match &last_leaf(blocks)?.kind {
        BlockKind::Words(words) | BlockKind::Heading { words, .. } => Some(words),
        BlockKind::Table { head, rows, .. } => {
            let cells = rows.last().map_or(head, |row| &row.cells);
            cells.iter().rfind(|cell| !cell.text.is_empty())
        }
        _ => None,
    }
}

/// Whether closing what `open` left open read as marks, leaving the very blocks and fewer letters.
pub(crate) fn is_closed_by(open: &Blocks, closed: &Blocks) -> bool {
    let length = |blocks| last_words(blocks).map(|words| words.text.len());
    let ids = |blocks| last_leaf(blocks).map(|block: &Block| block.id);
    open.len() == closed.len() && ids(open) == ids(closed) && length(closed) < length(open)
}

/// `blocks` as those of a text that ends at the byte `end`, what was added past it to close it left out, and with it what its last words are only said to link to.
pub(crate) fn ended_at(blocks: &Blocks, end: usize) -> Blocks {
    let Some((last, above)) = blocks.split_last() else {
        return Rc::clone(blocks);
    };
    let kind = match &last.kind {
        BlockKind::Words(words) => BlockKind::Words(unlinked(words)),
        BlockKind::Heading { level, words } => BlockKind::Heading {
            level: *level,
            words: unlinked(words),
        },
        BlockKind::Quote { alert, blocks } => BlockKind::Quote {
            alert: *alert,
            blocks: ended_at(blocks, end),
        },
        BlockKind::Footnote { label, blocks } => BlockKind::Footnote {
            label: label.clone(),
            blocks: ended_at(blocks, end),
        },
        BlockKind::List {
            first,
            loose,
            items,
        } => BlockKind::List {
            first: *first,
            loose: *loose,
            items: with_last(items, |item| Item {
                source: item.source.start.min(end)..item.source.end.min(end),
                blocks: ended_at(&item.blocks, end),
                ..item.clone()
            }),
        },
        BlockKind::Table {
            columns,
            head,
            rows,
        } => BlockKind::Table {
            columns: columns.clone(),
            head: head.clone(),
            rows: with_last(rows, |row| Row {
                source: row.source.start.min(end)..row.source.end.min(end),
                cells: row.cells.iter().map(unlinked).collect(),
                ..row.clone()
            }),
        },
        kind => kind.clone(),
    };
    let source = last.source.start.min(end)..last.source.end.min(end);
    if kind == last.kind && source == last.source {
        return Rc::clone(blocks);
    }
    let last = Rc::new(Block {
        source,
        kind,
        ..(**last).clone()
    });
    above.iter().cloned().chain([last]).collect()
}

fn with_last<T: Clone>(all: &Rc<[T]>, amend: impl FnOnce(&T) -> T) -> Rc<[T]> {
    let Some((last, above)) = all.split_last() else {
        return Rc::clone(all);
    };
    above.iter().cloned().chain([amend(last)]).collect()
}

/// `words` with the link their end was closed as taken off it, and a mail address they end in, which may go on.
fn unlinked(words: &Words) -> Words {
    let goes_on = |run: &Run| match &run.held {
        Some(Held::Link(link)) => link.address.is_empty() || link.address.starts_with("mailto:"),
        _ => false,
    };
    let kept = words.runs.iter().rposition(|run| !goes_on(run));
    let kept = kept.map_or(0, |last| last + 1);
    if kept == words.runs.len() {
        return words.clone();
    }
    let mut runs: Vec<Run> = words.runs[..kept].to_vec();
    for run in &words.runs[kept..] {
        match runs.last_mut() {
            Some(last) if last.held.is_none() && last.marks == run.marks => {
                last.range.end = run.range.end;
            }
            _ => runs.push(Run {
                held: None,
                ..run.clone()
            }),
        }
    }
    Words {
        text: words.text.clone(),
        runs: runs.into(),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "arriving.test.rs"]
mod tests;
