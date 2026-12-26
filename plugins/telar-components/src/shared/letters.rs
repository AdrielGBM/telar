//! The letters of a text as a search compares them: whatever their case and their diacritics, composed or not, each knowing whether it is a letter of its own in the language in force.

use std::ops::Range;

use icu_normalizer::properties::{CanonicalDecompositionBorrowed, Decomposed};

const CANONICAL: CanonicalDecompositionBorrowed<'static> = CanonicalDecompositionBorrowed::new();

/// One letter of a text, without its case or its diacritics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Letter {
    base: char,
    /// What sets it apart from `base` where the language counts it as another letter: the diacritic, or the letter itself where it has none.
    own: Option<char>,
    /// Where it stands in the text, its diacritics included.
    pub(crate) at: Range<usize>,
}

/// How one letter stands for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Likeness {
    /// They are the same letter of the language in force, an "é" and an "e" in one that counts them as one.
    Same,
    /// They differ only in what the language in force tells two letters apart by, an "ñ" and an "n" in Spanish.
    Alike,
}

impl Letter {
    pub(crate) fn likeness(&self, other: &Self) -> Option<Likeness> {
        match (self.base == other.base, self.own == other.own) {
            (true, true) => Some(Likeness::Same),
            (true, false) => Some(Likeness::Alike),
            (false, _) => None,
        }
    }

    pub(crate) fn is_whitespace(&self) -> bool {
        self.base.is_whitespace()
    }
}

/// The letters of `text`, in the language in force, read reactively.
pub(crate) fn letters(text: &str) -> Vec<Letter> {
    let locale = telar::use_locale();
    let language = locale.as_ref().map_or("", |locale| locale.language());
    let mut letters: Vec<Letter> = Vec::with_capacity(text.len());
    for (start, c) in text.char_indices() {
        let at = start..start + c.len_utf8();
        for c in lowercase(c, language) {
            decomposed(
                c,
                &mut |part| match (letters.last_mut(), is_diacritic(part)) {
                    (Some(letter), true) => {
                        letter.at.end = at.end;
                        if own_letters(language).any(|own| {
                            CANONICAL.decompose(own) == Decomposed::Expansion(letter.base, part)
                        }) {
                            letter.own = Some(part);
                        }
                    }
                    _ => {
                        let own = own_letters(language).any(|own| own == part).then_some(part);
                        let letter = |base| Letter {
                            base,
                            own,
                            at: at.clone(),
                        };
                        match spelled(part) {
                            Some(bases) => letters.extend(bases.chars().map(letter)),
                            None => letters.push(letter(part)),
                        }
                    }
                },
            );
        }
    }
    letters
}

fn lowercase(c: char, language: &str) -> impl Iterator<Item = char> {
    let c = match (c, language) {
        ('I', "tr" | "az") => 'ı',
        _ => c,
    };
    c.to_lowercase()
}

fn decomposed(c: char, part: &mut impl FnMut(char)) {
    match CANONICAL.decompose(c) {
        Decomposed::Default => part(c),
        Decomposed::Singleton(same) => decomposed(same, part),
        Decomposed::Expansion(first, second) => {
            decomposed(first, part);
            decomposed(second, part);
        }
    }
}

/// Whether `c` is a diacritic of a Latin, Greek or Cyrillic letter. The combining marks of other scripts are letters of their own there: dropping them would take one syllable for another.
fn is_diacritic(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// The plain letters a letter Unicode does not decompose is searched by.
fn spelled(c: char) -> Option<&'static str> {
    Some(match c {
        'ø' => "o",
        'ł' => "l",
        'đ' | 'ð' => "d",
        'ħ' => "h",
        'ı' => "i",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        'þ' => "th",
        _ => return None,
    })
}

/// The letters `language` counts as letters of its alphabet rather than as another with a diacritic, as its dictionaries order them, and the Cyrillic ones every language writing them does.
fn own_letters(language: &str) -> impl Iterator<Item = char> {
    let own = match language {
        "es" | "gl" | "eu" | "ast" | "fil" | "tl" => "ñ",
        "da" | "nb" | "nn" | "no" => "æøå",
        "sv" | "fi" => "åäö",
        "is" => "áéíóúýðþæö",
        "fo" => "áíóúýðæø",
        "et" => "õäöüšž",
        "pl" => "ąćęłńóśźż",
        "cs" => "čřšž",
        "sk" => "äčôšž",
        "hu" => "öőüű",
        "ro" | "mo" => "ăâîșşțţ",
        "hr" | "bs" | "sr" | "sl" => "čćđšž",
        "lt" => "čšž",
        "lv" => "čģķļņšž",
        "sq" => "çë",
        "tr" | "az" => "çğıöşü",
        "vi" => "ăâđêôơư",
        "ku" => "çêîşû",
        "eo" => "ĉĝĥĵŝŭ",
        "mt" => "ċġħż",
        _ => "",
    };
    own.chars().chain("йўїѓќ".chars())
}

#[cfg(test)]
#[path = "letters.test.rs"]
mod tests;
