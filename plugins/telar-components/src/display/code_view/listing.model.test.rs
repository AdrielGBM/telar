//! A listing told of any run of changes to what its block is handed, one at a time, shows what one handed the last of them at once does.

use super::*;

/// One change to what a block is handed. A place is told as a fraction of the code's length, in 256ths, so it lands in the code whatever came before.
#[derive(Debug)]
enum Change {
    Append(String),
    Insert(u8, String),
    Remove(u8, u8),
    Spans(Vec<(u8, u8, bool)>),
    Tokens(Vec<(u8, u8, bool)>),
    Notes(Vec<(u32, u32, bool)>),
    LineMarks(Vec<(u32, bool)>),
}

fn place_in(code: &str, at: u8) -> usize {
    let mut place = code.len() * usize::from(at) / 256;
    while !code.is_char_boundary(place) {
        place -= 1;
    }
    place
}

/// Runs over the code, some reaching past its end, as a caller's do while the code they were made for is still arriving.
fn spans_in(code: &str, runs: &[(u8, u8, bool)]) -> Vec<CodeSpan> {
    runs.iter()
        .map(|&(from, length, is_keyword)| {
            let start = place_in(code, from);
            let kind = match is_keyword {
                true => TokenKind::Keyword,
                false => TokenKind::Number,
            };
            CodeSpan::new(start..start + usize::from(length) / 16, kind)
        })
        .collect()
}

fn made(written: &mut Written, change: &Change) {
    match change {
        Change::Append(text) => written.code.push_str(text),
        Change::Insert(at, text) => {
            let at = place_in(&written.code, *at);
            written.code.insert_str(at, text);
        }
        Change::Remove(from, to) => {
            let from = place_in(&written.code, *from);
            let to = place_in(&written.code, *to);
            written.code.drain(from.min(to)..from.max(to));
        }
        Change::Spans(runs) => written.spans = spans_in(&written.code, runs),
        Change::Tokens(runs) => written.tokens = spans_in(&written.code, runs),
        Change::Notes(notes) => {
            written.notes = notes
                .iter()
                .map(|&(line, column, says)| {
                    let note = CodeNote::new(line, column..column + 2);
                    match says {
                        true => note.message("said"),
                        false => note,
                    }
                })
                .collect();
        }
        Change::LineMarks(marks) => {
            written.line_marks = marks
                .iter()
                .map(|&(line, added)| match added {
                    true => (line, LineMark::Added),
                    false => (line, LineMark::Highlight(Tone::Danger)),
                })
                .collect();
        }
    }
}

type Shown = (Vec<Row>, Option<String>, bool, u32);

fn shown(listing: &Listing) -> Shown {
    (
        (0..listing.len())
            .filter_map(|index| Some(Row::clone(listing.row(index)?)))
            .collect(),
        listing.widest().map(|row| row.text.clone()),
        listing.is_signed(),
        listing.last_number(),
    )
}

/// Every kind of change, at the start, the middle and the end of what is there: lines that arrive, part and join, runs that overlap, cross lines and reach past the end, and what is said about lines there and not there yet.
fn changes() -> Vec<Change> {
    vec![
        Change::Append("\n".into()),
        Change::Append("let x".into()),
        Change::Append("\té\r\n".into()),
        Change::Insert(0, "\n".into()),
        Change::Insert(128, " é\nx".into()),
        Change::Remove(0, 96),
        Change::Remove(128, 255),
        Change::Spans(vec![(0, 255, true)]),
        Change::Spans(vec![(128, 48, false), (64, 128, true)]),
        Change::Tokens(vec![(32, 80, false), (32, 32, true)]),
        Change::Tokens(vec![(200, 255, true)]),
        Change::Notes(vec![(3, 2, true), (4, 1, false), (3, 1, true)]),
        Change::Notes(vec![(5, 9, true)]),
        Change::LineMarks(vec![(4, true), (4, false)]),
        Change::LineMarks(vec![(3, false), (6, true)]),
    ]
}

/// Listings told of up to three changes, in every order the kinds of change can come in, over code that is there from the start and over none.
#[test]
fn rows_kept_through_any_changes_are_those_of_what_they_come_to() {
    let changes = changes();
    let mut told: Vec<Vec<&Change>> = vec![Vec::new()];
    for _ in 0..3 {
        told = told
            .iter()
            .flat_map(|before| {
                changes.iter().map(|change| {
                    let mut after = before.clone();
                    after.push(change);
                    after
                })
            })
            .collect();
        for code in ["", "let x\n\té = 1;\r\n"] {
            for changes in &told {
                follows_as_built_at_once(code, changes);
            }
        }
    }
}

fn follows_as_built_at_once(code: &str, changes: &[&Change]) {
    let mut written = Written {
        code: code.into(),
        ..Written::default()
    };
    let mut listing = Listing::new(3);
    listing.follow(written.clone());
    for change in changes {
        made(&mut written, change);
        listing.follow(written.clone());
    }
    let mut at_once = Listing::new(3);
    at_once.follow(written);
    assert_eq!(
        shown(&listing),
        shown(&at_once),
        "{code:?} after {changes:?}"
    );
}
