use std::collections::HashSet;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;

#[test]
fn no_two_are_alike() {
    let drawn: HashSet<_> = (0..1_000).map(|_| RunId::random()).collect();
    assert_eq!(drawn.len(), 1_000);
}

#[test]
fn it_is_written_as_a_random_uuid() {
    for _ in 0..100 {
        let written = RunId::random().to_string();
        let lengths: Vec<_> = written.split('-').map(str::len).collect();
        assert_eq!(lengths, [8, 4, 4, 4, 12], "{written}");
        assert_eq!(&written[14..15], "4", "{written}");
        assert!("89ab".contains(&written[19..20]), "{written}");
        assert!(written.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
    }
}
