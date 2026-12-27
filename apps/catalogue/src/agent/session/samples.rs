//! What is said in the sessions the catalogue shows, in the language it is read in where it has been written in it, and in English in any other.

use telar::use_locale;

use super::script::Script;
use super::{samples_arabic, samples_english};

#[derive(Debug, PartialEq)]
pub struct Said {
    pub words: &'static str,
    pub answer: Script,
}

#[derive(Debug, PartialEq)]
pub struct Conversation {
    pub title: &'static str,
    pub earlier: &'static [Said],
    pub turns: &'static [Said],
}

#[derive(Debug, PartialEq)]
pub struct Suggestion {
    pub label: &'static str,
    pub words: &'static str,
    pub answers: &'static [Script],
}

pub struct Sample {
    pub conversations: &'static [Conversation],
    pub suggestions: &'static [Suggestion],
    pub others: &'static [Script],
}

pub fn sample() -> &'static Sample {
    match use_locale() {
        Some(locale) if locale.language() == "ar" => &samples_arabic::SAMPLE,
        _ => &samples_english::SAMPLE,
    }
}

pub fn answers_to(words: &str) -> &'static [Script] {
    let sample = sample();
    let mut suggestions = sample.suggestions.iter();
    suggestions
        .find(|suggestion| suggestion.words == words)
        .map_or(sample.others, |suggestion| suggestion.answers)
}
