//! What an output's escapes draw, read as the terminal it was written for would.

use test_generated::{Just, collection, law, prop_oneof};

use super::*;

fn screen(written: &str) -> Screen {
    let mut screen = Screen::default();
    screen.follow(written);
    screen
}

fn drawn(written: &str) -> String {
    screen(written).text().to_owned()
}

fn named(index: u8) -> TerminalStyle {
    TerminalStyle {
        ink: Some(TerminalColor::Named(index)),
        ..TerminalStyle::default()
    }
}

/// The words each run covers, with its style.
fn styled_words(written: &str) -> Vec<(String, TerminalStyle)> {
    let screen = screen(written);
    let words = |run: &TerminalRun| screen.text()[run.range.clone()].to_owned();
    let runs = screen.page.runs.iter();
    runs.map(|run| (words(run), (*run.style).clone())).collect()
}

#[test]
fn a_color_styles_the_words_up_to_the_escape_that_ends_it() {
    let written = "ok \u{1b}[31merror\u{1b}[0m: \u{1b}[1;92mfixed\u{1b}[m\n";
    assert_eq!(drawn(written), "ok error: fixed\n");
    let bright = TerminalStyle {
        bold: true,
        ..named(10)
    };
    assert_eq!(
        styled_words(written),
        [("error".into(), named(1)), ("fixed".into(), bright)]
    );
}

#[test]
fn a_color_is_read_from_the_256_and_in_full_however_it_is_written() {
    let ink = |written: &str| styled_words(written)[0].1.ink;
    let full = |r, g, b| Some(TerminalColor::Full([r, g, b]));
    assert_eq!(ink("\u{1b}[38;5;9mx"), Some(TerminalColor::Named(9)));
    assert_eq!(ink("\u{1b}[38;5;208mx"), full(255, 135, 0));
    assert_eq!(ink("\u{1b}[38;5;232mx"), full(8, 8, 8));
    assert_eq!(ink("\u{1b}[38;2;1;2;3mx"), full(1, 2, 3));
    assert_eq!(ink("\u{1b}[38:2::1:2:3mx"), full(1, 2, 3));
    assert_eq!(ink("\u{1b}[38:2:1:2:3mx"), full(1, 2, 3));
    let after = styled_words("\u{1b}[58;5;9;3mx");
    assert!(after[0].1.italic && after[0].1.ink.is_none());
}

#[test]
fn every_style_is_taken_off_by_its_own_code() {
    for (on, off) in [
        ("1", "22"),
        ("2", "22"),
        ("3", "23"),
        ("4", "24"),
        ("4:3", "4:0"),
        ("7", "27"),
        ("9", "29"),
        ("35", "39"),
        ("105", "49"),
    ] {
        let words = styled_words(&format!("\u{1b}[{on}mon\u{1b}[{off}moff"));
        assert_eq!(words.len(), 1, "{on} then {off}: {words:?}");
        assert_eq!(words[0].0, "on");
    }
}

#[test]
fn a_progress_bar_is_the_one_line_it_ends_as() {
    let mut written = String::from("Compiling\n");
    for done in 0..=200 {
        let bar = "=".repeat(done / 10);
        written += &format!("\r\u{1b}[K\u{1b}[32m[{bar:<20}]\u{1b}[0m {done}/200");
    }
    let ended = format!("Compiling\n[{}] 200/200", "=".repeat(20));
    assert_eq!(drawn(&written), ended);
}

#[test]
fn what_is_written_over_is_replaced_and_what_is_not_stays() {
    assert_eq!(drawn("abcdef\rxy"), "xycdef");
    assert_eq!(drawn("abc\u{8}\u{8}x"), "axc");
    assert_eq!(drawn("abcdef\u{1b}[3D\u{1b}[K"), "abc");
    assert_eq!(drawn("abcdef\u{1b}[3D\u{1b}[1K"), "    ef");
    assert_eq!(drawn("abcdef\u{1b}[2K\rx"), "x");
    assert_eq!(
        drawn("one\ntwo\nthree\u{1b}[2A\rONE\u{1b}[E2"),
        "ONE\n2wo\nthree"
    );
    assert_eq!(drawn("one\ntwo\nthree\u{1b}[2F\u{1b}[J"), "");
    assert_eq!(drawn("a\u{1b}[5Gb\u{1b}[2Cc"), "a   b  c");
}

#[test]
fn moving_stops_at_the_lines_already_drawn() {
    assert_eq!(drawn("one\ntwo\u{1b}[99A\rONE"), "ONE\ntwo");
    assert_eq!(drawn("one\ntwo\u{1b}[99B\rTWO"), "one\nTWO");
    assert!(drawn("a\u{1b}[65535Cb").len() <= FARTHEST_COLUMN + 1);
}

