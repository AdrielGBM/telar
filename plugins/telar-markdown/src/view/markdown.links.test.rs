use telar::{DrawCommand, Location, Uri};

use super::*;
use crate::document::Link;

/// What the document of `source` says, each text it draws in order.
fn said(source: &str) -> String {
    let shown = Shown::of(source);
    let commands = shown.0.frame_commands();
    let texts = commands.iter().filter_map(|command| match command {
        DrawCommand::Text { text, .. } => Some(text.replace('\u{FFFC}', "")),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("|")
}

#[test]
fn a_link_that_shows_another_host_has_the_one_it_goes_to_written_after_it() {
    for source in [
        "[https://bank.com](https://evil.example/a)",
        "[**bank**.com](https://evil.example/a)",
        "[`bank.com`](https://evil.example/a)",
        "[bank](https://evil.example/a)[.com](https://evil.example/b)",
        "[the *real* bank.com page][1]\n\n[1]: https://evil.example",
        "![bank.com](https://evil.example/p.png)",
        "[![](https://bank.com/p.png)](https://evil.example)",
        "<https://bank.com@evil.example>",
        "https://bank.com@evil.example",
        "| a |\n| --- |\n| [bank.com](https://evil.example) |",
        "> - [bank.com](https://evil.example)",
        "# [bank.com](https://evil.example)",
        "note[^1]\n\n[^1]: [bank.com](https://evil.example)",
    ] {
        assert!(
            said(source).contains("(evil.example)"),
            "{source}: {}",
            said(source)
        );
    }
    for source in [
        "[the guide](https://example.com)",
        "https://example.com/a",
        "www.example.com",
        "someone@example.com",
        "[example.com](https://www.example.com/a)",
    ] {
        assert!(!said(source).contains('('), "{source}: {}", said(source));
    }
}

#[test]
fn a_link_follows_a_scheme_only_where_the_surface_goes_to_it() {
    let source = "[editor](vscode://file/x) [run](javascript:alert(1)) [local](file:///etc/passwd) [d](data:text/html,x) [drive](C:\\x.exe) [spaced](java\tscript:x) <vbscript:x>\n";
    assert!(Shown::of(source).links().is_empty());
    assert!(!said("[editor](vscode://file/x)").contains('('));
    let props = MarkdownProps::props().source(source.to_owned()).build();
    let opened = telar::UriSchemes::default().allowing("vscode").unwrap();
    let shown = Shown::on(opened, props);
    let links = shown.links();
    assert_eq!(links.keys().collect::<Vec<_>>(), ["editor"]);
}

#[test]
fn the_application_says_first_where_an_address_goes() {
    let source = "[near](docs/setup.md) [page](app:settings) [gone](old.md) [out](https://example.com) ![A map](img/map.png) [bank.com](bad.md) [never](worse.md)\n";
    let resolve = |link: Link| match &*link.address {
        "docs/setup.md" => Destination::external("https://example.com/docs/setup.md").ok(),
        "app:settings" => Some(Destination::Route(Location::root().segment("settings"))),
        "img/map.png" => Destination::external("https://example.com/img/map.png").ok(),
        "bad.md" => Destination::external("https://evil.example").ok(),
        "worse.md" => Uri::parse("vscode://x").ok().map(Destination::External),
        _ => None,
    };
    let shown = Shown::new(
        MarkdownProps::props()
            .source(source.to_owned())
            .resolve(resolve)
            .build(),
    );
    let links = shown.links();
    let mut names: Vec<&String> = links.keys().collect();
    names.sort();
    assert_eq!(names, ["A map", "bank.com", "near", "out", "page"]);
    assert_eq!(
        links["page"],
        Some(Destination::Route(Location::root().segment("settings")))
    );
    let heard = shown.heard();
    assert!(heard.iter().any(|node| node.name == "(evil.example)"));
}

#[test]
fn a_text_full_of_links_that_show_other_hosts_is_drawn() {
    let link = "[a.example](https://b.example) ";
    let long = format!("[{}](https://b.example)", "a.example ".repeat(20_000));
    assert_eq!(said(&link.repeat(500)).matches("(b.example)").count(), 500);
    assert_eq!(said(&long).matches("(b.example)").count(), 1);
}

#[test]
fn raw_html_is_read_as_its_letters() {
    for source in [
        "<script>alert(1)</script>",
        "Then <img src=x onerror=alert(1)> and <a href=\"https://evil.example\">bank</a>",
        "<iframe src=\"https://evil.example\"></iframe>",
        "<style>body{display:none}</style>",
    ] {
        let shown = Shown::of(source);
        let heard: String = shown.heard().into_iter().map(|node| node.name).collect();
        for part in ["<", ">"] {
            assert_eq!(
                heard.matches(part).count(),
                source.matches(part).count(),
                "{heard}"
            );
        }
    }
}

#[test]
fn a_picture_is_a_link_to_it_and_nothing_draws_it() {
    let shown =
        Shown::of("![A poster](https://example.com/p.png) ![](https://example.com/q.png)\n");
    let links = shown.links();
    assert!(links.contains_key("A poster") && links.contains_key("https://example.com/q.png"));
    let commands = shown.0.frame_commands();
    let draws_picture = commands
        .iter()
        .any(|command| matches!(command, DrawCommand::Image { .. }));
    assert!(!draws_picture);
}
