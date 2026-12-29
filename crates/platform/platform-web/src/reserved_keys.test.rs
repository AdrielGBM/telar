//! The chords a browser keeps from a page. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use platform_core::{Chord, ConsumedKeys, KeyboardConvention};
use telar_platform_web::{keys_reserved_in_a_tab, read_reserved_keys};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

fn chord(text: &str, keyboard: KeyboardConvention) -> ConsumedKeys {
    Chord::parse(text).unwrap().consumed_keys(keyboard)
}

#[wasm_bindgen_test]
fn a_page_in_a_tab_never_gets_the_chords_that_open_and_close_one() {
    for keyboard in [KeyboardConvention::Pc, KeyboardConvention::Mac] {
        for is_gecko in [false, true] {
            let reserved = keys_reserved_in_a_tab(keyboard, is_gecko);
            for kept in [
                "Mod+T",
                "Mod+N",
                "Mod+W",
                "Mod+Shift+W",
                "Ctrl+Tab",
                "Ctrl+PageUp",
            ] {
                assert!(reserved.contains(chord(kept, keyboard)), "{kept}");
            }
            for given in ["Mod+K", "Mod+S", "Mod+P", "Alt+Left", "F5", "T"] {
                assert!(!reserved.intersects(chord(given, keyboard)), "{given}");
            }
        }
    }
}

#[wasm_bindgen_test]
fn the_page_reads_the_chords_of_the_browser_it_is_in() {
    let reserved = read_reserved_keys(KeyboardConvention::Pc);
    let new_tab = chord("Ctrl+T", KeyboardConvention::Pc);
    assert!(reserved.is_empty() || reserved.contains(new_tab));
}
