use super::*;

#[derive(Hash)]
struct Nothing;

#[derive(Hash)]
struct Todos {
    page: u32,
    by: String,
    tags: Vec<&'static str>,
}

#[test]
fn a_key_is_told_by_its_type_and_what_it_is_made_of() {
    assert_eq!(spelled(&Nothing), "Nothing");
    let todos = Todos {
        page: 2,
        by: "Ana \u{ff}".to_owned(),
        tags: vec!["a", "b"],
    };
    assert_eq!(spelled(&todos), r#"Todos(2, "Ana ÿ", 2, "a", "b")"#);
    assert_eq!(spelled(&Some(3_i8)), "Option(1, 3)");
}
