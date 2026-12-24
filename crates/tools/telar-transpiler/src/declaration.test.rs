use super::*;

fn read<'a>(logic: &'a str, name: &str) -> Option<(&'a str, StructBody)> {
    struct_declaration(logic, name).map(|declared| {
        let from = declared.name;
        (&logic[from..declared.end], declared.body)
    })
}

#[test]
fn a_struct_ends_at_its_own_body_or_semicolon() {
    let rest = "\nlet a = { 1 };\nfn b() {}\n";
    for (declared, body) in [
        ("Props;", StructBody::Unit),
        ("Props<T>;", StructBody::Unit),
        ("Props<T> where T: Into<[u8; { 2 }]>;", StructBody::Unit),
        ("Props(u8, [u8; { 2 }]);", StructBody::Tuple),
        ("Props<T>(T) where T: Fn(u8) -> u8;", StructBody::Tuple),
    ] {
        let logic = format!("pub struct {declared}{rest}");
        assert_eq!(read(&logic, "Props"), Some((declared, body)), "{logic}");
    }
    for declared in [
        "Props {}",
        "Props<T: Fn() -> Vec<T>> { a: T }",
        "Props<T> where T: Fn(T) -> Vec<T>, [u8; { 1 }]: Sized { a: T }",
        "Props /* ; { */ { a: char = '{', b: &str = \"}\" }",
    ] {
        let logic = format!("pub struct {declared}{rest}");
        let (text, body) = read(&logic, "Props").expect(declared);
        assert_eq!(text, declared);
        assert!(matches!(body, StructBody::Named(_)), "{declared}: {body:?}");
    }
}

#[test]
fn a_struct_takes_the_comments_and_attributes_directly_above_it() {
    let declared = struct_declaration(
        "use a::B;\n// of nothing\n\n/// Said of it.\n#[derive(Clone)]\npub struct Props;\n",
        "Props",
    )
    .expect("it is declared");
    assert_eq!(declared.lines, (3, 5));
}

#[test]
fn another_struct_whose_name_starts_the_same_is_not_it() {
    assert_eq!(read("struct PropsBag { }\nstruct MyProps;", "Props"), None);
}

#[test]
fn a_struct_still_being_written_is_none() {
    for logic in [
        "struct Props",
        "struct Props {",
        "struct Props<T",
        "struct Props(",
    ] {
        assert_eq!(read(logic, "Props"), None, "{logic}");
    }
}
