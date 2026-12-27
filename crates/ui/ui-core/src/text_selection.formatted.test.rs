use layout_core::{LayoutStyle, NodeId};
use platform_core::{Destination, Uri};
use renderer_core::{Color, Declared, FontFamily, FontStyle, HeadingLevel, Role, TextStyle};
use services_core::{ClipboardContent, FormattedElement, FormattedText};

use super::rows_tests::{Log, line};
use super::tests::{Page, block, cells, column, end_of, fresh, paragraph, start_of};
use super::{CopiedAs, Selectable};
use crate::annotation::Accessible;
use crate::container::Container;
use crate::layout_item::{LayoutItem, box_item};
use crate::text::Text;
use crate::text_runs::TextRun;

type Drawn = Box<dyn LayoutItem>;

/// All of a block that holds `children`, as it is copied, beside `plain`.
fn copied_whole(children: Vec<Drawn>, plain: &str) -> String {
    let (first, first_node) = paragraph("First");
    let mut held = vec![first];
    held.extend(children);
    let mut page = Page::new(block(held));
    page.click(start_of(first_node));
    page.chord('a');
    let html = page.formatted(&format!("First\n{plain}"));
    html.strip_prefix("<p>First</p>")
        .expect("what is before it is a paragraph")
        .to_owned()
}

fn said(content: &'static str) -> Drawn {
    paragraph(content).0
}

fn boxed(role: Role, children: Vec<Drawn>) -> Drawn {
    box_item(column(children).role(role))
}

fn runs(runs: Vec<TextRun>) -> (Drawn, NodeId) {
    let text = Text::runs(runs, LayoutStyle::new(), |style| style).unwrap();
    let node = text.layout_node();
    (box_item(text), node)
}

fn run(content: &'static str, over: Declared) -> TextRun {
    TextRun::new(move || content.to_string()).declaring(move || over.clone())
}

fn plain(content: &'static str) -> TextRun {
    run(content, Declared::default())
}

fn strong() -> Declared {
    Declared::default().with_font_weight(700)
}

fn outside(address: &str) -> Destination {
    Destination::External(Uri::parse(address).unwrap())
}

#[test]
fn paragraphs_are_copied_as_paragraphs_and_what_reads_as_markup_as_words() {
    fresh();
    let html = copied_whole(
        vec![said("a < b && b > c"), said("two\nlines  apart")],
        "a < b && b > c\ntwo\nlines  apart",
    );
    assert_eq!(
        html,
        "<p>a &lt; b &amp;&amp; b &gt; c</p><p>two<br>lines &nbsp;apart</p>"
    );
}

#[test]
fn part_of_a_paragraph_is_copied_as_words_among_others_with_what_they_are() {
    fresh();
    let (words, node) = runs(vec![run("Bold words", strong()), plain(" and more")]);
    let mut page = Page::new(block(vec![words]));

    page.click(start_of(node));
    for _ in 0..4 {
        page.shifted(platform_core::NamedKey::ArrowRight);
    }
    assert_eq!(page.formatted("Bold"), "<strong>Bold</strong>");

    page.click(end_of(node));
    for _ in 0.."words and more".len() {
        page.shifted(platform_core::NamedKey::ArrowLeft);
    }
    assert_eq!(
        page.formatted("words and more"),
        "<strong>words</strong> and more"
    );
}

#[test]
fn words_are_copied_with_what_they_mean_and_not_with_how_they_are_drawn() {
    fresh();
    let marked = [
        plain("say "),
        run(
            "this",
            Declared::default().with_font_style(FontStyle::Italic),
        ),
        plain(" "),
        run("not", Declared::default().with_strikethrough(true)),
        plain(" "),
        run("run()", strong().with_font_family(FontFamily::Monospace)),
        plain(" "),
        run(
            "red",
            Declared::default()
                .with_color(Color::rgb(1.0, 0.0, 0.0))
                .with_underline(true),
        ),
    ];
    assert_eq!(
        copied_whole(vec![runs(marked.into()).0], "say this not run() red"),
        "<p>say <em>this</em> <s>not</s> <code><strong>run()</strong></code> red</p>"
    );
}

#[test]
fn a_link_is_copied_with_the_address_that_reaches_it_from_anywhere() {
    fresh();
    let linked = vec![
        plain("see "),
        run("the ", Declared::default()).to(|| outside("https://example.com/?a=1&b=2")),
        run("guide", strong()).to(|| outside("https://example.com/?a=1&b=2")),
        plain(", "),
        plain("home").to(|| Destination::page_anchor("home")),
        plain(" or "),
        plain("this").to(|| outside("unheard-of:there")),
    ];
    assert_eq!(
        copied_whole(vec![runs(linked).0], "see the guide, home or this"),
        "<p>see <a href=\"https://example.com/?a=1&amp;b=2\">the <strong>guide</strong></a>, home or this</p>",
        "a place in an app with no address of its own and a scheme nothing opens are words"
    );
}

