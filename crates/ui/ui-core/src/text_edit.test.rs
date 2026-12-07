use super::*;

#[test]
fn boundaries_step_over_whole_characters() {
    let text = "añ日";
    assert_eq!(next_boundary(text, 0), 1);
    assert_eq!(next_boundary(text, 1), 3);
    assert_eq!(next_boundary(text, 3), 6);
    assert_eq!(next_boundary(text, 6), 6);
    assert_eq!(prev_boundary(text, 6), 3);
    assert_eq!(prev_boundary(text, 3), 1);
    assert_eq!(prev_boundary(text, 0), 0);
    assert_eq!(floor_boundary(text, 2), 1);
    assert_eq!(floor_boundary(text, 99), 6);
}

#[test]
fn a_word_is_the_run_of_letters_a_press_lands_in() {
    let text = "dijo «mañana», y_se fue";
    let at = text.find("ñ").unwrap();
    assert_eq!(&text[word_at(text, at)], "mañana");
    assert_eq!(&text[word_at(text, text.find("y_se").unwrap())], "y_se");
    assert_eq!(&text[word_at(text, text.find(' ').unwrap())], " ");
    assert_eq!(&text[word_at(text, text.find('«').unwrap())], "«");
}

#[test]
fn a_number_with_its_separators_is_one_word() {
    let text = "costó 1.25 o 1,000 (v3.14)";
    assert_eq!(&text[word_at(text, text.find("25").unwrap())], "1.25");
    assert_eq!(&text[word_at(text, text.find("000").unwrap())], "1,000");
    assert_eq!(&text[word_at(text, text.find("14").unwrap())], "v3.14");
    assert_eq!(&text[word_at(text, text.find('(').unwrap())], "(");
}

#[test]
fn a_press_past_the_end_of_a_line_takes_the_word_before_it() {
    let text = "uno dos\ntres";
    assert_eq!(&text[word_at(text, text.find('\n').unwrap())], "dos");
    assert_eq!(&text[word_at(text, text.len())], "tres");
    assert_eq!(word_at("a\n\nb", 2), 2..2);
    assert_eq!(word_at("", 0), 0..0);
}

#[test]
fn a_line_runs_between_the_breaks_around_it() {
    let text = "uno\ndos tres\ncuatro";
    assert_eq!(&text[line_at(text, text.find("tres").unwrap())], "dos tres");
    assert_eq!(&text[line_at(text, 0)], "uno");
    assert_eq!(&text[line_at(text, text.len())], "cuatro");
}

#[test]
fn a_run_of_presses_takes_a_word_then_a_line_and_a_fourth_starts_over() {
    let taken: Vec<Granularity> = (1..=7)
        .map(|n| Granularity::of_presses(PressCount::new(n).unwrap()))
        .collect();
    assert_eq!(
        taken,
        [
            Granularity::Cluster,
            Granularity::Word,
            Granularity::Line,
            Granularity::Cluster,
            Granularity::Word,
            Granularity::Line,
            Granularity::Cluster,
        ]
    );
}

const FLAG: &str = "\u{1f1ea}\u{1f1f8}";
const CODER: &str = "\u{1f469}\u{200d}\u{1f4bb}";
const ACUTE_E: &str = "e\u{301}";

#[test]
fn boundaries_step_over_whole_grapheme_clusters() {
    for cluster in [FLAG, CODER, ACUTE_E] {
        let text = format!("a{cluster}b");
        let after = 1 + cluster.len();
        assert_eq!(next_boundary(&text, 1), after, "{cluster:?} is one step");
        assert_eq!(
            prev_boundary(&text, after),
            1,
            "{cluster:?} is one step back"
        );
        assert_eq!(
            floor_boundary(&text, 2),
            1,
            "a caret inside {cluster:?} stands before it"
        );
    }
}

#[test]
fn two_flags_in_a_row_are_two_steps() {
    let text = format!("{FLAG}{FLAG}");
    assert_eq!(next_boundary(&text, 0), FLAG.len());
    assert_eq!(prev_boundary(&text, text.len()), FLAG.len());
}

#[test]
fn a_letter_with_its_mark_is_part_of_the_word() {
    let text = "un cafe\u{301} solo";
    let at = text.find('c').unwrap();
    assert_eq!(&text[word_at(text, at)], "cafe\u{301}");
    assert_eq!(
        &text[word_at(text, text.find('\u{301}').unwrap())],
        "cafe\u{301}"
    );
}

/// The places a move by word stops at from the start of `text` on, and from its end back.
fn word_stops(text: &str) -> (Vec<&str>, Vec<&str>) {
    let mut on = Vec::new();
    let mut at = 0;
    while at < text.len() {
        at = next_word_end(text, at);
        on.push(&text[..at]);
    }
    let mut back = Vec::new();
    let mut at = text.len();
    while at > 0 {
        at = prev_word_start(text, at);
        back.push(&text[at..]);
    }
    (on, back)
}

#[test]
fn a_move_by_word_lands_after_the_next_word_and_before_the_previous_one() {
    let (on, back) = word_stops("¿Qué  tal?—dijo el niño.");
    assert_eq!(
        on,
        [
            "¿Qué",
            "¿Qué  tal",
            "¿Qué  tal?—dijo",
            "¿Qué  tal?—dijo el",
            "¿Qué  tal?—dijo el niño",
            "¿Qué  tal?—dijo el niño.",
        ]
    );
    assert_eq!(
        back,
        [
            "niño.",
            "el niño.",
            "dijo el niño.",
            "tal?—dijo el niño.",
            "Qué  tal?—dijo el niño.",
            "¿Qué  tal?—dijo el niño.",
        ]
    );
}

#[test]
fn a_move_by_word_from_inside_one_goes_to_its_own_ends() {
    let text = "señorita bien";
    let inside = text.find("ita").unwrap();
    assert_eq!(&text[..next_word_end(text, inside)], "señorita");
    assert_eq!(&text[prev_word_start(text, inside)..], text);
}

#[test]
fn a_move_by_word_crosses_line_breaks_and_blank_lines() {
    let text = "uno\n\n  dos\ntres";
    assert_eq!(&text[..next_word_end(text, 3)], "uno\n\n  dos");
    let dos = text.find("dos").unwrap();
    assert_eq!(prev_word_start(text, dos), 0);
    assert_eq!(&text[next_word_end(text, dos + 3)..], "");
}

#[test]
fn a_number_or_a_contraction_is_one_word_to_move_over() {
    let text = "costó 1.25 y don't";
    let (on, _) = word_stops(text);
    assert_eq!(
        on,
        ["costó", "costó 1.25", "costó 1.25 y", "costó 1.25 y don't"]
    );
}

#[test]
fn a_move_by_word_with_none_that_way_goes_to_the_end_of_the_text() {
    let text = "  ¡¿…?!  ";
    assert_eq!(next_word_end(text, 0), text.len());
    assert_eq!(prev_word_start(text, text.len()), 0);
}
