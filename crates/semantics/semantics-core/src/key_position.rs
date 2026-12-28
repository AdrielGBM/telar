//! [`KeyPosition`]: which of the keys that write a character went down, whatever the layout prints on it.

/// Declares [`KeyPosition`] with the name a document gives each key and the character it writes on a US keyboard.
macro_rules! key_positions {
    ($($position:ident, $code:literal, $character:literal;)*) => {
        /// One of the keys that write a character on a US keyboard, named by where it is and not by what the layout in force prints there: [`KeyA`](Self::KeyA) is the key right of Caps Lock, which writes `q` on a French keyboard.
        ///
        /// A shortcut names what a key prints; the position stands in for it only where the layout prints nothing a shortcut can name, as [`KeyPress::readings`](crate::KeyPress::readings) says.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum KeyPosition {
            $(
                #[doc = concat!("The key that writes `", $character, "` on a US keyboard.")]
                $position,
            )*
        }

        impl KeyPosition {
            /// Every position there is.
            pub const ALL: &'static [Self] = &[$(Self::$position),*];

            /// The position a document names `code`, as `KeyboardEvent.code` spells it; `None` for a key that writes nothing on a US keyboard.
            pub fn of_dom_code(code: &str) -> Option<Self> {
                match code {
                    $($code => Some(Self::$position),)*
                    _ => None,
                }
            }

            /// What the key writes on a US keyboard with no modifier held.
            pub const fn us_character(self) -> char {
                match self {
                    $(Self::$position => $character,)*
                }
            }
        }
    };
}

key_positions! {
    Backquote, "Backquote", '`';
    Digit1, "Digit1", '1';
    Digit2, "Digit2", '2';
    Digit3, "Digit3", '3';
    Digit4, "Digit4", '4';
    Digit5, "Digit5", '5';
    Digit6, "Digit6", '6';
    Digit7, "Digit7", '7';
    Digit8, "Digit8", '8';
    Digit9, "Digit9", '9';
    Digit0, "Digit0", '0';
    Minus, "Minus", '-';
    Equal, "Equal", '=';
    KeyQ, "KeyQ", 'q';
    KeyW, "KeyW", 'w';
    KeyE, "KeyE", 'e';
    KeyR, "KeyR", 'r';
    KeyT, "KeyT", 't';
    KeyY, "KeyY", 'y';
    KeyU, "KeyU", 'u';
    KeyI, "KeyI", 'i';
    KeyO, "KeyO", 'o';
    KeyP, "KeyP", 'p';
    BracketLeft, "BracketLeft", '[';
    BracketRight, "BracketRight", ']';
    Backslash, "Backslash", '\\';
    KeyA, "KeyA", 'a';
    KeyS, "KeyS", 's';
    KeyD, "KeyD", 'd';
    KeyF, "KeyF", 'f';
    KeyG, "KeyG", 'g';
    KeyH, "KeyH", 'h';
    KeyJ, "KeyJ", 'j';
    KeyK, "KeyK", 'k';
    KeyL, "KeyL", 'l';
    Semicolon, "Semicolon", ';';
    Quote, "Quote", '\'';
    KeyZ, "KeyZ", 'z';
    KeyX, "KeyX", 'x';
    KeyC, "KeyC", 'c';
    KeyV, "KeyV", 'v';
    KeyB, "KeyB", 'b';
    KeyN, "KeyN", 'n';
    KeyM, "KeyM", 'm';
    Comma, "Comma", ',';
    Period, "Period", '.';
    Slash, "Slash", '/';
}

#[cfg(test)]
#[path = "key_position.test.rs"]
mod tests;
