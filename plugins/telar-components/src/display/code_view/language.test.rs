use super::*;

/// Tells the tokens it is made with, whatever the code says.
struct Says(&'static [&'static str], Vec<(Range<usize>, TokenKind)>);

impl Highlighter for Says {
    type State = ();

    fn names(&self) -> &[&str] {
        self.0
    }

    fn start(&self) {}

    fn lines_per_frame(&self) -> usize {
        1_000
    }

    fn read(&self, code: &str, _: usize, (): (), out: &mut Tokens<()>) -> Reading {
        for (range, kind) in &self.1 {
            out.token(range.clone(), *kind);
        }
        out.resume(code.len(), ())
    }
}

fn named(names: &'static [&'static str]) -> Grammar {
    Grammar::new(Says(names, Vec::new()))
}

#[test]
fn a_language_is_found_by_any_of_its_names_ignoring_case() {
    let shell = named(&["Shell", "sh", "bash"]);
    let known = Grammars::default().with(shell.clone());
    for name in ["Shell", "shell", "SH", "Bash"] {
        assert_eq!(known.find(name), CodeLanguage::Grammar(shell.clone()));
    }
    for name in ["rust", "RS"] {
        assert_eq!(known.find(name), CodeLanguage::Rust);
    }
    assert_eq!(known.find("rsx"), CodeLanguage::Rsx);
}

#[test]
fn a_name_no_language_goes_by_is_plain() {
    let known = Grammars::default().with(named(&["shell"]));
    for name in ["", "shel", "shell2"] {
        assert_eq!(known.find(name), CodeLanguage::Plain);
    }
    assert_eq!(known.of_path("notes.txt"), CodeLanguage::Plain);
    assert_eq!(known.of_path("shell"), CodeLanguage::Plain);
}

#[test]
fn a_file_is_in_the_language_its_extension_names() {
    let shell = named(&["shell", "sh"]);
    let known = Grammars::default().with(shell.clone());
    assert_eq!(known.of_path("bin/run.SH"), CodeLanguage::Grammar(shell));
    assert_eq!(known.of_path("src/main.rs"), CodeLanguage::Rust);
    assert_eq!(CodeLanguage::of_path("view/app.rsx"), CodeLanguage::Rsx);
}

#[test]
fn the_language_added_last_wins_a_name_two_go_by() {
    let own = named(&["rust"]);
    let known = Grammars::default().with(own.clone());
    assert_eq!(known.find("rust"), CodeLanguage::Grammar(own));
    assert_eq!(known.find("rs"), CodeLanguage::Rust);
}

#[test]
fn a_terminal_s_output_is_known_only_where_it_is_handed_in() {
    assert_eq!(Grammars::default().find("ansi"), CodeLanguage::Plain);
    let terminal = Grammar::terminal();
    let known = Grammars::default().with(terminal.clone());
    assert_eq!(known.find("ANSI"), CodeLanguage::Grammar(terminal));
}

#[test]
fn tokens_that_overlap_run_past_the_end_or_split_a_character_are_left_plain() {
    let code = "a\u{e9}b cd";
    let says = Says(
        &["says"],
        vec![
            (0..1, TokenKind::Keyword),
            (1..2, TokenKind::String),
            (1..3, TokenKind::Type),
            (2..4, TokenKind::Number),
            (0..4, TokenKind::Number),
            (3..3, TokenKind::Number),
            (5..7, TokenKind::Comment),
            (6..9, TokenKind::Number),
        ],
    );
    assert_eq!(
        Tokens::of(&says, code).spans(),
        [
            CodeSpan::new(0..1, TokenKind::Keyword),
            CodeSpan::new(1..3, TokenKind::Type),
            CodeSpan::new(5..7, TokenKind::Comment),
        ]
    );
}

#[test]
fn the_block_s_own_languages_tell_where_reading_may_start_again() {
    let code = "let a = 1;\nlet b = 2;\n";
    let whole = Tokens::of(&RUST, code);
    let places: Vec<usize> = whole.places().iter().map(|(at, ())| *at).collect();
    assert_eq!(places, [11, 22]);
    let (rest, ..) = Tokens::read(&RUST, code, 11, (), None);
    let after: Vec<_> = whole
        .spans()
        .iter()
        .filter(|span| span.range.start >= 11)
        .cloned()
        .collect();
    assert_eq!(rest, after);
}
