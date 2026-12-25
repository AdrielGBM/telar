use super::*;

fn applied(was: &str, now: &str) -> String {
    let (at, long, stands) = changed(was, now);
    let units: Vec<u16> = was.encode_utf16().collect();
    let (at, end) = (at as usize, (at + long) as usize);
    let mut out = units[..at].to_vec();
    out.extend(stands.encode_utf16());
    out.extend(&units[end..]);
    String::from_utf16(&out).expect("no letter was cut in two")
}

#[test]
fn a_text_that_grew_only_has_its_end_written() {
    assert_eq!(changed("Some wor", "Some words"), (8, 0, "ds"));
}

#[test]
fn only_the_letters_that_changed_are_replaced_and_no_letter_is_cut_in_two() {
    assert_eq!(changed("3 files 🎉 read", "3 files 🎊 read"), (8, 2, "🎊"));
    for (was, now) in [
        ("", "all new"),
        ("all gone", ""),
        ("aaa", "aa"),
        ("aa", "aaa"),
        ("ñandú 🎉🎉", "ñandú 🎉"),
        ("one two three", "one 2 three"),
        ("same", "same"),
    ] {
        assert_eq!(applied(was, now), now, "{was:?} to {now:?}");
    }
}

#[test]
fn stretches_of_text_side_by_side_are_one_and_an_empty_one_is_none() {
    let mut out = Vec::new();
    for text in ["", "a", "b", ""] {
        push_text(&mut out, text);
    }
    assert_eq!(out, [Inline::Text("ab".into())]);
}
