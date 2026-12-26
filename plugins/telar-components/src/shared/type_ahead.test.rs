use super::*;

const LABELS: [&str; 4] = ["Delta", "Alpha", "Dune", "Disabled"];

fn find(search: &mut TypeAhead, c: char, from: Option<usize>) -> Option<usize> {
    search.extend(c).find(from, LABELS.len(), |i| {
        (LABELS[i] != "Disabled").then(|| LABELS[i].to_string())
    })
}

#[test]
fn a_repeated_letter_walks_the_rows_that_start_with_it() {
    let mut search = TypeAhead::default();
    assert_eq!(find(&mut search, 'd', None), Some(0));
    assert_eq!(find(&mut search, 'd', Some(0)), Some(2));
    assert_eq!(
        find(&mut search, 'd', Some(2)),
        Some(0),
        "past the last match it wraps, and a row the cursor may not stop on is passed over"
    );
}

#[test]
fn a_refined_query_holds_still_and_case_does_not_matter() {
    let mut search = TypeAhead::default();
    assert_eq!(find(&mut search, 'D', None), Some(0));
    assert_eq!(find(&mut search, 'u', Some(0)), Some(2));
    assert!(search.is_searching());
}

/// The rows the letter `typed` walks to in turn among `labels`, starting before the first.
fn walked(typed: char, labels: &[&str]) -> Vec<usize> {
    let mut search = TypeAhead::default();
    let mut at = None;
    labels
        .iter()
        .map(|_| {
            at = search
                .extend(typed)
                .find(at, labels.len(), |i| Some(labels[i].to_string()));
            at.expect("a row")
        })
        .collect()
}

#[test]
fn a_letter_finds_the_rows_that_start_with_it_under_a_diacritic() {
    telar::set_locale(telar::locale_tag!("fr"));
    assert_eq!(walked('e', &["Été", "Eau", "Écran"]), [0, 1, 2]);
    assert_eq!(walked('é', &["Été", "Eau"]), [0, 1]);
}

#[test]
fn a_letter_of_the_language_s_own_finds_the_rows_that_start_with_itself_first() {
    telar::set_locale(telar::locale_tag!("es"));
    assert_eq!(walked('n', &["Ñandú", "Nutria"]), [1, 0]);
    assert_eq!(walked('ñ', &["Nutria", "Ñandú"]), [1, 0]);
}

#[test]
fn nothing_matching_finds_nothing_and_an_empty_list_has_nothing_to_find() {
    let mut search = TypeAhead::default();
    assert_eq!(find(&mut search, 'z', Some(1)), None);
    assert_eq!(search.extend('a').find(None, 0, |_| None), None);
}
