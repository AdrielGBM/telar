//! A code colored a share at a time, through any changes to it, ends as one read once does.

use std::cell::Cell;

use test_generated::{Strategy, any, collection, law, prop_oneof};

use super::*;
use crate::display::code_view::language::{CodeLanguage, Grammar, Reading};
use crate::display::code_view::listing::{Listing, Row, TokenKind, Written};

/// Strings between quotes, which cross lines, and words of digits outside them.
struct Quotes {
    lines_per_frame: usize,
    /// How many frames it takes to ready itself before it reads.
    unready: Cell<usize>,
    lines_read: Rc<Cell<usize>>,
}

impl Highlighter for Quotes {
    /// Whether a string is open.
    type State = bool;

    fn names(&self) -> &[&str] {
        &["quotes"]
    }

    fn start(&self) -> bool {
        false
    }

    fn lines_per_frame(&self) -> usize {
        self.lines_per_frame
    }

    fn read(&self, code: &str, at: usize, mut open: bool, out: &mut Tokens<bool>) -> Reading {
        if let Some(left) = self.unready.get().checked_sub(1) {
            self.unready.set(left);
            let _ = out.resume(at, open);
            return Reading::Break(());
        }
        let mut start = at;
        for line in code[at..].split_inclusive('\n') {
            self.lines_read.set(self.lines_read.get() + 1);
            let mut from = start;
            for part in line.split_inclusive('"') {
                let end = from + part.len();
                match open {
                    true => out.token(from..end, TokenKind::String),
                    false if part.as_bytes()[0].is_ascii_digit() => {
                        out.token(from..from + 1, TokenKind::Number)
                    }
                    false => {}
                }
                open ^= part.ends_with('"');
                from = end;
            }
            start += line.len();
            // A place inside a line is none: only one a whole line leads to is told.
            if line.ends_with('\n') {
                out.resume(start, open)?;
            }
        }
        Reading::Continue(())
    }
}

fn quotes(lines_per_frame: usize, unready: usize) -> (CodeLanguage, Rc<Cell<usize>>) {
    let lines_read = Rc::default();
    let grammar = Grammar::new(Quotes {
        lines_per_frame,
        unready: Cell::new(unready),
        lines_read: Rc::clone(&lines_read),
    });
    (CodeLanguage::Grammar(grammar), lines_read)
}

fn written(code: &str) -> Written {
    Written {
        code: code.to_owned(),
        ..Written::default()
    }
}

fn rows(listing: &Listing) -> Vec<Row> {
    let rows = (0..listing.len()).filter_map(|at| listing.row(at));
    rows.map(|row| Row::clone(row)).collect()
}

fn read_at_once(code: &str) -> Vec<Row> {
    let mut listing = Listing::new(1, &quotes(1, 0).0);
    listing.follow(written(code), true);
    listing.color_on(Share::Rest);
    rows(&listing)
}

fn codes() -> impl Strategy<Value = String> {
    let piece = prop_oneof!["\"", "\n", "\r\n", "1", "a b", "\t", "é"];
    collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
}

/// Where a code is cut, what is written there in place of how much of it, and how many frames pass before the next change.
fn changes() -> impl Strategy<Value = Vec<(usize, usize, String, usize)>> {
    let change = (any::<usize>(), 0..12_usize, codes(), 0..4_usize);
    collection::vec(change, 0..6)
}

fn changed(code: &str, at: usize, taken: usize, more: &str) -> String {
    let letters: Vec<char> = code.chars().collect();
    let at = at % (letters.len() + 1);
    let rest = letters.iter().skip(at + taken);
    letters[..at]
        .iter()
        .copied()
        .chain(more.chars())
        .chain(rest.copied())
        .collect()
}

#[test]
fn any_changes_colored_a_share_at_a_time_end_as_a_single_reading_does() {
    let given = (codes(), changes(), 1..6_usize, 0..3_usize);
    law(4_000, given, |(code, changes, lines_per_frame, unready)| {
        let mut code = code;
        let mut listing = Listing::new(1, &quotes(lines_per_frame, unready).0);
        listing.follow(written(&code), true);
        for (at, taken, more, frames) in &changes {
            code = changed(&code, *at, *taken, more);
            listing.follow(written(&code), frames % 2 == 0);
            for _ in 0..*frames {
                listing.color_on(Share::Frame);
            }
        }
        for _ in 0..code.lines().count() + unready + 1 {
            listing.color_on(Share::Frame);
        }
        assert!(listing.is_colored(), "{code:?}");
        assert_eq!(rows(&listing), read_at_once(&code), "{code:?}");
    });
}

#[test]
fn a_letter_added_to_a_long_code_reads_a_stretch_of_it_again_and_no_more() {
    let mut code = "word \"quoted\" 1\n".repeat(10_000);
    let (language, lines_read) = quotes(500, 0);
    let mut listing = Listing::new(1, &language);
    listing.follow(written(&code), true);
    listing.color_on(Share::Rest);
    lines_read.set(0);

    code.push('1');
    listing.follow(written(&code), true);

    assert!(listing.is_colored());
    assert!(
        lines_read.get() <= 2 * LINES_BETWEEN_PLACES,
        "{}",
        lines_read.get()
    );
    assert_eq!(rows(&listing), read_at_once(&code));
}

#[test]
fn a_long_code_is_colored_from_its_start_as_frames_pass_and_drawn_plain_meanwhile() {
    let code = "1\n".repeat(10);
    let mut listing = Listing::new(1, &quotes(4, 0).0);
    listing.follow(written(&code), true);
    let colored = |listing: &Listing| {
        let rows = rows(listing);
        rows.iter().take_while(|row| !row.tokens.is_empty()).count()
    };

    assert_eq!((listing.len(), colored(&listing)), (10, 4));
    assert!(listing.color_on(Share::Frame));
    assert_eq!(colored(&listing), 8);
    assert!(listing.color_on(Share::Frame) && listing.is_colored());
    assert_eq!(colored(&listing), 10);
}

#[test]
fn what_was_colored_stays_so_while_it_is_read_again() {
    let code = "\"\n".repeat(9);
    let mut listing = Listing::new(1, &quotes(2, 0).0);
    listing.follow(written(&code), true);
    listing.color_on(Share::Rest);
    let before = rows(&listing);

    listing.follow(written(&format!("{code}1")), false);

    assert_eq!(rows(&listing)[..8], before[..8]);
}

#[test]
fn a_string_opened_above_colors_what_follows_it() {
    let below = "1 \n".repeat(6);
    let mut listing = Listing::new(1, &quotes(100, 0).0);
    listing.follow(written(&format!("a\n{below}")), true);
    listing.follow(written(&format!("a\"\n{below}")), true);
    assert_eq!(rows(&listing), read_at_once(&format!("a\"\n{below}")));
    assert!(
        rows(&listing)[3]
            .tokens
            .iter()
            .all(|(_, kind)| *kind == TokenKind::String)
    );
}