#[test]
fn a_heading_is_copied_as_one_of_its_level_and_not_as_strong_words() {
    fresh();
    let title = Text::new(
        || "Title".to_string(),
        LayoutStyle::new(),
        || TextStyle::new(24.0, Color::BLACK).with_font_weight(700),
    )
    .unwrap()
    .a11y_role(Role::Heading(HeadingLevel::Two));
    assert_eq!(
        copied_whole(vec![box_item(title)], "Title"),
        "<h2>Title</h2>"
    );
}

fn item(children: Vec<Drawn>) -> Drawn {
    boxed(Role::ListItem, children)
}

#[test]
fn a_list_is_copied_with_its_items_and_the_lists_in_them() {
    fresh();
    let inner = boxed(Role::List, vec![item(vec![said("inner")])]);
    let list = boxed(
        Role::List,
        vec![
            item(vec![said("one")]),
            item(vec![said("two"), inner]),
            item(vec![said("three"), said("more")]),
        ],
    );
    assert_eq!(
        copied_whole(vec![list], "one\ntwo\ninner\nthree\nmore"),
        "<ul><li>one</li><li><p>two</p><ul><li>inner</li></ul></li><li><p>three</p><p>more</p></li></ul>"
    );
}

#[test]
fn a_numbered_list_goes_on_from_the_number_of_the_first_item_taken() {
    fresh();
    let nodes: Vec<(Drawn, NodeId)> = ["one", "two", "three"].map(paragraph).into();
    let (first, last) = (nodes[1].1, nodes[2].1);
    let items = nodes.into_iter().map(|(words, _)| item(vec![words]));
    let list = column(items.collect())
        .role(Role::List)
        .copied_as(|| CopiedAs::NumberedList { first: 4 });
    let mut page = Page::new(block(vec![box_item(list)]));

    page.drag(start_of(first), end_of(last));

    assert_eq!(
        page.formatted("two\nthree"),
        "<ol start=\"5\"><li>two</li><li>three</li></ol>"
    );
    page.drag(start_of(last), end_of(last));
    assert_eq!(page.formatted("three"), "<p>three</p>", "out of its list");
}

#[test]
fn a_table_is_copied_with_every_cell_in_its_column() {
    fresh();
    let table = |role: Role| {
        boxed(
            role,
            vec![
                box_item(cells(Role::ColumnHeader, ["Fruit", "Kilo", "Box"])),
                box_item(cells(Role::Cell, ["Pear", "2", ""])),
            ],
        )
    };
    let html = "<table><tr><th>Fruit</th><th>Kilo</th><th>Box</th></tr><tr><td>Pear</td><td>2</td><td></td></tr></table>";
    for role in [Role::Table, Role::Grid] {
        assert_eq!(
            copied_whole(vec![table(role)], "Fruit\tKilo\tBox\nPear\t2\t"),
            html
        );
    }
}

#[test]
fn part_of_a_table_keeps_its_columns() {
    fresh();
    let row = |words: [&'static str; 3]| {
        let held = words.map(paragraph);
        let nodes = [held[0].1, held[1].1, held[2].1];
        let cells = held.map(|(words, _)| boxed_cell(words));
        let row = Container::new(LayoutStyle::row(), cells.into()).unwrap();
        (box_item(row.role(Role::Row)) as Drawn, nodes)
    };
    let (first, [_, kilo, _]) = row(["Pear", "2", "18"]);
    let (second, [apple, _, _]) = row(["Apple", "3", "20"]);
    let mut page = Page::new(block(vec![boxed(Role::Table, vec![first, second])]));

    page.drag(start_of(kilo), end_of(apple));

    assert_eq!(
        page.formatted("2\t18\nApple"),
        "<table><tr><td></td><td>2</td><td>18</td></tr><tr><td>Apple</td><td></td><td></td></tr></table>"
    );
}

fn boxed_cell(words: Drawn) -> Drawn {
    let cell = Container::new(LayoutStyle::new().width(90.0), vec![words]);
    box_item(cell.unwrap().role(Role::Cell))
}

#[test]
fn code_is_copied_as_its_lines_whatever_draws_them() {
    fresh();
    let lines = ["if a < b {", "", "    b", "}"].map(|line| item(vec![said(line)]));
    let code = column(vec![boxed(Role::List, lines.into())]).copied_as(|| CopiedAs::Code);
    assert_eq!(
        copied_whole(vec![box_item(code)], "if a < b {\n\n    b\n}"),
        "<pre><code>if a &lt; b {\n\n    b\n}</code></pre>"
    );
}

#[test]
fn a_quote_is_copied_as_one() {
    fresh();
    let quote = column(vec![said("So it"), said("is")]).copied_as(|| CopiedAs::Quote);
    assert_eq!(
        copied_whole(vec![box_item(quote)], "So it\nis"),
        "<blockquote><p>So it</p><p>is</p></blockquote>"
    );
}

