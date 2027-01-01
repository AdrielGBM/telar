//! What the agent answers: scripts sent a piece at a time by the surface's clock, so the screens run with no model and no network behind them.

use std::time::Duration;

use telar::{clock_now, wait};
use web_time::Instant;

const LETTERS_PER_SECOND: u32 = 220;
const LETTERS_PER_PIECE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Beat {
    Wait(Duration),
    Think(&'static str),
    Write(&'static str),
    Lose(Duration),
}

impl Beat {
    fn lasts(self) -> Duration {
        match self {
            Self::Think(words) | Self::Write(words) => {
                Duration::from_secs(words.chars().count() as u64) / LETTERS_PER_SECOND
            }
            Self::Wait(lasts) | Self::Lose(lasts) => lasts,
        }
    }

    fn piece(self) -> Option<Piece> {
        match self {
            Self::Wait(_) => None,
            Self::Think(words) => Some(Piece::Thought(words)),
            Self::Write(words) => Some(Piece::Words(words)),
            Self::Lose(_) => Some(Piece::Lost),
        }
    }

    /// As much of it as comes at once, and what is left.
    fn cut(self) -> (Self, Option<Self>) {
        let halves = |words: &'static str| {
            let end = words.char_indices().nth(LETTERS_PER_PIECE);
            words.split_at(end.map_or(words.len(), |(at, _)| at))
        };
        let (kind, (now, rest)) = match self {
            Self::Think(words) => (Self::Think as fn(&'static str) -> Self, halves(words)),
            Self::Write(words) => (Self::Write as fn(&'static str) -> Self, halves(words)),
            Self::Wait(_) | Self::Lose(_) => return (self, None),
        };
        (kind(now), (!rest.is_empty()).then(|| kind(rest)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ending {
    Whole,
    Stopped,
    Refused,
    Failed(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Thinking,
    Writing,
    Reconnecting,
    Ended(Ending),
}

impl Progress {
    pub fn is_running(self) -> bool {
        !matches!(self, Self::Ended(_))
    }

    /// Whether the messages waiting behind the answer are sent after it: not once the person stopped it or it failed.
    pub fn lets_the_next_go(self) -> bool {
        matches!(self, Self::Ended(Ending::Whole | Ending::Refused))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Thought(&'static str),
    Words(&'static str),
    /// The connection is lost, and is being made again.
    Lost,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arrived {
    pub thought: String,
    pub thought_for: Duration,
    pub text: String,
    pub progress: Progress,
}

impl Arrived {
    pub fn nothing() -> Self {
        Self {
            thought: String::new(),
            thought_for: Duration::ZERO,
            text: String::new(),
            progress: Progress::Thinking,
        }
    }

    /// Takes in `piece`, which came `after` the message was sent.
    pub fn take(&mut self, piece: Piece, after: Duration) {
        match piece {
            Piece::Thought(words) => {
                self.thought.push_str(words);
                self.thought_for = after;
            }
            Piece::Words(words) => {
                self.text.push_str(words);
                self.progress = Progress::Writing;
            }
            Piece::Lost => self.progress = Progress::Reconnecting,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Script {
    pub beats: &'static [Beat],
    pub ending: Ending,
}

impl Script {
    pub fn whole(&self) -> Arrived {
        let mut arrived = Arrived::nothing();
        let mut after = Duration::ZERO;
        for beat in self.beats {
            after += beat.lasts();
            if let Some(piece) = beat.piece() {
                arrived.take(piece, after);
            }
        }
        arrived.progress = Progress::Ended(self.ending);
        arrived
    }
}

/// An answer on its way, as a client hands one over: a piece at a time, each waited for until it is due.
pub struct Reply {
    asked_at: Instant,
    /// How long after it was asked for the last piece handed over was due.
    due: Duration,
    beats: std::slice::Iter<'static, Beat>,
    beat: Option<Beat>,
    ending: Ending,
}

impl Reply {
    pub fn to(script: Script) -> Self {
        Self {
            asked_at: clock_now(),
            due: Duration::ZERO,
            beats: script.beats.iter(),
            beat: None,
            ending: script.ending,
        }
    }

    /// The next piece and how long after the message it came, `None` once the answer is whole, or how it ended otherwise.
    pub async fn next(&mut self) -> Result<Option<(Piece, Duration)>, Ending> {
        loop {
            let Some(beat) = self.beat.take().or_else(|| self.beats.next().copied()) else {
                return match self.ending {
                    Ending::Whole => Ok(None),
                    ending => Err(ending),
                };
            };
            let (now, rest) = beat.cut();
            self.beat = rest;
            if let Beat::Lose(lasts) = now {
                self.beat = Some(Beat::Wait(lasts));
            } else {
                self.due += now.lasts();
            }
            self.wait_until_due().await;
            if let Some(piece) = now.piece() {
                return Ok(Some((piece, self.due)));
            }
        }
    }

    async fn wait_until_due(&self) {
        let left = (self.asked_at + self.due).saturating_duration_since(clock_now());
        if !left.is_zero() {
            wait(left).await;
        }
    }
}

#[cfg(test)]
#[path = "script.test.rs"]
mod tests;
