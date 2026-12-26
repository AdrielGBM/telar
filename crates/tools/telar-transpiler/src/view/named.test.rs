use super::*;

fn expanded(source: &str) -> Result<Vec<ViewNode>, String> {
    let doc = telar_parser::parse(source).unwrap();
    expand(&doc.view.nodes, &doc.named_views)
}

fn tags(nodes: &[ViewNode]) -> Vec<String> {
    let mut out = Vec::new();
    for node in nodes {
        if let ViewNode::Element(el) = node {
            out.push(el.tag.clone());
            out.extend(tags(&el.children));
        }
    }
    out
}

#[test]
fn a_placement_stands_for_the_named_view_each_time_it_is_written() {
    let nodes = expanded(
        "[view]\ncol\n    view card\n    row\n        view card\n\n[view \"card\"]\nbox\n    text \"x\"\n",
    )
    .unwrap();
    assert_eq!(tags(&nodes), ["col", "box", "text", "row", "box", "text"]);
}

#[test]
fn a_named_view_may_place_another() {
    let nodes = expanded(
        "[view]\nview outer\n\n[view \"outer\"]\ncol\n    view inner\n\n[view \"inner\"]\ntext \"x\"\n",
    )
    .unwrap();
    assert_eq!(tags(&nodes), ["col", "text"]);
}

#[test]
fn a_placement_hands_each_value_in_the_order_its_view_names_them() {
    let nodes = expanded(
        "[view]\nview card with:(\"a, b\", move |x, y| x < y, signal::<Vec<u8>>(vec![]))\nview line with:hue\n\n[view \"card\" with:(label: &'static str, pick: fn(u8, u8) -> bool, held: RwSignal<Vec<u8>>)]\ntext \"x\"\n\n[view \"line\" with:(value: f32)]\ntext \"y\"\n",
    )
    .unwrap();
    let args: Vec<Vec<&str>> = nodes
        .iter()
        .map(|node| match node {
            ViewNode::Placement(placement) => {
                placement.args.iter().map(|(arg, _)| arg.as_str()).collect()
            }
            _ => panic!("a placement"),
        })
        .collect();
    assert_eq!(
        args,
        [
            vec!["\"a, b\"", "move |x, y| x < y", "signal::<Vec<u8>>(vec![])"],
            vec!["hue"]
        ]
    );
}

/// The types written in the header hold every placement, and what one is handed is seen by its body alone.
#[test]
fn a_view_is_handed_its_values_as_typed_locals_of_its_own() {
    let code = crate::transpile_source(
        "[logic]\nlet hue = signal(0.0);\n[view]\ncol\n    view channel with:(\"H\", hue)\n    text \"{label}\"\n\n[view \"channel\" with:(label: &'static str, value: RwSignal<f32>)]\nrow\n    text \"{label} {$value}\"\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    let bare: String = code
        .split("/*")
        .map(|part| part.split_once("*/").map_or(part, |(_, rest)| rest))
        .collect();
    assert!(
        bare.contains("let (label, value): (&'static str, RwSignal<f32>) = (\"H\", hue);"),
        "{code}"
    );
}

#[test]
fn a_placement_hands_a_signal_rather_than_what_it_held() {
    let code = crate::transpile_source(
        "[logic]\nlet hue = signal(0.0);\n[view]\nview channel with:$hue\n\n[view \"channel\" with:(value: f32)]\ntext \"{value}\"\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(code.contains("name it without the `$`, `hue`"), "{code}");
}

#[test]
fn what_cannot_be_placed_is_refused_on_its_line() {
    for (source, said) in [
        ("[view]\nview card\n", "places no view"),
        (
            "[view]\nview card\n\n[view \"card\"]\ncol\n    view card\n",
            "inside itself",
        ),
        (
            "[view]\nview card width:3\n\n[view \"card\"]\ntext \"x\"\n",
            "takes no props, classes or children",
        ),
        (
            "[view]\nview card with:3\n\n[view \"card\"]\ntext \"x\"\n",
            "takes no values",
        ),
        (
            "[view]\nview card\n\n[view \"card\" with:(a: u8, b: u8)]\ntext \"x\"\n",
            "write `view card with:(a, b)`",
        ),
        (
            "[view]\nview card with:(1)\n\n[view \"card\" with:(a: u8, b: u8)]\ntext \"x\"\n",
            "hands 1, and `[view \"card\"]` takes 2",
        ),
        (
            "[view]\nview card with:\"a\"\n\n[view \"card\" with:(a: &'static str)]\ntext \"x\"\n",
            "a text is written in parens",
        ),
        (
            "[view]\ntext \"y\"\n\n[view \"card\"]\ntext \"x\"\n",
            "placed nowhere",
        ),
    ] {
        let error = expanded(source).unwrap_err();
        assert!(error.contains(said), "{source}: {error}");
        assert!(error.starts_with("line "), "{error}");
    }
}