#[test]
fn what_reads_from_right_to_left_says_so() {
    fresh();
    let list = column(vec![item(vec![said("واحد")]), item(vec![said("اثنان")])])
        .role(Role::List)
        .dir(i18n_core::Direction::Rtl);
    let by_its_words = column(vec![said("سلام"), said("peace")]).dir_auto();
    assert_eq!(
        copied_whole(
            vec![box_item(list), box_item(by_its_words)],
            "واحد\nاثنان\nسلام\npeace"
        ),
        "<ul dir=\"rtl\"><li>واحد</li><li>اثنان</li></ul><p dir=\"rtl\">سلام</p><p>peace</p>"
    );
}

#[test]
fn a_box_among_the_words_is_copied_as_what_it_says_it_copies_or_as_what_it_shows() {
    fresh();
    let mention = column(vec![said("@ada")])
        .copies(|| "Ada")
        .copied_as(|| CopiedAs::Link(outside("https://example.com/ada")));
    let shown = column(vec![runs(vec![run("now", strong())]).0]);
    let held = |item: Container| TextRun::holding(item);
    let (words, _) = runs(vec![plain("ask "), held(mention), plain(" "), held(shown)]);
    assert_eq!(
        copied_whole(vec![words], "ask Ada now"),
        "<p>ask <a href=\"https://example.com/ada\">Ada</a> <strong>now</strong></p>"
    );
}

/// The formatted version of all of a windowed list of three rows, each of which copies its `content`, in a box `around` it.
fn copied_rows(content: fn(u32) -> ClipboardContent, around: fn(Container) -> Container) -> String {
    copied_all_of(3, content, around)
}

fn copied_all_of(
    count: u32,
    content: fn(u32) -> ClipboardContent,
    around: fn(Container) -> Container,
) -> String {
    let mut log = Log::within(count, around, move |rows, ids| {
        rows.copies(move || ids.get().into_iter().map(|id| (id, content(id))).collect());
    });
    log.page.click(log.start_of(0));
    log.page.chord('a');
    log.settle();
    let plain: Vec<String> = (0..count).map(|id| content(id).text).collect();
    log.page.formatted(&plain.join("\n"))
}

fn saying_its_line(id: u32) -> ClipboardContent {
    line(id).into()
}

#[test]
fn a_row_of_a_windowed_list_that_says_nothing_else_is_copied_as_a_paragraph() {
    assert_eq!(
        copied_rows(saying_its_line, |list| list),
        "<p>Line 0</p><p>Line 1</p><p>Line 2</p>"
    );
}

#[test]
fn a_row_of_a_windowed_list_is_copied_as_an_item_of_it() {
    assert_eq!(
        copied_rows(saying_its_line, |list| list.role(Role::List)),
        "<ul><li>Line 0</li><li>Line 1</li><li>Line 2</li></ul>"
    );
}

#[test]
fn a_row_of_windowed_code_is_copied_as_a_line_of_it() {
    assert_eq!(
        copied_rows(saying_its_line, |list| list.copied_as(|| CopiedAs::Code)),
        "<pre><code>Line 0\nLine 1\nLine 2</code></pre>"
    );
}

#[test]
fn a_row_of_a_windowed_table_is_copied_as_its_cells() {
    assert_eq!(
        copied_rows(
            |id| format!("{id}\t\tx").into(),
            |list| list.role(Role::Table)
        ),
        "<table><tr><td>0</td><td></td><td>x</td></tr><tr><td>1</td><td></td><td>x</td></tr><tr><td>2</td><td></td><td>x</td></tr></table>"
    );
}

#[test]
fn a_row_that_says_what_its_words_are_is_copied_with_that() {
    let titled = |id| {
        let title = FormattedText::written(|out| {
            out.within(FormattedElement::Strong, |out| out.say(&line(id)));
        });
        ClipboardContent::from(line(id)).with_formatted(title)
    };
    assert_eq!(
        copied_rows(titled, |list| list.role(Role::List)),
        "<ul><li><strong>Line 0</strong></li><li><strong>Line 1</strong></li><li><strong>Line 2</strong></li></ul>"
    );
}

#[test]
fn a_row_of_a_windowed_table_says_what_its_cells_are_the_only_one_taken_too() {
    let linked = |_| {
        let cells = FormattedText::written(|out| {
            out.within(FormattedElement::Cell, |out| {
                out.within(FormattedElement::Emphasis, |out| out.say("Pear"));
            });
        });
        ClipboardContent::from("Pear").with_formatted(cells)
    };
    assert_eq!(
        copied_all_of(1, linked, |list| list.role(Role::Table)),
        "<table><tr><td><em>Pear</em></td></tr></table>"
    );
}
