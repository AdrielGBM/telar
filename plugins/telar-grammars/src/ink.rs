//! What a scope of a syntax says of the text it covers, as one byte of a baked syntax.

use telar_components::TokenKind;

/// What a scope says of the text it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ink {
    /// Nothing: the text is what it was around it.
    Silent,
    Says(TokenKind),
}

const KINDS: [TokenKind; 24] = [
    TokenKind::Plain,
    TokenKind::Keyword,
    TokenKind::Type,
    TokenKind::Function,
    TokenKind::String,
    TokenKind::Number,
    TokenKind::Comment,
    TokenKind::Punctuation,
    TokenKind::Operator,
    TokenKind::Attribute,
    TokenKind::Tag,
    TokenKind::Reactive,
    TokenKind::Class,
    TokenKind::Section,
    TokenKind::Property,
    TokenKind::Variable,
    TokenKind::Constant,
    TokenKind::Escape,
    TokenKind::Inserted,
    TokenKind::Deleted,
    TokenKind::Emphasis,
    TokenKind::Strong,
    TokenKind::Link,
    TokenKind::Invalid,
];

impl Ink {
    pub(crate) fn from_byte(byte: u8) -> Self {
        let place = usize::from(byte).checked_sub(1);
        place
            .and_then(|place| KINDS.get(place))
            .map_or(Self::Silent, |kind| Self::Says(*kind))
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn to_byte(self) -> u8 {
        match self {
            Self::Silent => 0,
            Self::Says(kind) => {
                let place = KINDS.iter().position(|known| *known == kind);
                place.expect("every kind has its byte") as u8 + 1
            }
        }
    }

    /// The kind of the text this covers, inside text of `around`. A string that is a key is one: what a quoted name is drawn as is what it names.
    pub(crate) fn over(self, around: TokenKind) -> TokenKind {
        match self {
            Self::Silent => around,
            Self::Says(TokenKind::String) if around == TokenKind::Property => around,
            Self::Says(kind) => kind,
        }
    }
}
