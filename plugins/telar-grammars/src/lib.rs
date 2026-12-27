//! Languages for Telar's `code_view` to color, and for the fences of a `markdown`: see the [README](https://github.com/AdrielGBM/telar/blob/main/plugins/telar-grammars/README.md).
//!
//! [`common`] is the ones most code is written in, [`all`] every one there is, and each has a function of its own in [`languages`]. An application links what it names: the reader they share, the languages it asks for and the ones those hold inside, as HTML holds CSS.

#![warn(missing_docs)]

mod ink;
pub mod languages;
mod reading;
mod syntax;

use std::ops::Range;
use std::rc::Rc;

use telar_components::{Grammar, Highlighter, Reading, TokenKind, Tokens};

pub use crate::languages::{all, common};
use crate::reading::State;
use crate::syntax::{Budget, LIBRARY, Syntax};

/// The longest line that is colored, in bytes. One past it, a minified file or a picture written out, would hold a frame for as long as it takes, and nobody reads it.
const LONGEST_LINE: usize = 4_096;

fn grammar(syntax: &'static Syntax) -> Grammar {
    Grammar::new(Baked(syntax))
}

/// A language read by the syntax the plugin ships of it.
struct Baked(&'static Syntax);

impl Highlighter for Baked {
    type State = Rc<State>;

    fn names(&self) -> &[&str] {
        self.0.names
    }

    fn start(&self) -> Rc<State> {
        LIBRARY.with(|library| Rc::new(State::start(self.0, &mut library.borrow_mut())))
    }

    fn lines_per_frame(&self) -> usize {
        self.0.lines_per_frame
    }

    fn read(
        &self,
        code: &str,
        at: usize,
        mut state: Rc<State>,
        out: &mut Tokens<Rc<State>>,
    ) -> Reading {
        LIBRARY.with(|library| {
            let library = &mut *library.borrow_mut();
            let mut budget = Budget::of_a_frame();
            let mut line = String::new();
            for written in lines_from(code, at) {
                out.resume(written.start, Rc::clone(&state))?;
                if written.len() > LONGEST_LINE {
                    continue;
                }
                line.clear();
                line.push_str(&code[written.clone()]);
                line.push('\n');
                let mut after = State::clone(&state);
                let mut kinds: Vec<(usize, TokenKind)> = Vec::new();
                let mut tell = |end, kind| kinds.push((end, kind));
                if after.read(&line, library, &mut budget, &mut tell).is_err() {
                    return Reading::Break(());
                }
                let mut from = written.start;
                for (end, kind) in kinds {
                    let end = (written.start + end).min(written.end);
                    if kind != TokenKind::Plain && from < end {
                        out.token(from..end, kind);
                    }
                    from = end;
                }
                if after != *state {
                    state = Rc::new(after);
                }
            }
            Reading::Continue(())
        })
    }
}

/// The lines of `code` from byte `at`, without what ends each.
fn lines_from(code: &str, at: usize) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut from = at;
    code[at..].split_inclusive('\n').map(move |line| {
        let start = from;
        from += line.len();
        let words = line.strip_suffix('\n').unwrap_or(line);
        start..start + words.strip_suffix('\r').unwrap_or(words).len()
    })
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "bake.test.rs"]
mod bake;
