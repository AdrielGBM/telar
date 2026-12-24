use super::*;

fn spans(line: &str) -> Vec<(TokenKind, &str)> {
    header_tokens(line)
        .into_iter()
        .map(|token| (token.kind, &line[token.start..token.start + token.len]))
        .collect()
}

fn place(prefix: &str) -> Place {
    place_at_end(prefix).expect("a preview header").1
}

#[test]
fn tells_a_variant_from_the_meta_section() {
    assert_eq!(
        header_kind("[preview \"A\"]").map(|h| h.0),
        Some(HeaderKind::Variant)
    );
    assert_eq!(
        header_kind("[previews \"Forms/Checkbox\"]").map(|h| h.0),
        Some(HeaderKind::Meta)
    );
    assert_eq!(header_kind("[previewish]"), None);
    assert_eq!(header_kind("[preview, next]"), None, "Rust, not a header");
    assert_eq!(
        header_kind("[preview]").map(|h| h.0),
        Some(HeaderKind::Variant)
    );
    assert_eq!(header_kind("[view]"), None);
    assert_eq!(header_kind("col"), None);
}

#[test]
fn names_option_keys_arg_names_and_matrix_axes() {
    let line = "[preview \"Bound\" signals(agree:false label:\"a b\") args(tone:Tone::Ink) layout:centered matrix:(dir:[ltr rtl] size:[12 16] tone) animate]";
    assert_eq!(
        spans(line),
        vec![
            (TokenKind::OptionKey, "signals"),
            (TokenKind::ArgName(ArgList::Signals), "agree"),
            (TokenKind::ArgName(ArgList::Signals), "label"),
            (TokenKind::OptionKey, "args"),
            (TokenKind::ArgName(ArgList::Args), "tone"),
            (TokenKind::OptionKey, "layout"),
            (TokenKind::OptionKey, "matrix"),
            (TokenKind::MatrixAxis, "dir"),
            (TokenKind::MatrixAxis, "size"),
            (TokenKind::MatrixAxis, "tone"),
            (TokenKind::OptionKey, "animate"),
        ]
    );
}

#[test]
fn a_name_holding_what_looks_like_options_is_only_a_name() {
    let line = "[preview \"layout:centered signals(x:1)\" tags:[a b]]";
    assert_eq!(spans(line), vec![(TokenKind::OptionKey, "tags")]);
}

#[test]
fn finds_where_the_cursor_falls_in_a_header_being_typed() {
    assert_eq!(place("[preview \"A\" "), Place::OptionKey);
    assert_eq!(place("[preview \"A\" lay"), Place::OptionKey);
    assert_eq!(
        place("[preview \"A\" layout:"),
        Place::OptionValue(PreviewOption::Layout)
    );
    assert_eq!(
        place("[previews \"T\" matrix:th"),
        Place::OptionValue(PreviewOption::Matrix)
    );
    assert_eq!(place("[preview \"A\" layuot:"), Place::Elsewhere);
    assert_eq!(place("[preview \"A\" signals("), Place::ArgName);
    assert_eq!(place("[preview \"A\" signals(agree:"), Place::ArgValue);
    assert_eq!(place("[preview \"A\" signals(agree:false "), Place::ArgName);
    assert_eq!(place("[preview \"A\" args("), Place::ArgName);
    assert_eq!(place("[preview \"A\" matrix:("), Place::MatrixAxis);
    assert_eq!(
        place("[preview \"A\" matrix:(dir:[ltr "),
        Place::MatrixAxisValue("dir".into())
    );
    assert_eq!(
        place("[preview \"A\" signals(a:1) "),
        Place::OptionKey,
        "past the args"
    );
}

#[test]
fn no_completion_place_inside_a_string_or_past_the_header() {
    assert_eq!(place("[preview \"Def"), Place::Elsewhere);
    assert_eq!(place("[preview "), Place::Elsewhere);
    assert_eq!(place("[preview \"A\""), Place::Elsewhere);
    assert_eq!(place("[preview \"A\"] "), Place::Elsewhere);
    assert_eq!(
        place("[preview \"A\" signals(label:\"x y"),
        Place::Elsewhere
    );
}

#[test]
fn finds_the_token_under_a_cursor() {
    let line = "[preview \"A\" layout:centered]";
    let (token, text) = token_at(line, line.find("layout").unwrap() + 2).unwrap();
    assert_eq!((token.kind, text), (TokenKind::OptionKey, "layout"));
    assert!(token_at(line, line.find("centered").unwrap() + 2).is_none());
}

#[test]
fn every_option_is_described_and_completes_its_own_key() {
    for option in PreviewOption::ALL {
        assert!(!doc(option).is_empty(), "{}", option.key());
        assert!(
            snippet(option).starts_with(option.key()),
            "{}",
            option.key()
        );
    }
}