#[test]
fn a_tab_moves_to_the_next_stop() {
    assert_eq!(drawn("a\tb\t\tc"), "a       b               c");
}

#[test]
fn a_wide_character_takes_two_columns_and_goes_whole() {
    assert_eq!(drawn("中文\rab"), "ab文");
    assert_eq!(drawn("中文\ra"), "a 文");
    assert_eq!(drawn("中文\u{1b}[2Gx"), " x文");
    assert_eq!(drawn("中文\u{1b}[3G\u{1b}[K"), "中");
}

#[test]
fn a_mark_stays_on_its_letter_and_goes_with_it() {
    assert_eq!(drawn("e\u{301}a"), "e\u{301}a");
    assert_eq!(drawn("e\u{301}a\rx"), "xa");
    assert_eq!(drawn("👩\u{200d}💻"), "👩\u{200d}💻");
}

#[test]
fn an_escape_that_is_no_drawing_is_swallowed() {
    for escape in [
        "\u{1b}]0;a title\u{7}",
        "\u{1b}]52;c;c2VjcmV0\u{7}",
        "\u{1b}]52;c;c2VjcmV0\u{1b}\\",
        "\u{1b}[2J",
        "\u{1b}[H",
        "\u{1b}[?25l",
        "\u{1b}[6n",
        "\u{1b}P1$qm\u{1b}\\",
        "\u{1b}(B",
        "\u{1b}c",
        "\u{7}",
        "\u{9b}",
    ] {
        assert_eq!(drawn(&format!("a{escape}b")), "ab", "{escape:?}");
    }
}

#[test]
fn what_a_program_draws_on_the_whole_screen_goes_with_it() {
    assert_eq!(drawn("a\u{1b}[?1049h\u{1b}[Hmenu\n\u{1b}[?1049lb"), "ab");
}

#[test]
fn a_link_leads_to_its_address_and_one_to_no_address_is_its_words() {
    let link = |address: &str| {
        let written = format!("\u{1b}]8;id=1;{address}\u{1b}\\words\u{1b}]8;;\u{1b}\\ after");
        assert_eq!(drawn(&written), "words after");
        styled_words(&written)
            .first()
            .and_then(|(_, style)| style.link.as_deref().cloned())
    };
    for address in ["https://example.com/a", "https://example.com/a;b=c"] {
        assert_eq!(link(address), Destination::external(address).ok());
    }
    assert_eq!(link("javascript:alert(1)"), None);
    assert_eq!(link("not an address"), None);
}

#[test]
fn an_escape_not_yet_whole_draws_nothing_until_it_is() {
    for cut in ["\u{1b}", "\u{1b}[", "\u{1b}[3", "\u{1b}]8;;https://exa"] {
        assert_eq!(drawn(&format!("a{cut}")), "a", "{cut:?}");
    }
}

#[test]
fn an_output_told_in_any_pieces_is_the_same_as_told_whole() {
    let piece = prop_oneof![
        Just("a"),
        Just("中"),
        Just("e\u{301}"),
        Just("\n"),
        Just("\r"),
        Just("\r\n"),
        Just("\t"),
        Just("\u{8}"),
        Just(" "),
        Just("\u{1b}[31m"),
        Just("\u{1b}[0m"),
        Just("\u{1b}[48;5;20m"),
        Just("\u{1b}[A"),
        Just("\u{1b}[2B"),
        Just("\u{1b}[3C"),
        Just("\u{1b}[K"),
        Just("\u{1b}[1K"),
        Just("\u{1b}[J"),
        Just("\u{1b}]8;;https://a.b\u{7}"),
        Just("\u{1b}]8;;\u{7}"),
    ];
    let pieces = collection::vec(piece, 0..30);
    law(1_000, pieces, |pieces| {
        let written = pieces.concat();
        let whole = screen(&written);
        let mut told = Screen::default();
        for (cut, _) in written.char_indices() {
            let before = told.text().to_owned();
            let changed = told.follow(&written[..cut]).unwrap_or(before.len());
            let shared = changed.min(before.len()).min(told.text().len());
            assert_eq!(before[..shared], told.text()[..shared], "{written:?}");
        }
        told.follow(&written);
        assert_eq!(told.text(), whole.text(), "{written:?}");
        assert_eq!(told.page.runs, whole.page.runs, "{written:?}");
    });
}

#[test]
fn an_output_that_is_another_is_read_from_its_start() {
    let mut screen = screen("\u{1b}[31mone\ntwo");
    screen.follow("two\nthree");
    assert_eq!((screen.text(), screen.page.runs.len()), ("two\nthree", 0));
}
