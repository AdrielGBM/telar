use telar::{
    Children, Color, Handler, LayoutStyle, Memo, Reactive, Template, Text, TextStyle, box_item,
};
use telar_components::{ButtonProps, HoverCardProps, button, hover_card};

use super::*;
use crate::document::Link;
use crate::handed::{Citation, CodeBlock};

/// A piece saying `words` of what it is handed.
fn saying<T: Clone + PartialEq + 'static>(
    words: impl Fn(&T) -> String + Copy + 'static,
) -> Template<Memo<T>> {
    Template::one(move |handed: Memo<T>| {
        let text = Text::new(
            move || handed.with(words),
            LayoutStyle::new(),
            || TextStyle::new(16.0, Color::BLACK),
        )?;
        Ok(box_item(text))
    })
}

fn cited(source: &str, amend: impl FnOnce(MarkdownProps) -> MarkdownProps) -> Shown {
    let props = MarkdownProps::props()
        .source(source.to_owned())
        .citation(saying(|cited: &Citation| {
            let site = cited.site.as_deref().unwrap_or("here");
            format!("<{} {} {site}>", cited.number, cited.words)
        }));
    Shown::new(amend(props.build()))
}

#[test]
fn a_link_that_leaves_is_drawn_as_the_citation_the_application_makes_of_it() {
    let source = "Late [**A** report](https://a.example/r)[again](https://b.example), [no](javascript:x) and [A](https://a.example/r).[^1]\n\n[^1]: See [c](https://c.example).\n";
    let shown = cited(source, |props| props);
    let heard = shown.heard();
    for said in [
        "<1 A report a.example>",
        "<2 again b.example>",
        "<1 A a.example>",
        "<3 c c.example>",
    ] {
        assert!(
            heard.iter().any(|node| node.name == said),
            "{said}: {heard:#?}"
        );
    }
    let links = shown.links();
    assert_eq!(links.len(), 2, "the note's and the one back: {links:?}");
}

#[test]
fn a_citation_is_copied_as_the_words_of_its_link() {
    let shown = cited(
        "Opened in 1931 [the archive](https://a.example).\n",
        |props| props,
    );
    shown.click(&shown.heard()[0]);
    shown.press_with_primary('a');
    let copied = shown.copied_content();
    assert_eq!(copied.text, "Opened in 1931 the archive.");
    let formatted = copied.formatted.expect("a selection says what it is");
    assert_eq!(
        formatted.html(),
        "<p>Opened in 1931 <a href=\"https://a.example\">the archive</a>.</p>"
    );
}

#[test]
fn the_application_says_which_links_are_citations_a_footnote_s_reference_among_them() {
    let source = "[one](https://a.example) [two](https://b.example)[^k]\n\n[^k]: Said.\n";
    let shown = cited(source, |props| MarkdownProps {
        is_citation: Some(Handler::from(|link: Link| {
            matches!(&*link.address, "https://b.example" | "^k")
        })),
        ..props
    });
    let links = shown.links();
    assert!(links.contains_key("one") && !links.contains_key("two"));
    let heard = shown.heard();
    for said in ["<1 two b.example>", "<1 k here>"] {
        assert!(
            heard.iter().any(|node| node.name == said),
            "{said}: {heard:#?}"
        );
    }
    assert!(links.contains_key("Back to the text"));
}

