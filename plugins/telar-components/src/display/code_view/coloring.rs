//! The tokens a language gives a block's code, read again only from where the code changed, and no more of it at once than a frame has room for.

use std::ops::Range;
use std::rc::Rc;

use crate::display::code_view::language::{Highlighter, Tokens};
use crate::display::code_view::listing::CodeSpan;

/// How many lines apart, at least, the places kept to read on from are, so a long code keeps few of them.
const LINES_BETWEEN_PLACES: usize = 32;

/// How much of a code one reading takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Share {
    /// As many lines as the language says it reads a frame.
    Frame,
    /// All that is left.
    Rest,
}

/// A code being colored: what a language found in it, up to where it was read.
pub(crate) trait Coloring {
    /// Takes in that the code changed from the byte `same` on, its lines starting at `starts`: what reading on needs from before the change is kept, and what it found stands until it is read again.
    fn changed(&mut self, same: usize, starts: &[usize]);

    /// Reads on in `code`, whose lines start at `starts`, and answers the bytes whose tokens are no longer what they were.
    fn read_on(&mut self, code: &str, starts: &[usize], share: Share) -> Option<Range<usize>>;

    /// Whether all of the code was read.
    fn is_finished(&self) -> bool;

    /// The tokens found, in order and none over another.
    fn spans(&self) -> &[CodeSpan];
}

/// What `highlighter` found, and where it reads on from.
pub(crate) struct Colored<H: Highlighter> {
    highlighter: Rc<H>,
    spans: Vec<CodeSpan>,
    places: Vec<(usize, H::State)>,
    /// Where it reads on from, `None` once it read to the end.
    next: Option<(usize, H::State)>,
}

impl<H: Highlighter> Colored<H> {
    pub(crate) fn new(highlighter: Rc<H>) -> Self {
        let next = Some((0, highlighter.start()));
        Self {
            highlighter,
            spans: Vec::new(),
            places: Vec::new(),
            next,
        }
    }

    /// Keeps of `places`, told by one reading, those far enough apart.
    fn keep_places(&mut self, places: Vec<(usize, H::State)>, starts: &[usize]) {
        let apart = LINES_BETWEEN_PLACES.min(self.highlighter.lines_per_frame().div_ceil(2));
        for (at, state) in places {
            let above = self.places.last().map_or(0, |(at, _)| line_of(*at, starts));
            if line_of(at, starts) >= above + apart {
                self.places.push((at, state));
            }
        }
    }
}

impl<H: Highlighter> Coloring for Colored<H> {
    fn changed(&mut self, same: usize, starts: &[usize]) {
        // A place holds while its own line is whole before the change, since a line may be what makes it one.
        let holds = |at: usize| {
            let below = starts.get(line_of(at, starts) + 1);
            below.is_some_and(|below| *below <= same)
        };
        let kept = self.places.partition_point(|(at, _)| holds(*at));
        self.places.truncate(kept);
        if self.next.as_ref().is_none_or(|(at, _)| !holds(*at)) {
            let last = self.places.last().cloned();
            self.next = Some(last.unwrap_or_else(|| (0, self.highlighter.start())));
        }
        let whole = self.spans.partition_point(|span| span.range.end <= same);
        self.spans.truncate(whole);
    }

    fn read_on(&mut self, code: &str, starts: &[usize], share: Share) -> Option<Range<usize>> {
        let (from, state) = self.next.take()?;
        let enough = match share {
            Share::Frame => {
                let lines = self.highlighter.lines_per_frame().max(1);
                starts.get(line_of(from, starts) + lines).copied()
            }
            Share::Rest => None,
        };
        let (found, places, stopped) = Tokens::read(&*self.highlighter, code, from, state, enough);
        self.next = stopped;
        self.keep_places(places, starts);
        let to = self.next.as_ref().map_or(code.len(), |(at, _)| *at);
        let first = self.spans.partition_point(|span| span.range.start < from);
        let end = match &self.next {
            Some(_) => self.spans.partition_point(|span| span.range.start < to),
            None => self.spans.len(),
        };
        let differs = different(&self.spans[first..end], &found);
        self.spans.splice(first..end, found);
        differs
    }

    fn is_finished(&self) -> bool {
        self.next.is_none()
    }

    fn spans(&self) -> &[CodeSpan] {
        &self.spans
    }
}

/// The line `at` is on, of those that start at `starts`.
fn line_of(at: usize, starts: &[usize]) -> usize {
    starts.partition_point(|&start| start <= at) - 1
}

/// The bytes from the first token `was` and `now` do not have alike to the end of the last.
fn different(was: &[CodeSpan], now: &[CodeSpan]) -> Option<Range<usize>> {
    let both = was.iter().zip(now);
    let alike = both.take_while(|(was, now)| was == now).count();
    let (was, now) = (&was[alike..], &now[alike..]);
    let start = [was.first(), now.first()].into_iter().flatten();
    let end = [was.last(), now.last()].into_iter().flatten();
    Some(start.map(|span| span.range.start).min()?..end.map(|span| span.range.end).max()?)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "coloring.model.test.rs"]
mod model_tests;
