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
fn an_attribute_above_a_struct_is_its_own_over_several_lines_and_a_statement_with_no_end_is_not() {
    for (logic, lines) in [
        (
            "use a::B;\n#[derive(\n    Clone,\n    Debug,\n)]\npub struct Props;\n",
            (1, 5),
        ),
        ("#[derive(Clone)] pub struct Props;\n", (0, 0)),
        ("let half = 1\n#[derive(Clone)]\nstruct Props;\n", (1, 2)),
    ] {
        let declared = struct_declaration(logic, "Props").expect("it is declared");
        assert_eq!(declared.lines, lines, "{logic}");
        assert!(
            matches!(&declared.attributes[..], [WrittenAttribute { kind: AttributeKind::Derive(traits), .. }] if traits[0] == "Clone"),
            "{logic}: {:?}",
            declared.attributes
        );
    }
}

#[test]
fn a_field_half_written_keeps_its_text_and_hides_no_other() {
    let fields = |body: &str| {
        let logic = format!("pub struct Props {{ {body} }}");
        let declared = struct_declaration(&logic, "Props").expect("it is declared");
        let fields = declared.fields(&logic).into_iter();
        fields
            .map(|field| {
                assert!(logic[field.at..].starts_with(&field.name), "{logic}");
                (field.name, field.ty, field.default)
            })
            .collect::<Vec<_>>()
    };
    let field = |name: &str, ty: &str, default: Option<&str>| {
        (
            name.to_string(),
            ty.to_string(),
            default.map(str::to_string),
        )
    };
    let last = || field("b", "u8", None);
    for (written, first) in [
        (
            "a: HashMap<u8, Vec<u8>> = x::<u8, u8>()",
            Some(field("a", "HashMap<u8, Vec<u8>>", Some("x::<u8, u8>()"))),
        ),
        ("a:", Some(field("a", "", None))),
        ("a: Vec<", Some(field("a", "Vec<", None))),
        ("a: u8 =", Some(field("a", "u8", Some("")))),
        ("a: u8 = 1 +", Some(field("a", "u8", Some("1 +")))),
        ("a: u8 c: u8", Some(field("a", "u8 c: u8", None))),
        ("pub type: u8", Some(field("type", "u8", None))),
        ("a", None),
        ("#[props(into)]", None),
    ] {
        let expected: Vec<_> = first.into_iter().chain([last()]).collect();
        assert_eq!(
            fields(&format!("{written}, pub b: u8")),
            expected,
            "{written}"
        );
    }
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