#[test]
fn a_card_open_over_a_citation_stays_as_the_next_one_arrives() {
    telar::testing::install_test_face();
    telar::reset_layout_runtime();
    telar::focus::clear();
    telar::testing::reset_keyboard();
    telar::set_locale(telar::locale_tag!("en"));
    let first = "It opened in 1931 [A](https://a.example),";
    let (written, arriving) = (signal(first.to_owned()), signal(true));
    let card = Template::one(|cited: Memo<Citation>| {
        let site = move || cited.with(|cited| cited.site.as_deref().unwrap_or("").to_owned());
        let trigger =
            Children::one(move || button(ButtonProps::props().label(Reactive::of(site)).build()));
        let body = Children::one(move || {
            let words = Text::new(
                move || cited.with(|cited| format!("From {}", cited.words)),
                LayoutStyle::new(),
                || TextStyle::new(16.0, Color::BLACK),
            )?;
            Ok(box_item(words))
        });
        let props = HoverCardProps::props().label(Reactive::of(site));
        hover_card(props.trigger(trigger).children(body).build())
    });
    let props = MarkdownProps::props()
        .source(written.read_only())
        .streaming(arriving.read_only())
        .citation(card);
    let mut tree = telar::testing::mount(move || markdown(props.build()).unwrap(), 800, 600);
    let heard = |tree: &telar::testing::Scoped<telar::ComponentList>| {
        telar::testing::settle_motion();
        for _ in 0..3 {
            telar::relayout_if_dirty();
            let _ = tree.commands();
        }
        telar::inspect::snapshot(&tree.commands())
    };
    let trigger = heard(&tree)
        .into_iter()
        .find(|node| node.role == Role::Button)
        .expect("the citation's button");
    let (x, y) = center(trigger.rect);
    telar::testing::route(&mut tree, &moved(x, y));
    telar::testing::advance_time(std::time::Duration::from_secs(2));
    let says = |heard: &[AccessNode], words: &str| heard.iter().any(|node| node.name == words);
    assert!(says(&heard(&tree), "From A"), "the card opened");
    for more in [
        "",
        " and",
        " and [B](https://b.",
        " and [B](https://b.example)",
        " and [B](https://b.example).",
    ] {
        written.set(format!("{first}{more}"));
        assert!(says(&heard(&tree), "From A"), "the card closed at {more:?}");
    }
    arriving.set(false);
    let whole = heard(&tree);
    assert!(
        says(&whole, "From A") && says(&whole, "b.example"),
        "{whole:#?}"
    );
}

#[test]
fn a_block_of_code_the_application_draws_follows_its_code_as_it_grows() {
    let (written, arriving) = (signal(String::from("```cha")), signal(true));
    let built = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = std::rc::Rc::clone(&built);
    let drawn =
        saying(|block: &CodeBlock| format!("<{} {:?} {}>", block.info, block.code, block.closed));
    let shown = Shown::new(
        MarkdownProps::props()
            .source(written.read_only())
            .streaming(arriving.read_only())
            .code_block(Template::new(move |block| {
                counted.set(counted.get() + 1);
                drawn.build(block)
            }))
            .is_own_code_block(|info: std::sync::Arc<str>| info.starts_with("chart"))
            .build(),
    );
    let says = |words: &str| shown.heard().iter().any(|node| node.name == words);
    for (more, words) in [
        ("rt wide\n", "<chart wide \"\" false>"),
        ("a, 1\n", "<chart wide \"a, 1\" false>"),
        ("b, 2\n", "<chart wide \"a, 1\\nb, 2\" false>"),
    ] {
        written.update(|written| written.push_str(more));
        shown.settle();
        assert!(says(words), "{words}: {:#?}", shown.heard());
    }
    written.update(|written| written.push_str("```\n\n```sh\nls\n```\n"));
    arriving.set(false);
    shown.settle();
    assert!(says("<chart wide \"a, 1\\nb, 2\" true>"));
    assert_eq!(built.get(), 1, "one piece followed all of it");
    shown.node(Role::Section, "sh code");
}

#[test]
fn a_control_of_the_application_stands_beside_the_copy_button_of_code() {
    let ran = signal(String::new());
    let action = Template::one(move |block: Memo<CodeBlock>| {
        let run = move |_| ran.set(block.with(|block| block.code.to_string()));
        button(ButtonProps::props().label("Run").on_press(run).build())
    });
    let source = "```sh\nls\n```\n".to_owned();
    let shown = Shown::new(
        MarkdownProps::props()
            .source(source)
            .code_action(action)
            .build(),
    );
    shown.node(Role::Button, "Copy");
    shown.click(&shown.node(Role::Button, "Run"));
    assert_eq!(ran.peek(), "ls");
}
