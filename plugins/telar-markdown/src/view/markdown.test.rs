use std::cell::RefCell;
use std::collections::HashMap;

use telar::testing::{center, counted_press, moved, press, release};
use telar::{
    AccessNode, Destination, Direction, DrawCommand, Event, HeadingLevel, Key, LayoutError,
    LayoutItem, PressCount, Role, RwSignal, Size, SurfaceCanvas, SurfaceEnv, UriSchemes, signal,
};
use telar_components::{Grammar, Grammars};

use crate::document::TaskMarker;
use crate::{MarkdownProps, markdown};

const REPLY: &str = "# Plan\n\nFirst *this*, then [that](https://example.com/a) and `code`.[^1]\n\n1. One\n2. Two\n   - Deep\n3. Three\n\n- [x] Done\n- [ ] Open\n\n> Said\n\n> [!TIP]\n> Try it\n\n```rust\nlet a = 1;\n```\n\n| Name | Size |\n| --- | ---: |\n| Logo | 12 |\n| Poster | 40 |\n\n---\n\n![A poster](https://example.com/p.png)\n\nThe end.\n\n[^1]: A note.\n";

/// A clipboard for each thread, since tests share the process.
struct ThreadClipboard;

thread_local! {
    static HELD: RefCell<Option<telar::ClipboardContent>> = const { RefCell::new(None) };
}

impl telar::Clipboard for ThreadClipboard {
    fn text(&self) -> Option<String> {
        HELD.with_borrow(|held| Some(held.as_ref()?.text.clone()))
    }

    fn reads_on_demand(&self) -> bool {
        true
    }

    fn put(&self, content: &telar::ClipboardContent) {
        HELD.set(Some(content.clone()));
    }
}

/// A text on a surface of its own, worked as a window works it.
struct Shown(SurfaceCanvas);

impl Shown {
    fn new(props: MarkdownProps) -> Self {
        Self::on(UriSchemes::default(), props)
    }

    /// A text on a surface whose links go to `uri_schemes`.
    fn on(uri_schemes: UriSchemes, props: MarkdownProps) -> Self {
        Self::built(Size::new(600.0, 4_000.0), uri_schemes, || markdown(props))
    }

