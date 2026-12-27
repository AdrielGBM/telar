//! What the agent answers: scripts read off the surface's clock, so the screens run with no model and no network behind them.

use std::time::Duration;

const LETTERS_PER_SECOND: f32 = 220.0;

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
                Duration::from_secs_f32(words.chars().count() as f32 / LETTERS_PER_SECOND)
            }
            Self::Wait(lasts) | Self::Lose(lasts) => lasts,
        }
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

#[derive(Clone, Debug, PartialEq)]
pub struct Arrived {
    pub thought: String,
    pub thought_for: Duration,
    pub text: String,
    pub progress: Progress,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Script {
    pub beats: &'static [Beat],
    pub ending: Ending,
}

impl Script {
    pub fn after(&self, elapsed: Duration) -> Arrived {
        let mut arrived = Arrived {
            thought: String::new(),
            thought_for: Duration::ZERO,
            text: String::new(),
            progress: Progress::Thinking,
        };
        let mut left = elapsed;
        for beat in self.beats {
            let lasts = beat.lasts();
            let share = left.min(lasts);
            let come = |words: &'static str| {
                let letters = (share.as_secs_f32() * LETTERS_PER_SECOND).round() as usize;
                words.chars().take(letters)
            };
            match *beat {
                Beat::Wait(_) => {}
                Beat::Think(words) => arrived.thought.extend(come(words)),
                Beat::Write(words) => {
                    arrived.text.extend(come(words));
                    arrived.progress = Progress::Writing;
                }
                Beat::Lose(_) => arrived.progress = Progress::Reconnecting,
            }
            if matches!(beat, Beat::Wait(_) | Beat::Think(_)) {
                arrived.thought_for += share;
            }
            if left < lasts {
                return arrived;
            }
            left -= lasts;
        }
        arrived.progress = Progress::Ended(self.ending);
        arrived
    }

    pub fn whole(&self) -> Arrived {
        self.after(Duration::MAX)
    }
}

#[cfg(test)]
#[path = "script.test.rs"]
mod tests;
