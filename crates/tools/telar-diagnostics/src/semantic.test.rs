use super::*;

fn warnings(src: &str) -> Vec<String> {
    let doc = telar_parser::parse(src).expect("the probe parses");
    unsigiled_captures(&doc)
        .into_iter()
        .map(|d| d.message)
        .collect()
}

/// The case the compiler catches a whole build later, and answers with the wrong advice for this language.
#[test]
fn a_non_copy_binding_captured_twice_without_its_sigil_is_reported() {
    let found = warnings(
        "[logic]\nlet held = Rc::new(RefCell::new(0));\n\n[view]\ncol\n    button label:\"a\" on_press:(|| { held.take(); })\n    button label:\"b\" on_press:(|| { held.take(); })\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`$held`"), "{}", found[0]);
}

/// Sigiled is the fix, so saying it again would be noise.
#[test]
fn the_sigil_settles_it() {
    let found = warnings(
        "[logic]\nlet held = Rc::new(RefCell::new(0));\n\n[view]\ncol\n    button label:\"a\" on_press:(|| { $held.take(); })\n    button label:\"b\" on_press:(|| { $held.take(); })\n",
    );
    assert!(found.is_empty(), "{found:?}");
}

/// A `let` inside a helper's body binds a local of that helper, which no closure of the view can capture, however the view's own bindings happen to be named.
#[test]
fn a_binding_inside_a_function_is_not_the_views() {
    let found = warnings(
        "[logic]\nfn build() -> Rc<u8> {\n    let held = Rc::new(0);\n    held\n}\nlet held = build();\n\n[view]\ncol\n    button label:\"a\" on_press:(|| { held.take(); })\n    button label:\"b\" on_press:(|| { held.take(); })\n",
    );
    assert!(found.is_empty(), "{found:?}");
}

/// One closure moves it and that is correct, so there is nothing to warn about.
#[test]
fn one_closure_may_take_it() {
    let found = warnings(
        "[logic]\nlet held = Rc::new(RefCell::new(0));\n\n[view]\ncol\n    button label:\"a\" on_press:(|| { held.take(); })\n",
    );
    assert!(found.is_empty(), "{found:?}");
}

/// Nothing here knows types, so the check only fires on constructions whose type the text settles. A `Copy` binding captured by two closures is correct code, and warning about it would be the worse error.
#[test]
fn a_binding_that_might_be_copy_is_left_alone() {
    let found = warnings(
        "[logic]\nlet count = compute();\n\n[view]\ncol\n    button label:\"a\" on_press:(|| { use_it(count); })\n    button label:\"b\" on_press:(|| { use_it(count); })\n",
    );
    assert!(found.is_empty(), "{found:?}");
}

/// The check reads code, not prose. A translation key that happens to spell the binding is not a second closure taking it — the shape every settings form has, and one real project drew 42 warnings from it.
#[test]
fn a_binding_named_inside_a_string_is_not_a_capture() {
    let found = warnings(
        "[logic]\nlet save = Rc::new(|| {});\n\n[view]\ncol\n    label text:(Reactive::of(|| t!(\"settings.save.network\")))\n    button label:\"a\" on_press:save\n",
    );
    assert!(found.is_empty(), "{found:?}");
}

/// Every check names the `.rsx` line a person would go to, counted from the top of the file and not from the start of the zone it read: the capture on the line of its `let`, the key and the class on the line of their element.
#[test]
fn each_warning_is_on_the_rsx_line_it_is_about() {
    let src = "[logic]\n// state\n\nlet held = Rc::new(RefCell::new(0));\n\n[view]\ncol\n    text t\"nav.titel\"\n    button @missing label:\"a\" on_press:(|| { held.take(); })\n    button label:\"b\" on_press:(|| { held.take(); })\n";
    let doc = telar_parser::parse(src).expect("the probe parses");
    let keys = HashSet::from(["nav.title".to_string()]);
    let catalog = CatalogView::of(&keys);
    let mut found: Vec<(usize, String)> = semantic_diagnostics(&doc, catalog.as_ref(), &[])
        .into_iter()
        .map(|d| (d.span.line, d.message))
        .collect();
    found.sort();
    let lines: Vec<usize> = found.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [4, 8, 9], "{found:?}");
    assert!(found[0].1.contains("`$held`"), "{found:?}");
    assert!(found[1].1.contains("nav.titel"), "{found:?}");
    assert!(found[2].1.contains("@missing"), "{found:?}");
}
