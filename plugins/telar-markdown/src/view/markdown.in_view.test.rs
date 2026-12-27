use telar::{LayoutScrollArea, LayoutStyle, NamedKey, box_item};

use super::*;

const SECTIONS: usize = 40;

/// Forty sections of every block there is, each under a title of its own, the first with a link to the last.
fn long_text() -> String {
    let section = |part: usize| {
        format!(
            "## Part {part}\n\nIn part {part}, *some* `code` and [a site](https://example.com).\n\n- [x] Done\n- Two\n  1. Deep\n\n> [!TIP]\n> Try **it**\n\n```rust\nlet a = {part};\nlet b = 2;\n```\n\n| Name | Size |\n| --- | ---: |\n| Logo | {part} |\n\n---\n\n![A poster](https://example.com/p.png)\n\n"
        )
    };
    let sections: String = (1..=SECTIONS).map(section).collect();
    format!(
        "To the [end](#part-{SECTIONS}), late.[^why]\n\n3. **Three**\n4. - Deep\n\n   مرحبا\n\n> ![](https://example.com/q.png)\n\n{sections}[^why]: The keys.\n"
    )
}

/// The long text in a scroll 400 px tall, building only what shows in it where it `is_virtualized`.
fn scrolled(is_virtualized: bool) -> Shown {
    let props = MarkdownProps::props()
        .source(long_text())
        .anchors(true)
        .virtualized(is_virtualized)
        .build();
    Shown::built(Size::new(600.0, 400.0), UriSchemes::default(), move || {
        let style = LayoutStyle::new().width(600.0).height(400.0);
        let scroll = LayoutScrollArea::new_with(style, move |_| markdown(props))?;
        Ok(box_item(scroll))
    })
}

fn titles(shown: &Shown) -> Vec<String> {
    let titles = shown.all(Role::Heading(HeadingLevel::Three));
    titles.into_iter().map(|title| title.name).collect()
}

#[test]
fn a_long_text_builds_only_the_blocks_its_scroll_shows() {
    assert_eq!(titles(&scrolled(false)).len(), SECTIONS);
    let built = titles(&scrolled(true));
    assert_eq!(built[0], "Part 1");
    assert!(built.len() < 6, "{built:?}");
}

#[test]
fn a_block_that_is_not_built_is_copied_as_one_that_is() {
    let copied = |is_virtualized| {
        let shown = scrolled(is_virtualized);
        let first = shown
            .heard()
            .into_iter()
            .find(|node| node.role == Role::Label);
        shown.click(&first.expect("words"));
        shown.press_with_primary('a');
        shown.copied_content()
    };
    let (whole, virtualized) = (copied(false), copied(true));
    let text = &whole.text;
    assert!(
        text.contains("let a = 40;") && text.contains("Logo\t40"),
        "{text}"
    );
    assert!(whole.formatted.is_some());
    assert_eq!(virtualized, whole);
}

#[test]
fn a_link_reaches_a_title_and_a_note_goes_back_to_its_words_where_neither_is_built() {
    telar::backend::receive_location_history(vec![telar::Location::root()]);
    let shown = scrolled(true);
    for key in [NamedKey::Tab, NamedKey::Enter] {
        let held = telar::ModifiersState::default();
        shown.send(&telar::testing::key_with(Key::Named(key), held));
    }
    let built = titles(&shown);
    assert_eq!(built.last().map(String::as_str), Some("Part 40"));
    assert!(!built.contains(&"Part 20".to_owned()));
    let back = shown.links()["Back to the text"]
        .clone()
        .expect("the way back");
    telar::follow_link(&back);
    shown.settle();
    let built = titles(&shown);
    assert!(built[0] == "Part 1" && built.len() < 6, "{built:?}");
}

#[test]
fn a_text_no_scroll_is_around_is_built_whole() {
    let props = MarkdownProps::props().source(long_text()).virtualized(true);
    assert_eq!(titles(&Shown::new(props.build())).len(), SECTIONS);
}
