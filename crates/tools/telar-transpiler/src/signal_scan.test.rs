use super::*;

#[test]
fn rewrite_keys_signal_binding() {
    let out = rewrite_signal_decl("let count = signal(0i32);", Some("counter")).unwrap();
    assert_eq!(
        out,
        "let count = telar::signal_auto!(@key \"counter::count\", 0i32);"
    );
}

#[test]
fn an_unkeyed_rewrite_goes_through_the_same_macro() {
    assert_eq!(
        rewrite_signal_decl("let count = signal(0i32);", None).unwrap(),
        "let count = telar::signal_auto!(0i32);"
    );
    assert_eq!(
        rewrite_signal_decl("let open: RwSignal<Option<Open>> = signal(None);", None).unwrap(),
        "let open: RwSignal<Option<Open>> = telar::signal_auto!(type RwSignal<Option<Open>>, None);"
    );
}

#[test]
fn rewrite_skips_memos_and_plain_lets() {
    assert!(
        rewrite_signal_decl("let d = memo(move || 1);", Some("c")).is_none(),
        "a memo is not a signal declaration"
    );
    assert!(
        rewrite_signal_decl("let x = 5;", Some("c")).is_none(),
        "nor is a plain let"
    );
    assert!(
        rewrite_signal_decl("count.set(signal_like);", Some("c")).is_none(),
        "nor is a call that merely mentions one"
    );
}

#[test]
fn rewrite_preserves_nested_parens_and_mut() {
    let out = rewrite_signal_decl("let mut v = signal(vec![(1, 2)]);", Some("grid")).unwrap();
    assert_eq!(
        out,
        "let mut v = telar::signal_auto!(@key \"grid::v\", vec![(1, 2)]);"
    );
}

#[test]
fn detects_rw_signal() {
    let s = scan_signals("let count = signal(0i32);");
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].name, "count");
    assert_eq!(s[0].kind, SignalKind::RwSignal);
}

#[test]
fn detects_memo() {
    let s = scan_signals("let double = memo(move |_| count.get() * 2);");
    assert_eq!(s[0].name, "double");
    assert_eq!(s[0].kind, SignalKind::Memo);
}

#[test]
fn detects_a_signal_or_memo_typed_by_a_turbofish() {
    let s =
        scan_signals("let open = signal::<Option<u8>>(None);\nlet twice = memo::<u8>(move || 2);");
    let found: Vec<_> = s.iter().map(|s| (s.name.as_str(), s.kind)).collect();
    assert_eq!(
        found,
        vec![("open", SignalKind::RwSignal), ("twice", SignalKind::Memo)]
    );
}

#[test]
fn an_annotation_holding_an_equals_sign_still_names_the_signal() {
    let s = scan_signals("let it: RwSignal<Box<dyn Iterator<Item = u8>>> = signal(empty());");
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].name, "it");
}

#[test]
fn a_call_whose_name_only_begins_like_a_constructor_declares_no_signal() {
    let s = scan_signals("let s = signals(0);\nlet m = memoize(1);");
    assert!(s.is_empty(), "{s:?}");
}

#[test]
fn ignores_plain_let() {
    let s = scan_signals("let x = 5;");
    assert!(s.is_empty(), "a plain let declares no signal: {s:?}");
}

#[test]
fn rewrite_hands_the_macro_the_type_the_author_wrote() {
    let rewrite = |line: &str| rewrite_signal_decl(line, Some("c")).unwrap();
    assert_eq!(
        rewrite("let open: RwSignal<Option<Open>> = signal(None);"),
        "let open: RwSignal<Option<Open>> = telar::signal_auto!(@key \"c::open\", type RwSignal<Option<Open>>, None);"
    );
    assert_eq!(
        rewrite("    let mut rows: telar::RwSignal<Vec<(u8, Option<Row>)>> = signal(Vec::new());"),
        "    let mut rows: telar::RwSignal<Vec<(u8, Option<Row>)>> = telar::signal_auto!(@key \"c::rows\", type telar::RwSignal<Vec<(u8, Option<Row>)>>, Vec::new());"
    );
    assert_eq!(
        rewrite("let it: RwSignal<Box<dyn Iterator<Item = u8>>> = signal(empty());"),
        "let it: RwSignal<Box<dyn Iterator<Item = u8>>> = telar::signal_auto!(@key \"c::it\", type RwSignal<Box<dyn Iterator<Item = u8>>>, empty());"
    );
    assert_eq!(
        rewrite("let f: RwSignal<Box<dyn Fn() -> u8>> = signal(Box::new(|| 1));"),
        "let f: RwSignal<Box<dyn Fn() -> u8>> = telar::signal_auto!(@key \"c::f\", type RwSignal<Box<dyn Fn() -> u8>>, Box::new(|| 1));"
    );
    assert_eq!(
        rewrite("let r: ReadSignal<u8> = signal(0);"),
        "let r: ReadSignal<u8> = telar::signal_auto!(@key \"c::r\", type ReadSignal<u8>, 0);",
        "passed through as written, so a type `signal` cannot return fails in every flavor alike"
    );
}

#[test]
fn rewrite_reads_the_type_from_a_turbofish() {
    let rewrite = |line: &str| rewrite_signal_decl(line, Some("c")).unwrap();
    assert_eq!(
        rewrite("let open = signal::<Option<Open>>(None);"),
        "let open = telar::signal_auto!(@key \"c::open\", type telar::RwSignal<Option<Open>>, None);"
    );
    assert_eq!(
        rewrite("let f = signal::<Box<dyn Fn() -> u8>>(\n"),
        "let f = telar::signal_auto!(@key \"c::f\", type telar::RwSignal<Box<dyn Fn() -> u8>>, \n"
    );
}

#[test]
fn rewrite_leaves_an_unannotated_signal_untyped() {
    assert_eq!(
        rewrite_signal_decl("let status = signal(", Some("c")).unwrap(),
        "let status = telar::signal_auto!(@key \"c::status\", "
    );
}
