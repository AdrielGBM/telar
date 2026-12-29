//! The chords a browser answers itself and never lets a page prevent.

use platform_core::{ChordModifiers, ConsumedKeys, KeyboardConvention};

use crate::{dom, preferences};

/// Where a page is shown in a window of its own, with no tabs for a chord to open or close.
const OWN_WINDOW: [&str; 4] = [
    "(display-mode: standalone)",
    "(display-mode: minimal-ui)",
    "(display-mode: window-controls-overlay)",
    "(display-mode: fullscreen)",
];

/// The chords the browser showing the page keeps for itself: none for an installed app in a window of its own.
pub fn read(keyboard: KeyboardConvention) -> ConsumedKeys {
    let has_own_window = OWN_WINDOW
        .iter()
        .any(|query| preferences::matches(query) == Some(true));
    if has_own_window {
        return ConsumedKeys::EMPTY;
    }
    let agent = dom::window().navigator().user_agent().unwrap_or_default();
    in_a_tab(keyboard, agent.contains("Firefox/"))
}

/// The chords a page in a tab is never asked about: a new tab or window, closing one, going to another and quitting, which would let a page hold the person in it.
pub fn in_a_tab(keyboard: KeyboardConvention, is_gecko: bool) -> ConsumedKeys {
    use ChordModifiers as M;
    use ConsumedKeys as K;
    let letters = |letters: &str| letters.chars().map(K::character).fold(K::EMPTY, K::with);
    let primary = keyboard.primary_chord();
    let with_shift = match is_gecko {
        true => "wp",
        false => "wnt",
    };
    let anywhere = letters("tnw").chord(primary)
        | letters(with_shift).chord(primary | M::SHIFT)
        | K::TAB.chord(M::CTRL)
        | K::TAB.chord(M::CTRL | M::SHIFT)
        | K::PAGING.chord(M::CTRL);
    anywhere
        | match keyboard {
            KeyboardConvention::Mac => letters("qhm").chord(M::META),
            KeyboardConvention::Pc => {
                let quit = if is_gecko {
                    letters("q").chord(M::CTRL)
                } else {
                    K::EMPTY
                };
                quit | K::function_key(4).chord(M::CTRL) | K::function_key(4).chord(M::ALT)
            }
        }
}
