use super::*;

#[test]
fn an_id_is_two_or_more_parts_that_each_start_with_a_letter() {
    for id in ["org.example.Notes", "io.github.some_one.my-app", "a.b2"] {
        assert_eq!(AppId::parse(id).unwrap().as_str(), id);
    }
    for text in [
        "",
        "notes",
        "org..notes",
        ".org.notes",
        "org.notes.",
        "org.2notes",
        "org.my notes",
        "org.notas\u{301}",
        "org.notes/x",
    ] {
        let error = AppId::parse(text).unwrap_err();
        assert!(error.to_string().contains(&format!("`{text}`")), "{error}");
    }
    assert!(AppId::parse(&format!("org.{}", "a".repeat(252))).is_err());
}

#[test]
fn an_application_that_names_no_id_gets_a_valid_one_from_its_package() {
    for (package, id) in [
        ("notes", "com.example.notes"),
        ("my-app", "com.example.myapp"),
        ("my_app2", "com.example.myapp2"),
        ("_3d-view", "com.example.dview"),
        ("_", "com.example.app"),
    ] {
        let named = AppId::for_package(package);
        assert_eq!(named.as_str(), id);
        assert_eq!(AppId::parse(id), Ok(named));
    }
}

#[test]
fn an_id_says_whether_the_application_has_yet_to_name_its_own() {
    assert!(AppId::for_package("notes").is_placeholder());
    for named in ["org.example.Notes", "com.examples.notes", "com.acme.notes"] {
        assert!(!AppId::parse(named).unwrap().is_placeholder(), "{named}");
    }
}
