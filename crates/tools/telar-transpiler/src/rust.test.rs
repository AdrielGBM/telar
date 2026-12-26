use super::*;

fn idents(expr: &str) -> Vec<String> {
    free_idents(expr).unwrap_or_else(|| panic!("`{expr}` did not parse"))
}

#[test]
fn a_field_a_method_and_a_path_segment_are_not_bindings() {
    assert_eq!(idents("seat(&desk, id).x"), ["seat", "desk", "id"]);
    assert_eq!(idents("crate::scale::md()"), Vec::<String>::new());
    assert_eq!(idents("value.clamp(lo, hi)"), ["value", "lo", "hi"]);
    assert_eq!(idents("Style { pad, ..base }"), ["pad", "base"]);
}

#[test]
fn a_closure_parameter_shadows_the_scope_it_sits_in() {
    assert_eq!(
        idents("items.iter().map(|x| x + offset)"),
        ["items", "offset"]
    );
    assert_eq!(idents("|n| { let m = n * 2; m + k }"), ["k"]);
}

#[test]
fn a_pattern_binds_every_name_it_introduces() {
    assert_eq!(
        idents("match slot { Some((a, b)) => a + b, None => fallback }"),
        ["slot", "fallback"]
    );
}

/// `$` is the markup's sugar and not Rust, so a value still carrying one has to be substituted before it can be read — saying so is what keeps the caller's fallback scan reachable.
#[test]
fn text_that_is_not_an_expression_says_so_instead_of_guessing() {
    assert_eq!(free_idents("$count.get()"), None);
    assert_eq!(free_idents("col gap:8"), None);
    assert_eq!(idents("12px"), Vec::<String>::new());
}

#[test]
fn a_condition_and_an_arm_bind_each_name_of_their_patterns_once() {
    let chained = "let Some(Edit { a, .. }) = $edit && $open && let Some(b) = a.next";
    assert_eq!(condition_bindings(chained), ["a", "b"]);
    assert_eq!(&chained[condition_value(chained).unwrap()..][..6], " $edit");
    assert_eq!(condition_bindings("$open && a == b"), Vec::<String>::new());
    assert_eq!(condition_value("$open && a == b"), None);

    assert_eq!(arm_bindings("(Some(a), b) | (b, Some(a))"), ["a", "b"]);
    assert_eq!(arm_bindings("Point { x, y: _ } if x > $low"), ["x"]);
    assert_eq!(arm_bindings("Some("), Vec::<String>::new());
}

#[test]
fn a_name_that_is_not_the_binding_is_not_free() {
    for code in [
        "move || s.x.get()",
        "move || s.x()",
        "move || x::new()",
        "move || m::x::new()",
        "move || x!()",
        "move || 'x: loop { break 'x; }",
        "move || format!(\"{x}\", x = 1)",
        "move || { fn g(x: u8) -> u8 { x } g(1) }",
        "move || { \"x\"; 'x' }",
        "move || Config { x: y }",
    ] {
        assert!(!idents(code).contains(&"x".to_string()), "{code}");
    }
    assert_eq!(idents("move || Config { x: y, z }"), ["y", "z"]);
}

#[test]
fn a_binding_made_inside_a_closure_shadows_the_one_around_it() {
    for code in [
        "move || { let x = 1; x }",
        "move |p: P| { let P { x, .. } = p; x }",
        "move |o: Option<u8>| if let Some(x) = o { x } else { 0 }",
        "move |o: Option<u8>| match o { Some(x) if x > 1 => x, _ => 0 }",
        "move |v: Vec<u8>| { for x in v { drop(x); } }",
    ] {
        assert!(!idents(code).contains(&"x".to_string()), "{code}");
    }
    assert_eq!(
        idents("move |o: Option<u8>| { if let Some(x) = o { x } else { x.get() } }"),
        ["x"]
    );
}

#[test]
fn a_macro_argument_is_free() {
    assert_eq!(
        idents("println!(\"{}\", x.get(), y = z.peek())"),
        ["x", "z"]
    );
    assert_eq!(idents("custom!(x => x.get())"), ["x"]);
}

#[test]
fn a_name_a_format_string_captures_is_free_in_every_format_macro() {
    for code in [
        "format!(\"{x}\")",
        "format_args!(\"{x:?}\")",
        "println!(\"{x:>8}\")",
        "eprintln!(\"{x}\")",
        "print!(\"{x}\")",
        "panic!(\"{x}\")",
        "unreachable!(\"{x}\")",
        "write!(out, \"{x}\")",
        "writeln!(out, \"{x}\")",
        "assert!(ok, \"{x}\")",
        "assert_eq!(a, b, \"{x}\")",
        "debug_assert_ne!(a, b, \"{x}\")",
        "tracing::info!(\"{x}\")",
        "warn!(target: \"t\", n = 1, \"{x}\")",
        "anyhow::bail!(\"{x}\")",
        "format!(\"{:w$.p$}\", 1.0, w = 4, p = x)",
        "format!(\"{:x$}\", 1)",
        "format!(\"{{{x}}}\")",
    ] {
        assert!(idents(code).contains(&"x".to_string()), "{code}");
    }
}

#[test]
fn a_format_string_names_nothing_it_does_not_capture() {
    for code in [
        "format!(\"{{x}}\")",
        "format!(\"{{x}} {}\", 1)",
        "format!(\"{0}\", 1)",
        "format!(\"{x}\", x = 1)",
        "assert_eq!(\"{x}\", s)",
        "custom!(\"{x}\")",
        "t!(\"key\", x = 1)",
        "|x: u8| format!(\"{x}\")",
        "{ let s = \"{x}\"; s }",
    ] {
        assert!(!idents(code).contains(&"x".to_string()), "{code}");
    }
}

#[test]
fn free_idents_sees_a_name_a_format_string_captures() {
    assert_eq!(
        idents("format!(\"{label}: {} {{n}}\", value)"),
        ["value", "label"]
    );
}
