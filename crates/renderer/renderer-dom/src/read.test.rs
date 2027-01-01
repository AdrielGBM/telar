use super::*;

fn element(tag: &str, attributes: &[(&str, &str)], holds: Vec<Node>) -> Node {
    Node::Element(Element {
        tag: tag.to_string(),
        attributes: attributes
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
        holds,
    })
}

fn text(text: &str) -> Node {
    Node::Text(text.to_string())
}

#[test]
fn elements_are_read_as_deep_as_they_are_written() {
    let page =
        read("<main id=\"a\"><h1>Hi</h1><img alt=\"\"><p>to <b>all</b></p></main><div></div>");
    let paragraph = vec![text("to "), element("b", &[], vec![text("all")])];
    let main = vec![
        element("h1", &[], vec![text("Hi")]),
        element("img", &[("alt", "")], Vec::new()),
        element("p", &[], paragraph),
    ];
    assert_eq!(
        page.holds,
        [
            element("main", &[("id", "a")], main),
            element("div", &[], Vec::new())
        ]
    );
}

#[test]
fn a_shape_that_closes_itself_holds_nothing_that_follows() {
    let page = read("<svg><path d=\"M0 0\"/><rect x=\"1\"/></svg>");
    let shapes = vec![
        element("path", &[("d", "M0 0")], Vec::new()),
        element("rect", &[("x", "1")], Vec::new()),
    ];
    assert_eq!(page.holds, [element("svg", &[], shapes)]);
}

#[test]
fn escaped_text_is_read_as_it_was() {
    let said = "a < b && \"c\" > 'd'\r";
    let mut markup = String::from("<p");
    crate::markup::attribute(&mut markup, "title", said);
    markup.push('>');
    markup.push_str(&crate::markup::escape_html(said));
    markup.push_str("</p>");
    assert_eq!(
        read(&markup).holds,
        [element("p", &[("title", said)], vec![text(said)])]
    );
}

#[test]
fn markup_cut_short_is_read_as_far_as_it_goes() {
    for cut in ["<main><p>Hi", "<main><p", "<main><p title=\"x", "</p>", "<"] {
        read(cut);
    }
}

#[test]
fn a_semicolon_inside_an_address_ends_no_declaration() {
    let style =
        "color:red;background-image:url(\"data:image/svg+xml;utf8,a;b\");width:calc(1px + (2px));";
    let found = declarations(style);
    let properties: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(properties, ["color", "background-image", "width"]);
    assert_eq!(found[1].1, "url(\"data:image/svg+xml;utf8,a;b\")");
}
