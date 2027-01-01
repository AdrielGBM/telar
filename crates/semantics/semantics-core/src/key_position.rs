//! [`KeyPosition`]: which of the keys that write a character, or of the keypad, went down, whatever the layout prints on it.

use crate::{Key, NamedKey};

/// Declares [`KeyPosition`] with the name a document gives each key and the character it writes on a US keyboard; for a key of the keypad, what it types with Num Lock on and the name a chord calls it by.
macro_rules! key_positions {
    (
        writing { $($position:ident, $code:literal, $character:literal;)* }
        keypad { $($keypad:ident, $keypad_code:literal, $key:expr, $name:literal;)* }
    ) => {
        /// One of the keys that write a character on a US keyboard, or of the keypad, named by where it is and not by what the layout in force prints there: [`KeyA`](Self::KeyA) is the key right of Caps Lock, which writes `q` on a French keyboard, and [`Numpad7`](Self::Numpad7) is the keypad's key, which types a `7` as [`Digit7`](Self::Digit7) does.
        ///
        /// A shortcut names what a key prints; the position stands in for it only where the layout prints nothing a shortcut can name, and for a chord that names a key of the keypad, `Num7`, as [`KeyPress::readings`](crate::KeyPress::readings) says.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum KeyPosition {
            $(
                #[doc = concat!("The key that writes `", $character, "` on a US keyboard.")]
                $position,
            )*
            $(
                #[doc = concat!("The key of the keypad a chord calls `", $name, "`.")]
                $keypad,
            )*
        }

        impl KeyPosition {
            /// Every position there is.
            pub const ALL: &'static [Self] = &[$(Self::$position,)* $(Self::$keypad,)*];

            /// The position a document names `code`, as `KeyboardEvent.code` spells it; `None` for a key that has none.
            pub fn of_dom_code(code: &str) -> Option<Self> {
                match code {
                    $($code => Some(Self::$position),)*
                    $($keypad_code => Some(Self::$keypad),)*
                    _ => None,
                }
            }

            /// What the key types on a US keyboard with no modifier held, and Num Lock on for the keypad's.
            pub const fn us_key(self) -> Key {
                match self {
                    $(Self::$position => Key::Char($character),)*
                    $(Self::$keypad => $key,)*
                }
            }

            /// What a chord calls the key, for one of the keypad.
            pub(crate) const fn keypad_name(self) -> Option<&'static str> {
                match self {
                    $(Self::$keypad => Some($name),)*
                    _ => None,
                }
            }
        }
    };
}

impl KeyPosition {
    /// Whether the key is one of the keypad.
    pub const fn is_keypad(self) -> bool {
        self.keypad_name().is_some()
    }

    /// The key of the keypad that types `key` with Num Lock on, for a platform that says no more than that the key was there. Its decimal key types a point or a comma, as the locale writes decimals.
    pub fn of_keypad(key: &Key) -> Option<Self> {
        if *key == Key::Char(',') {
            return Some(Self::NumpadDecimal);
        }
        Self::ALL
            .iter()
            .copied()
            .find(|position| position.is_keypad() && position.us_key() == *key)
    }
}

key_positions! {
writing {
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
keypad {
    Numpad0, "Numpad0", Key::Char('0'), "Num0";
    Numpad1, "Numpad1", Key::Char('1'), "Num1";
    Numpad2, "Numpad2", Key::Char('2'), "Num2";
    Numpad3, "Numpad3", Key::Char('3'), "Num3";
    Numpad4, "Numpad4", Key::Char('4'), "Num4";
    Numpad5, "Numpad5", Key::Char('5'), "Num5";
    Numpad6, "Numpad6", Key::Char('6'), "Num6";
    Numpad7, "Numpad7", Key::Char('7'), "Num7";
    Numpad8, "Numpad8", Key::Char('8'), "Num8";
    Numpad9, "Numpad9", Key::Char('9'), "Num9";
    NumpadAdd, "NumpadAdd", Key::Char('+'), "NumAdd";
    NumpadSubtract, "NumpadSubtract", Key::Char('-'), "NumSubtract";
    NumpadMultiply, "NumpadMultiply", Key::Char('*'), "NumMultiply";
    NumpadDivide, "NumpadDivide", Key::Char('/'), "NumDivide";
    NumpadDecimal, "NumpadDecimal", Key::Char('.'), "NumDecimal";
    NumpadEnter, "NumpadEnter", Key::Named(NamedKey::Enter), "NumEnter";
}
}

#[cfg(test)]
#[path = "key_position.test.rs"]
mod tests;