    /// What `build` returns, filling a surface of `size`.
    fn built(
        size: Size,
        uri_schemes: UriSchemes,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Self {
        telar::testing::install_test_face();
        telar::reset_layout_runtime();
        telar::set_clipboard(std::sync::Arc::new(ThreadClipboard));
        telar::set_locale(telar::locale_tag!("en"));
        let env = SurfaceEnv {
            uri_schemes,
            ..SurfaceEnv::default()
        };
        let shown = Self(SurfaceCanvas::new_in(size, &env, build).unwrap());
        shown.0.resize(size);
        shown.settle();
        shown
    }

    fn of(source: &str) -> Self {
        Self::new(MarkdownProps::props().source(source.to_owned()).build())
    }

    /// A text that arrives, whole once nothing is left to write.
    fn arriving(written: RwSignal<String>, arriving: RwSignal<bool>) -> Self {
        Self::new(
            MarkdownProps::props()
                .source(written.read_only())
                .streaming(arriving.read_only())
                .build(),
        )
    }

    fn settle(&self) {
        for _ in 0..4 {
            self.0.relayout_if_dirty();
        }
    }

    fn heard(&self) -> Vec<AccessNode> {
        self.0.access_snapshot()
    }

    fn all(&self, role: Role) -> Vec<AccessNode> {
        let mut heard = self.heard();
        heard.retain(|node| node.role == role);
        heard
    }

    fn node(&self, role: Role, name: &str) -> AccessNode {
        let heard = self.heard();
        heard
            .iter()
            .find(|node| node.role == role && node.name == name)
            .cloned()
            .unwrap_or_else(|| {
                let heard: Vec<_> = heard.iter().map(|node| (&node.role, &node.name)).collect();
                panic!("no {role:?} {name:?} in {heard:#?}")
            })
    }

    /// Where the links heard go, by the words they are heard as.
    fn links(&self) -> HashMap<String, Option<Destination>> {
        let links = self.heard().into_iter().filter_map(|node| match node.role {
            Role::Link(link) => Some((node.name, link.destination.clone())),
            _ => None,
        });
        links.collect()
    }

    fn send(&self, event: &Event) {
        telar::backend::observe_pointer(event);
        self.0.dispatch_own(event);
        self.settle();
    }

    fn click(&self, node: &AccessNode) {
        let (x, y) = center(node.rect);
        for event in [moved(x, y), press(x, y), release(x, y)] {
            self.send(&event);
        }
    }

    fn press_with_primary(&self, letter: char) {
        let held = telar::ModifiersState::parse("Mod", telar::keyboard_convention()).unwrap();
        self.send(&telar::testing::key_with(Key::Char(letter), held));
    }

    fn copied(&self) -> String {
        self.copied_content().text
    }

    fn copied_content(&self) -> telar::ClipboardContent {
        self.press_with_primary('c');
        HELD.take().unwrap_or_default()
    }
}

#[test]
fn a_reader_hears_each_block_as_what_it_is() {
    let shown = Shown::of(REPLY);
    shown.node(Role::Heading(HeadingLevel::Two), "Plan");
    shown.node(Role::NamedGroup, "Quote");
    shown.node(Role::NamedGroup, "Tip");
    shown.node(Role::Section, "rust code");
    shown.node(Role::Table, "Table");
    shown.node(Role::ColumnHeader, "Size");
    assert_eq!(
        shown.all(Role::Separator).len(),
        2,
        "its own, and the one over the notes"
    );
    let done = shown.node(Role::CheckBox, "Done");
    assert_eq!(
        (done.toggled, done.enabled),
        (Some(telar::Toggled::On), false)
    );
    let heard: Vec<String> = shown.heard().into_iter().map(|node| node.name).collect();
    assert!(
        !heard
            .iter()
            .any(|name| name == "1." || name.contains('\u{2022}')),
        "{heard:?}"
    );
}

#[test]
fn an_item_is_heard_at_its_place_and_its_depth() {
    let shown = Shown::of("1. One\n2. Two\n   - Deep\n3. Three\n");
    let places: Vec<(u32, u32, u32)> = shown
        .all(Role::ListItem)
        .into_iter()
        .filter_map(|node| node.position)
        .map(|at| (at.level.get(), at.position.get(), at.size.unwrap().get()))
        .collect();
    assert_eq!(places, [(1, 1, 3), (1, 2, 3), (2, 1, 1), (1, 3, 3)]);
}

#[test]
fn a_title_is_as_deep_as_the_level_the_text_starts_at_and_never_past_the_last() {
    let source = "# One\n\n### Three\n\n###### Six\n";
    let props = MarkdownProps::props()
        .source(source.to_owned())
        .heading_level(HeadingLevel::Three);
    let shown = Shown::new(props.build());
    shown.node(Role::Heading(HeadingLevel::Three), "One");
    shown.node(Role::Heading(HeadingLevel::Five), "Three");
    shown.node(Role::Heading(HeadingLevel::Six), "Six");
}

#[test]
fn a_link_goes_where_it_says_and_what_no_application_may_open_is_words() {
    let shown = Shown::of(
        "[out](https://example.com/a) [**in** two](mailto:a@example.com) [no](javascript:alert) [near](other.md) ![A poster](https://example.com/p.png)\n",
    );
    let links = shown.links();
    for (name, address) in [
        ("out", "https://example.com/a"),
        ("in two", "mailto:a@example.com"),
        ("A poster", "https://example.com/p.png"),
    ] {
        assert_eq!(links[name], Destination::external(address).ok(), "{name}");
    }
    assert_eq!(links.len(), 3, "{links:?}");
}

#[test]
fn a_footnote_is_a_link_to_its_note_and_the_note_one_back() {
    let shown = Shown::of("Late[^k] and again[^k]\n\n[^k]: The *keys*.\n\n[^idle]: Idle.\n");
    let links = shown.links();
    let to = |name: &str| match &links[name] {
        Some(Destination::PageAnchor(name)) => name.to_string(),
        other => panic!("{name}: {other:?}"),
    };
    assert_ne!(to("Footnote 1"), to("Back to the text"));
    assert_eq!(links.len(), 2, "{links:?}");
    assert_eq!(shown.all(Role::ListItem).len(), 2);
}

#[test]
fn a_title_is_a_place_a_link_of_the_text_reaches_where_it_is_asked_for() {
    let source = "[Setup](#setup) and [nowhere](#gone)\n\n## Setup\n";
    assert!(Shown::of(source).links().is_empty());
    let props = MarkdownProps::props()
        .source(source.to_owned())
        .anchors(true);
    let links = Shown::new(props.build()).links();
    assert_eq!(links["Setup"], Some(Destination::page_anchor("setup")));
    assert_eq!(links.len(), 1, "{links:?}");
}

#[test]
fn a_box_pressed_hands_its_marker_and_shows_what_the_text_then_says() {
    let source = signal(String::from("- [x] Done\n- [ ] Open\n"));
    let refused = signal(true);
    let shown = Shown::new(
        MarkdownProps::props()
            .source(source.read_only())
            .on_task(move |task: TaskMarker| {
                if !refused.get() {
                    let now = if task.checked { "[ ]" } else { "[x]" };
                    source.update(|source| source.replace_range(task.source, now));
                }
            })
            .build(),
    );
    let ticked = || {
        shown
            .all(Role::CheckBox)
            .into_iter()
            .map(|node| node.toggled == Some(telar::Toggled::On))
            .collect::<Vec<_>>()
    };
    shown.click(&shown.node(Role::CheckBox, "Open"));
    assert_eq!(ticked(), [true, false], "the text still says so");
    refused.set(false);
    shown.click(&shown.node(Role::CheckBox, "Open"));
    shown.click(&shown.node(Role::CheckBox, "Done"));
    assert_eq!(ticked(), [false, true]);
    assert_eq!(source.peek(), "- [ ] Done\n- [x] Open\n");
}

/// The text of the lines drawn, in order.
fn drawn(source: &str, amend: impl FnOnce(MarkdownProps) -> MarkdownProps) -> Vec<String> {
    let props = MarkdownProps::props().source(source.to_owned()).build();
    let shown = Shown::new(amend(props));
    let commands = shown.0.frame_commands();
    let texts = commands.iter().filter_map(|command| match command {
        DrawCommand::Text { text, .. } => Some(text.to_string()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn code_shows_the_numbers_of_its_lines_only_where_it_is_asked_to() {
    let source = "```\nfirst\nsecond\n```\n";
    let is_number = |text: &String| text.trim().parse::<u32>().is_ok();
    assert!(!drawn(source, |props| props).iter().any(is_number));
    let numbered = drawn(source, |props| MarkdownProps {
        line_numbers: true,
        ..props
    });
    assert!(numbered.contains(&"2".to_owned()), "{numbered:?}");
}

#[test]
fn an_output_is_drawn_as_a_terminal_does_where_that_language_is_handed_in() {
    let source = "```ansi\n\u{1b}[31mfailed\u{1b}[0m\n```\n";
    let handed = drawn(source, |props| MarkdownProps {
        languages: Grammars::default().with(Grammar::terminal()),
        ..props
    });
    assert!(handed.contains(&"failed".to_owned()), "{handed:?}");
    assert!(!drawn(source, |props| props).contains(&"failed".to_owned()));
}

#[test]
fn a_text_that_arrives_keeps_what_it_drew_and_ends_as_one_read_whole() {
    let (written, arriving) = (signal(String::new()), signal(true));
    let shown = Shown::arriving(written, arriving);
    let mut settled: HashMap<String, telar::AccessId> = HashMap::new();
    for (at, letter) in REPLY.char_indices() {
        written.set(REPLY[..at + letter.len_utf8()].to_owned());
        shown.settle();
        let heard = shown.heard();
        for (name, id) in &settled {
            let kept = heard
                .iter()
                .any(|node| node.id == Some(*id) && node.name == *name);
            assert!(kept, "{name:?} was built again at {:?}", &REPLY[..at]);
        }
        let done = ["Plan", "One", "Done", "Said"];
        for node in heard.iter().filter(|node| done.contains(&&*node.name)) {
            if let Some(id) = node.id {
                settled.entry(node.name.clone()).or_insert(id);
            }
        }
    }
    arriving.set(false);
    shown.settle();
    let say = |shown: &Shown| -> Vec<(Role, String)> {
        let heard = shown.heard().into_iter();
        heard
            .filter(|node| !matches!(node.role, Role::Link(_)))
            .map(|node| (node.role, node.name))
            .collect()
    };
    assert!(!settled.is_empty());
    let drawn = say(&shown);
    drop(shown);
    assert_eq!(drawn, say(&Shown::of(REPLY)));
}

#[test]
fn what_is_selected_while_a_text_arrives_is_still_selected_once_it_is_whole() {
    let (written, arriving) = (signal(String::from("One two three")), signal(true));
    let shown = Shown::arriving(written, arriving);
    let words = shown
        .heard()
        .into_iter()
        .find(|node| node.name == "One two three")
        .expect("the paragraph is drawn");
    let (x, y) = (words.rect.x + 2.0, words.rect.y + words.rect.height / 2.0);
    shown.send(&moved(x, y));
    for count in [PressCount::ONE, PressCount::TWO] {
        shown.send(&counted_press(x, y, count));
        shown.send(&release(x, y));
    }
    let selected = shown.copied();
    assert_eq!(selected, "One");
    for (at, letter) in REPLY.char_indices() {
        written.set(format!(
            "One two three\n\n{}",
            &REPLY[..at + letter.len_utf8()]
        ));
        shown.settle();
    }
    arriving.set(false);
    shown.settle();
    assert_eq!(shown.copied(), selected);
}

#[test]
fn all_of_a_text_selected_copies_its_words_without_its_marks_the_marks_of_its_lists_or_the_names_of_its_languages()
 {
    let shown =
        Shown::of("# Plan\n\n1. One **more**[^1]\n2. Two\n\n```sh\nls\n```\n\n[^1]: A note.\n");
    let title = shown.node(Role::Heading(HeadingLevel::Two), "Plan");
    shown.click(&title);
    shown.press_with_primary('a');
    assert_eq!(shown.copied(), "Plan\nOne more\nTwo\nls\nA note.");
}

#[test]
fn each_block_reads_in_the_direction_of_its_own_words() {
    let shown = Shown::of("`cd` خطة الإصدار\n\nIn English\n\n- قائمة\n\n42\n");
    let direction = |name: &str| {
        let heard = shown.heard();
        heard
            .iter()
            .find(|node| node.name.contains(name))
            .unwrap_or_else(|| panic!("{name}"))
            .direction
    };
    assert_eq!(direction("خطة"), Some(Direction::Rtl));
    assert_eq!(direction("قائمة"), Some(Direction::Rtl));
    assert_ne!(direction("In English"), Some(Direction::Rtl));
    assert_ne!(direction("42"), Some(Direction::Rtl));
}

#[test]
fn a_text_of_any_nesting_is_drawn() {
    let quotes = format!("{}deep\n", "> ".repeat(200));
    let lists: String = (0..80)
        .map(|depth| format!("{}- {depth}\n", "  ".repeat(depth)))
        .collect();
    for source in [quotes, lists] {
        assert!(!Shown::of(&source).heard().is_empty());
    }
}

#[path = "markdown.links.test.rs"]
mod links;

#[path = "markdown.handed.test.rs"]
mod handed;

#[path = "markdown.telling.test.rs"]
mod telling;

#[path = "markdown.in_view.test.rs"]
mod in_view;

#[path = "markdown.pictures.test.rs"]
mod pictures;

#[path = "markdown.streamed.test.rs"]
mod streamed;

#[test]
fn all_of_a_text_selected_is_copied_as_what_its_marks_say() {
    let source = "# Plan **now**\n\nSome *new* ~~old~~ `a < b` [site](https://example.com).\n\n3. One\n4. Two\n\n   - Inner\n\n> [!TIP]\n> Try it\n\n```sh\nls\n\npwd\n```\n\n| Name | Size |\n| --- | ---: |\n| **Logo** | |\n\nمرحبا\n";
    let shown = Shown::of(source);
    let title = shown.node(Role::Heading(HeadingLevel::Two), "Plan now");
    shown.click(&title);
    shown.press_with_primary('a');
    let formatted = shown
        .copied_content()
        .formatted
        .expect("words are selected");
    let expected = [
        "<h2>Plan now</h2>",
        "<p>Some <em>new</em> <s>old</s> <code>a &lt; b</code> <a href=\"https://example.com\">site</a>.</p>",
        "<ol start=\"3\"><li>One</li><li><p>Two</p><ul><li>Inner</li></ul></li></ol>",
        "<blockquote><p>Try it</p></blockquote>",
        "<pre><code>ls\n\npwd</code></pre>",
        "<table><tr><th>Name</th><th>Size</th></tr><tr><td><strong>Logo</strong></td><td></td></tr></table>",
        "<p dir=\"rtl\">مرحبا</p>",
    ];
    assert_eq!(formatted.html(), expected.concat());
}
