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
fn what_cannot_be_placed_is_refused_on_its_line() {
    for (source, said) in [
        ("[view]\nview card\n", "places no view"),
        (
            "[view]\nview card\n\n[view \"card\"]\ncol\n    view card\n",
            "inside itself",
        ),
        (
            "[view]\nview card width:3\n\n[view \"card\"]\ntext \"x\"\n",
            "by its name alone",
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
