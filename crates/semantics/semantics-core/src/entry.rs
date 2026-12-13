//! What a text field takes, which an editor keeps to and a platform answers with the keyboard and the suggestions that fit it.

/// The characters a text field takes: any other typed, pasted, composed or assigned into it is left out.
///
/// A platform raises the keyboard that types them: a document asks for a numeric one for [`Digits`](Self::Digits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Characters {
    /// Every character a line of text takes.
    #[default]
    Any,
    /// The digits `0` to `9`, as a code or a PIN is made of.
    Digits,
    /// Letters and digits of any script, and nothing between them.
    LettersAndDigits,
}

impl Characters {
    /// Whether a field taking these characters takes `c`.
    pub fn takes(self, c: char) -> bool {
        match self {
            Self::Any => true,
            Self::Digits => c.is_ascii_digit(),
            Self::LettersAndDigits => c.is_alphanumeric(),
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
