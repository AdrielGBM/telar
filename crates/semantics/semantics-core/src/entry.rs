//! What a text field takes, which an editor keeps to and a platform answers with the keyboard and the suggestions that fit it.

use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// The characters a text field takes: any other typed, pasted, composed or assigned into it is left out.
///
/// It only filters: the keyboard a platform raises follows the field's [`TextKind`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Characters {
    /// Every character a line of text takes.
    #[default]
    Any,
    /// The decimal digits, `0` to `9` in whichever script the keyboard writes them (`٣`, `۳`, `३`), as a code, a PIN or a date is made of.
    Digits,
    /// Letters and digits of any script, and nothing between them.
    LettersAndDigits,
    /// The hexadecimal digits, `0` to `9` and `a` to `f` in either case, as a color is written.
    Hex,
}

impl Characters {
    /// Whether a field taking these characters takes `c`.
    pub fn takes(self, c: char) -> bool {
        match self {
            Self::Any => true,
            Self::Digits => decimal_digit(c).is_some(),
            Self::LettersAndDigits => c.is_alphanumeric(),
            Self::Hex => c.is_ascii_hexdigit(),
        }
    }
}

/// The value of `c` as a decimal digit of any script, `None` for anything else: `7` and `٧` are both 7.
pub fn decimal_digit(c: char) -> Option<u8> {
    let is_digit = |c: char| c.general_category() == GeneralCategory::DecimalNumber;
    if !is_digit(c) {
        return None;
    }
    // Unicode lays every script's decimal digits out as unbroken runs of ten from its zero, some runs back to back, so the first digit of the whole stretch is a zero.
    let start = (0..)
        .map_while(|back: u32| {
            char::from_u32(u32::from(c) - back)
                .filter(|&d| is_digit(d))
                .map(|_| back)
        })
        .last()
        .unwrap_or(0);
    u8::try_from(start % 10).ok()
}

/// What kind of text a field holds, for which a platform raises the keyboard that types it: one with an `@` for an address, the digits for a number.
///
/// It never filters what goes in, which [`Characters`] does, and offers nothing to fill the field with, which its [`Autofill`] does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextKind {
    /// Words: the full keyboard.
    #[default]
    Text,
    /// An email address.
    Email,
    /// A web address.
    Url,
    /// A phone number: the digits and the signs dialing takes.
    Phone,
    /// Whole digits and nothing else: a code, a PIN, a count, a part of a date.
    Digits,
    /// A number at or above zero that may have a fraction: the digits and a decimal separator.
    Decimal,
    /// A number that may be below zero and have a fraction. A document raises the full keyboard for it, since a phone's pad of digits and a separator may have no minus.
    Number,
}

impl TextKind {
    /// The direction text of this kind is written in whatever the language around it: an email address, a web address, a phone number and a number read left to right on a right-to-left page too, so `https://` stays at the start and a minus before the digits. `None` for words, which read in the direction of the box they stand in.
    pub fn direction(self) -> Option<crate::Direction> {
        match self {
            Self::Text => None,
            Self::Email | Self::Url | Self::Phone | Self::Digits | Self::Decimal | Self::Number => {
                Some(crate::Direction::Ltr)
            }
        }
    }
}

/// What a platform may offer to fill a text field with, from what it knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Autofill {
    /// Nothing: the platform offers no suggestions of its own.
    #[default]
    Off,
    /// A one-time code the platform received, as one sent by text message to sign in.
    OneTimeCode,
    /// The person's own email address.
    Email,
    /// A web address the person gave before, as their home page.
    Url,
    /// The person's own phone number.
    Phone,
    /// The password the person signs in with, which a password manager fills.
    CurrentPassword,
    /// A password the person is choosing, signing up or changing theirs, which a password manager offers to make up and keeps.
    NewPassword,
}

/// The case a text field keeps letters in: a letter typed, pasted, composed or assigned in another is turned into it before it goes in, so the field holds what it shows.
///
/// A platform raises the keyboard that types it: a document asks for capitals for [`Upper`](Self::Upper).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LetterCase {
    /// Letters as they are typed.
    #[default]
    AsTyped,
    /// Capitals, as a code read aloud or copied off a card is written.
    Upper,
}

impl LetterCase {
    /// What `c` becomes in a field keeping letters in this case: one character, or more where a capital is written with several.
    pub fn of(self, c: char) -> impl Iterator<Item = char> {
        let upper = match self {
            Self::AsTyped => None,
            Self::Upper => Some(c.to_uppercase()),
        };
        let kept = upper.is_none().then_some(c);
        upper.into_iter().flatten().chain(kept)
    }
}

#[cfg(test)]
#[path = "entry.test.rs"]
mod tests;
