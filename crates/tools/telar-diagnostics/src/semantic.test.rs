use super::*;

/// Every check names the `.rsx` line a person would go to, counted from the top of the file and not from the start of the zone it read.
#[test]
fn each_warning_is_on_the_rsx_line_it_is_about() {
    let src = "[logic]\n// state\n\nlet held = 0;\n\n[view]\ncol\n    text t\"nav.titel\"\n    button @missing label:\"a\"\n";
    let doc = telar_parser::parse(src).expect("the probe parses");
    let keys = HashSet::from(["nav.title".to_string()]);
    let catalog = CatalogView::of(&keys);
    let mut found: Vec<(usize, String)> = semantic_diagnostics(&doc, catalog.as_ref(), &[])
        .into_iter()
        .map(|d| (d.span.line, d.message))
        .collect();
    found.sort();
    let lines: Vec<usize> = found.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [8, 9], "{found:?}");
    assert!(found[0].1.contains("nav.titel"), "{found:?}");
    assert!(found[1].1.contains("@missing"), "{found:?}");
}
