//! A change as its lines say it: those it adds, those it removes, and where in a file they are.

use telar_components::{Highlighter, Reading, TokenKind, Tokens};

/// The names a change goes by after a fence.
pub(crate) const DIFF: &[&str] = &["diff", "patch"];

/// Reads a change line by line, each saying by itself what it is.
pub(crate) struct Diff;

impl Highlighter for Diff {
    type State = ();

    fn names(&self) -> &[&str] {
        DIFF
    }

    fn start(&self) {}

    fn lines_per_frame(&self) -> usize {
        20_000
    }

    fn read(&self, code: &str, at: usize, (): (), out: &mut Tokens<()>) -> Reading {
        let mut start = at;
        for line in code[at..].split_inclusive('\n') {
            let said = line.trim_end_matches(['\r', '\n']);
            if let Some(kind) = kind_of(said) {
                out.token(start..start + said.len(), kind);
            }
            start += line.len();
            if line.ends_with('\n') {
                out.resume(start, ())?;
            }
        }
        Reading::Continue(())
    }
}

/// What a line of a change is, by how it starts. `None` for one it leaves as it was.
fn kind_of(line: &str) -> Option<TokenKind> {
    let starts = |marks: &[&str]| marks.iter().any(|mark| line.starts_with(mark));
    if starts(&["@@"]) {
        Some(TokenKind::Section)
    } else if starts(&["+++", "---", "diff ", "index "]) {
        Some(TokenKind::Comment)
    } else if starts(&["+"]) {
        Some(TokenKind::Inserted)
    } else {
        starts(&["-"]).then_some(TokenKind::Deleted)
    }
}

#[cfg(test)]
#[path = "diff.test.rs"]
mod tests;
