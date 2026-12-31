use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{Scoped, advance_time, center, moved, press, release, route, scoped};
use telar::{
    AvailableSpace, BorderRadius, Children, Color, ColorScheme, ComponentList, Container,
    ControlSize, Declared, DecorationStyle, Delivery, DrawCommand, Event, FontFamily, Handler,
    LayoutItem, LayoutStyle, Paint, PointerHover, Reactive, RectStyle, Role, ScrollDelta,
    ShapeStyle, Span, Tone, box_item, compute_layout, focus, layout_signal, relayout_if_dirty,
    signal,
};

use crate::CopyTokens;
use crate::display::code_view::code_view::CodeViewPropsBuilder;
use crate::display::code_view::listing::{self, Listing, Row, Written};
use crate::{
    ButtonProps, CodeLanguage, CodeNote, CodeSpan, CodeViewProps, CodeViewTokens, Grammar,
    Grammars, Highlighter, LineMark, Reading, TokenKind, Tokens, button, code_view,
};

const SOURCE: &str = "fn main() {\n    let x = 1;\n}\n";

fn spans() -> Vec<CodeSpan> {
    vec![
        CodeSpan::new(0..2, TokenKind::Keyword),
        CodeSpan::new(3..7, TokenKind::Function),
        CodeSpan::new(16..19, TokenKind::Keyword),
        CodeSpan::new(24..25, TokenKind::Number),
    ]
}

fn listed(first_line: u32, written: Written) -> Vec<Row> {
    let mut listing = Listing::new(first_line, &CodeLanguage::Plain);
    listing.follow(written, true);
    all(&listing)
}

fn all(listing: &Listing) -> Vec<Row> {
    (0..listing.len())
        .filter_map(|index| Some(Row::clone(listing.row(index)?)))
        .collect()
}

fn rows(code: &str, spans: &[CodeSpan], notes: &[CodeNote]) -> Vec<Row> {
    listed(
        1,
        Written {
            code: code.into(),
            spans: spans.to_vec(),
            notes: notes.to_vec(),
            ..Written::default()
        },
    )
}

fn texts(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.text.as_str()).collect()
}

#[test]
fn each_line_is_a_row_with_its_tabs_set_out_and_its_runs_moved_with_its_text() {
    let rows = rows(
        "\tlet a;\r\nx\tb\n",
        &[
            CodeSpan::new(1..4, TokenKind::Keyword),
            CodeSpan::new(11..12, TokenKind::Type),
        ],
        &[],
    );
    assert_eq!(texts(&rows), ["    let a;", "x   b"]);
    assert_eq!(rows[0].tokens, [(4..7, TokenKind::Keyword)]);
    assert_eq!(rows[1].tokens, [(4..5, TokenKind::Type)]);
    assert_eq!(
        rows.iter().map(|row| row.number).collect::<Vec<_>>(),
        [Some(1), Some(2)]
    );
}

#[test]
fn a_run_across_lines_colors_its_part_of_each() {
    let rows = rows(
        "/* a\nb */",
        &[CodeSpan::new(0..9, TokenKind::Comment)],
        &[],
    );
    assert_eq!(rows[0].tokens, [(0..4, TokenKind::Comment)]);
    assert_eq!(rows[1].tokens, [(0..4, TokenKind::Comment)]);
}

#[test]
fn a_run_that_splits_a_character_or_runs_past_the_end_is_left_plain() {
    let rows = rows(
        "é = 1",
        &[
            CodeSpan::new(1..3, TokenKind::Keyword),
            CodeSpan::new(4..40, TokenKind::Number),
        ],
        &[],
    );
    assert!(rows[0].tokens.is_empty(), "{:?}", rows[0].tokens);
}

#[test]
fn empty_code_is_one_empty_line() {
    assert_eq!(texts(&rows("", &[], &[])), [""]);
}

/// A mark names columns as a compiler counts them, from 1 in characters of the line as written, so a tab is one column however wide it is drawn.
#[test]
fn a_mark_underlines_the_columns_it_names_however_the_line_is_drawn() {
    let rows = rows(
        "\tlé x = 1;\n",
        &[],
        &[CodeNote::new(1, 5..6).tone(Tone::Warning)],
    );
    assert_eq!(rows[0].marked, [(8..9, Tone::Warning)]);
    assert_eq!(&rows[0].text[8..9], "x");
}

/// What a checker says about a stretch of a line stands under the line, from the column the stretch starts at, on a row that has no number of its own; a mark with nothing to say adds no row.
#[test]
fn a_mark_s_message_stands_under_its_line_from_its_column() {
    let rows = rows(
        "let x = y;\nz\n",
        &[],
        &[
            CodeNote::new(1, 9..10).message("not found"),
            CodeNote::new(1, 5..6).message("unused").tone(Tone::Warning),
            CodeNote::new(2, 1..2),
        ],
    );
    assert_eq!(
        texts(&rows),
        ["let x = y;", "    unused", "        not found", "z"]
    );
    assert_eq!(
        rows.iter().map(|row| row.number).collect::<Vec<_>>(),
        [Some(1), None, None, Some(2)]
    );
    assert_eq!(rows[1].message, Some(Tone::Warning));
    assert_eq!(rows[2].message, Some(Tone::Danger));
}

/// A compiler points past the end of a line for what is missing there; the block underlines a space set after the line for it.
#[test]
fn a_mark_at_the_end_of_a_line_underlines_a_space_after_it() {
    let rows = rows("let x = 1\n", &[], &[CodeNote::new(1, 10..10)]);
    assert_eq!(rows[0].text, "let x = 1 ");
    assert_eq!(rows[0].marked, [(9..10, Tone::Danger)]);
}

#[test]
fn a_mark_on_a_line_the_block_does_not_show_is_left_out() {
    let rows = rows("a\n", &[], &[CodeNote::new(7, 1..2).message("elsewhere")]);
    assert_eq!(texts(&rows), ["a"]);
}

#[test]
fn line_marks_set_apart_the_lines_they_number_from_the_first_line() {
    let rows = listed(
        10,
        Written {
            code: "a\nb\nc\n".into(),
            line_marks: vec![(11, LineMark::Added), (99, LineMark::Removed)],
            ..Written::default()
        },
    );
    assert_eq!(
        rows.iter().map(|row| row.line).collect::<Vec<_>>(),
        [None, Some(LineMark::Added), None]
    );
}

/// A token a mark covers keeps its own style and gains the mark's wavy underline, in runs that never overlap.
#[test]
fn a_marked_token_is_styled_as_its_kind_and_underlined_wavy_in_the_mark_s_tone() {
    let rows = rows(
        "let x;",
        &[CodeSpan::new(0..3, TokenKind::Keyword)],
        &[CodeNote::new(1, 2..6)],
    );
    let styler = Handler::from(listing::theme_token_style);
    let spans = listing::row_spans(
        &rows[0],
        styler,
        listing::row_ground(None, crate::shared::surface_alt()),
    );
    assert_eq!(
        spans
            .iter()
            .map(|span| span.range.clone())
            .collect::<Vec<_>>(),
        [0..1, 1..3, 3..5]
    );
    let keyword = listing::theme_token_style(TokenKind::Keyword)
        .color
        .expect("a keyword has a color of its own");
    let wavy = |span: &Span| span.over.decoration_style == Some(DecorationStyle::Wavy);
    assert!(spans[0].over.color == Some(keyword) && !wavy(&spans[0]));
    assert!(spans[1].over.color == Some(keyword) && wavy(&spans[1]));
    assert!(spans[2].over.color.is_none() && wavy(&spans[2]));
    let danger = Paint::Solid(telar::use_theme_tokens().error());
    assert_eq!(spans[2].over.decoration_color, Some(danger));
}

/// What a copy takes of the row at each index: the line as it is written, or nothing where the row is a message.
#[test]
fn a_line_is_copied_as_it_is_written_and_a_message_is_not() {
    let mut listing = Listing::new(7, &CodeLanguage::Plain);
    let written = Written {
        code: "\tlet a;\r\n\nx\tb\n".into(),
        notes: vec![CodeNote::new(7, 2..5).message("unused")],
        ..Written::default()
    };
    listing.follow(written, true);
    let lines: Vec<Option<&str>> = (0..listing.len()).map(|at| listing.line(at)).collect();
    assert_eq!(lines, [Some("\tlet a;"), None, Some(""), Some("x\tb")]);
    assert_eq!(listing.written(), "\tlet a;\n\nx\tb");
}

struct Mounted {
    tree: Scoped<ComponentList>,
    node: telar::NodeId,
    copied: Rc<RefCell<Vec<String>>>,
}

impl Mounted {
    fn new(props: CodeViewProps) -> Self {
        Self::placed(props, |style| style)
    }

    /// Mounted the way a call placing it with `max_height:` or `grow:` mounts it.
    fn placed(props: CodeViewProps, place: impl Fn(LayoutStyle) -> LayoutStyle + 'static) -> Self {
        Self::in_box(props, LayoutStyle::new().flex_column(), place)
    }

    /// Laid out as wide as its code, rather than stretched across the space it is given.
    fn hugging(props: CodeViewProps) -> Self {
        Self::in_box(
            props,
            LayoutStyle::row().align(telar::AlignItems::START),
            |style| style,
        )
    }

    fn in_box(
        props: CodeViewProps,
        frame: LayoutStyle,
        place: impl Fn(LayoutStyle) -> LayoutStyle + 'static,
    ) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        focus::clear();
        let mut made = None;
        let tree = scoped(|| {
            let item = code_view(props).unwrap();
            let node = item.layout_node();
            made = Some(node);
            telar::place_item(node, place).unwrap();
            let surface = Container::new(frame.width(600.0).height(400.0), vec![item]).unwrap();
            compute_layout(
                surface.layout_node(),
                AvailableSpace::Definite(600.0),
                AvailableSpace::Definite(400.0),
            )
            .unwrap();
            ComponentList::new(box_item(surface))
        });
        let mut mounted = Self {
            tree,
            node: made.expect("the block is built before it is mounted"),
            copied: Rc::default(),
        };
        mounted.settle();
        mounted
    }

    /// Placed with no height of its own in a page 400 px tall that scrolls, on a surface the page fills, with the page's scroll.
    fn in_page(props: CodeViewProps) -> (Self, telar::ScrollViewport) {
        crate::test_support::fresh_layout_runtime();
        telar::backend::set_surface_size(telar::Size::new(600.0, 400.0));
        telar::set_locale(telar::locale_tag!("en"));
        focus::clear();
        let mut made = None;
        let tree = scoped(|| {
            let page = telar::LayoutScrollArea::new_with(
                LayoutStyle::new().width(600.0).height(400.0),
                |viewport| {
                    let item = code_view(props)?;
                    made = Some((item.layout_node(), viewport));
                    Ok(item)
                },
            )
            .unwrap();
            compute_layout(
                page.layout_node(),
                AvailableSpace::Definite(600.0),
                AvailableSpace::Definite(400.0),
            )
            .unwrap();
            ComponentList::new(box_item(page))
        });
        let (node, page_scroll) = made.expect("the page builds its content before it returns");
        let mut mounted = Self {
            tree,
            node,
            copied: Rc::default(),
        };
        mounted.settle();
        (mounted, page_scroll)
    }

    fn with_copy_sink(props: impl FnOnce(Handler<fn(String)>) -> CodeViewProps) -> Self {
        let copied: Rc<RefCell<Vec<String>>> = Rc::default();
        let sink = copied.clone();
        let mut mounted = Self::new(props(Handler::from(move |code: String| {
            sink.borrow_mut().push(code)
        })));
        mounted.copied = copied;
        mounted
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn texts(&self) -> Vec<(String, Option<Vec<Span>>)> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Text { text, spans, .. } => {
                    Some((text.to_string(), spans.as_ref().map(|spans| spans.to_vec())))
                }
                _ => None,
            })
            .collect()
    }

    fn drawn(&self) -> Vec<String> {
        self.texts().into_iter().map(|(text, _)| text).collect()
    }

    fn heard(&self) -> Vec<telar::AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn button(&self, name: &str) -> Option<telar::AccessNode> {
        self.heard()
            .into_iter()
            .find(|node| node.role == Role::Button && node.name == name)
    }

    /// The pointer arriving on the button named `name` and pressing it.
    fn press(&mut self, name: &str) {
        let target = self
            .button(name)
            .unwrap_or_else(|| panic!("a {name} button"));
        let (x, y) = center(target.rect);
        route(&mut self.tree, &moved(x, y));
        self.settle();
        route(&mut self.tree, &press(x, y));
        route(&mut self.tree, &release(x, y));
        self.settle();
    }

    fn height(&self) -> f32 {
        layout_signal(self.node).unwrap().get().height
    }

    /// The rows a reader is told of, by what each says and where it stands among all of them.
    fn items(&self) -> Vec<(String, u32, u32)> {
        let heard = self.heard();
        heard
            .iter()
            .enumerate()
            .filter(|(_, node)| node.role == Role::ListItem)
            .map(|(at, node)| {
                let said: Vec<&str> = heard
                    .iter()
                    .filter(|inside| inside.parent == Some(at))
                    .map(|inside| inside.name.as_str())
                    .collect();
                let place = node.position.expect("a row says where it stands");
                (
                    said.join(" "),
                    place.position.get(),
                    place.size.unwrap().get(),
                )
            })
            .collect()
    }

    /// The wheel turned over the code by `dx` and `dy` px, right and down for negative ones.
    fn wheel(&mut self, dx: f32, dy: f32) {
        let code = self
            .heard()
            .into_iter()
            .find(|node| node.role == Role::ScrollArea)
            .expect("the code scrolls");
        let (x, y) = center(code.rect);
        route(
            &mut self.tree,
            &Event::Scrolled {
                delta: ScrollDelta::Pixels { x: dx, y: dy },
                x,
                y,
                delivery: Delivery::Direct,
            },
        );
        telar::testing::settle_motion();
        self.settle();
    }

    /// How opaque the button a reader hears by `name` is drawn.
    fn opacity_of(&self, name: &str) -> Option<f32> {
        let heard = self
            .button(name)
            .unwrap_or_else(|| panic!("a {name} button is heard"));
        let node = focus::node_of(heard.id.expect("a button holds focus").id)?;
        telar::testing::drawn_opacity(&self.tree.commands(), node)
    }

    fn focused(&self) -> Option<String> {
        self.heard()
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
    }
}

fn source_props() -> CodeViewPropsBuilder<Reactive<String>> {
    CodeViewProps::props()
        .label("Snippet")
        .code(SOURCE)
        .spans(spans())
}

#[test]
fn each_line_is_drawn_with_its_runs_in_their_token_styles() {
    let mounted = Mounted::new(source_props().line_numbers(false).build());
    let texts = mounted.texts();
    let (_, spans) = texts
        .iter()
        .find(|(text, _)| text == "    let x = 1;")
        .expect("the second line is drawn as a text of its own");
    let spans = spans.as_ref().expect("with its runs");
    let keyword = listing::theme_token_style(TokenKind::Keyword)
        .color
        .expect("a keyword has a color of its own");
    let ranges: Vec<_> = spans
        .iter()
        .filter(|span| span.over.color == Some(keyword))
        .map(|span| span.range.clone())
        .collect();
    assert_eq!(ranges, vec![4..7]);
}

#[test]
fn the_numbers_count_from_the_first_line_and_are_not_heard() {
    let mounted = Mounted::new(source_props().first_line(41).build());
    let drawn = mounted.drawn();
    for number in ["41", "42", "43"] {
        assert!(drawn.iter().any(|text| text == number), "{drawn:?}");
    }
    assert!(
        !mounted.heard().iter().any(|node| node.name == "41"),
        "a reader does not hear the numbers"
    );
    drop(mounted);
    let bare = Mounted::new(source_props().line_numbers(false).build());
    assert!(!bare.drawn().iter().any(|text| text == "1"));
}

/// Code reads left to right in a right-to-left surface too: its lines run from the left, its copy button stands at its right end, and a reader is told both read left to right.
#[test]
fn code_reads_left_to_right_in_a_right_to_left_surface() {
    telar::set_direction(telar::Direction::Rtl);
    let mounted = Mounted::new(source_props().build());
    let heard = mounted.heard();
    let line = heard
        .iter()
        .find(|node| node.name == "fn main() {")
        .expect("the first line is heard");
    let copy = mounted.button("Copy").expect("a Copy button");
    assert!(line.rect.x < copy.rect.x, "{heard:?}");
    assert_eq!(line.direction, Some(telar::Direction::Ltr));
    assert_eq!(copy.direction, Some(telar::Direction::Ltr));
    telar::set_direction(telar::Direction::Ltr);
}

/// A line a change added or removed carries its sign beside its number and is heard as added or removed, so it does not rest on its color alone.
#[test]
fn an_added_or_removed_line_shows_its_sign_and_is_heard_as_such() {
    let mounted = Mounted::new(
        source_props()
            .line_marks(vec![(1, LineMark::Removed), (2, LineMark::Added)])
            .build(),
    );
    let drawn = mounted.drawn();
    assert!(drawn.iter().any(|text| text == "+"), "{drawn:?}");
    assert!(drawn.iter().any(|text| text == "\u{2212}"), "{drawn:?}");
    let heard: Vec<String> = mounted.heard().into_iter().map(|node| node.name).collect();
    assert!(heard.iter().any(|name| name == "Added"), "{heard:?}");
    assert!(heard.iter().any(|name| name == "Removed"), "{heard:?}");
}

#[test]
fn only_the_marked_lines_that_exist_are_washed() {
    let red = Color::rgb(1.0, 0.0, 0.0);
    let mounted = Mounted::new(
        source_props()
            .first_line(10)
            .line_marks(vec![
                (11, LineMark::Highlight(Tone::Color(red))),
                (99, LineMark::Highlight(Tone::Color(red))),
            ])
            .build(),
    );
    let wash = Paint::Solid(red.with_alpha(crate::shared::held_wash().a));
    let washed = mounted
        .tree
        .commands()
        .iter()
        .filter(|command| {
            matches!(command, DrawCommand::Rect { style, .. } if style.fill == Some(wash))
        })
        .count();
    assert_eq!(washed, 1);
}

#[test]
fn a_mark_s_message_is_drawn_and_heard_under_its_line() {
    let mounted = Mounted::new(
        source_props()
            .notes(vec![CodeNote::new(2, 9..10).message("expected `u8`")])
            .build(),
    );
    assert!(
        mounted
            .drawn()
            .iter()
            .any(|text| text.trim_start() == "expected `u8`")
    );
    assert!(
        mounted
            .heard()
            .iter()
            .any(|node| node.name.trim_start() == "expected `u8`")
    );
}

/// The color a caller restyles a kind with, as it is drawn on the number of the second line.
fn drawn_number_with(color: Color) -> Option<Paint> {
    let mounted = Mounted::new(
        source_props()
            .restyle_token(move |kind| match kind {
                TokenKind::Number => Declared::default().with_color(color),
                _ => Declared::default(),
            })
            .build(),
    );
    let spans = mounted
        .texts()
        .into_iter()
        .find_map(|(text, spans)| (text == "    let x = 1;").then_some(spans))
        .flatten()
        .expect("the line's runs");
    spans
        .iter()
        .find(|span| span.range == (12..13))
        .expect("the number's run")
        .over
        .color
}

/// A caller's color that reads on the code is drawn as it is; one too faint to read is taken toward the ink until it does.
#[test]
fn a_caller_can_restyle_a_kind_of_token_and_it_still_reads() {
    let deep = Color::rgb(0.05, 0.35, 0.15);
    assert_eq!(drawn_number_with(deep), Some(Paint::Solid(deep)));

    let faint = Color::rgb(0.6, 0.95, 0.7);
    let drawn = drawn_number_with(faint)
        .expect("the number is colored")
        .solid_color();
    let ground = listing::row_ground(None, crate::shared::surface_alt());
    assert_ne!(drawn, faint);
    assert!(drawn.contrast_ratio(ground) >= telar::BODY_TEXT_CONTRAST);
}

#[test]
fn copying_hands_over_the_code_as_written_and_says_so_for_a_while() {
    let mut mounted =
        Mounted::with_copy_sink(|sink| source_props().maybe_on_copy(Some(sink)).build());
    mounted.press("Copy");
    assert_eq!(*mounted.copied.borrow(), [SOURCE.trim_end()]);
    assert!(mounted.button("Copied").is_some());
    let heard = mounted.heard();
    assert!(
        heard
            .iter()
            .any(|node| node.role == Role::Status && node.name == "Copied"),
        "a reader is told it was copied: {heard:?}"
    );
    let first = heard
        .iter()
        .find(|node| node.role == Role::Status && node.name == "Copied")
        .and_then(|node| node.utterance);

    mounted.press("Copied");
    let again = mounted
        .heard()
        .iter()
        .find(|node| node.role == Role::Status && node.name == "Copied")
        .and_then(|node| node.utterance);
    assert_ne!(first, again, "copying again is told again");

    advance_time(CopyTokens::current().feedback() * 2);
    mounted.settle();
    assert!(mounted.button("Copy").is_some());
}

#[test]
fn it_says_it_copied_for_as_long_as_the_theme_says() {
    let feedback = std::time::Duration::from_secs(4);
    telar::set_theme(crate::test_support::TokensTheme {
        role: 4.0,
        tokens: Some(CopyTokens {
            feedback: Some(feedback),
        }),
    });
    let mut mounted = Mounted::new(source_props().build());
    mounted.press("Copy");
    advance_time(feedback / 2);
    mounted.settle();
    assert!(mounted.button("Copied").is_some(), "still saying it copied");
    advance_time(feedback);
    mounted.settle();
    assert!(
        mounted.button("Copy").is_some(),
        "back once the theme's time is over"
    );
}

#[test]
fn no_copy_button_when_it_is_not_wanted() {
    let mounted = Mounted::new(source_props().copyable(false).build());
    assert!(mounted.button("Copy").is_none());
}

/// A block with no header, its copy button in its corner, on a surface whose pointer can hover or not.
fn floating_on(hover: PointerHover) -> Mounted {
    telar::backend::set_pointer_hover(hover);
    Mounted::new(source_props().build())
}

#[test]
fn without_a_header_the_actions_are_hidden_at_rest_yet_heard_and_reached_by_tab() {
    let mut mounted = floating_on(PointerHover::Available);
    assert_eq!(mounted.opacity_of("Copy"), Some(0.0));

    focus::focus_next();
    mounted.settle();
    assert_eq!(mounted.focused().as_deref(), Some("Copy"), "Tab reaches it");
    assert_eq!(
        mounted.opacity_of("Copy"),
        Some(1.0),
        "and draws it as the keyboard arrives"
    );
}

#[test]
fn without_a_header_the_actions_are_drawn_while_the_pointer_is_over_the_block() {
    let mut mounted = floating_on(PointerHover::Available);
    let lines = mounted
        .heard()
        .into_iter()
        .find(|node| node.role == Role::List)
        .expect("a reader hears the lines");
    let (x, y) = center(lines.rect);

    route(&mut mounted.tree, &moved(x, y));
    mounted.settle();
    assert_eq!(mounted.opacity_of("Copy"), Some(1.0));
    route(&mut mounted.tree, &Event::CursorLeft);
    mounted.settle();
    assert_eq!(mounted.opacity_of("Copy"), Some(0.0));
}

#[test]
fn without_a_header_the_actions_are_always_drawn_where_the_pointer_cannot_hover() {
    let mounted = floating_on(PointerHover::Unavailable);
    assert_eq!(mounted.opacity_of("Copy"), Some(1.0));
}

/// A header holds the block's title and its actions, the copy button last, all in sight.
#[test]
fn a_header_holds_the_title_and_the_actions_in_sight() {
    let mounted = Mounted::new(
        source_props()
            .title("main.rs")
            .action(Children::one(|| {
                button(ButtonProps::props().label("Run").build())
            }))
            .build(),
    );
    assert!(mounted.drawn().iter().any(|text| text == "main.rs"));
    assert_eq!(mounted.opacity_of("Run"), Some(1.0));
    assert_eq!(mounted.opacity_of("Copy"), Some(1.0));
}

#[test]
fn a_footer_stands_under_the_code() {
    let mounted = Mounted::new(
        source_props()
            .copyable(false)
            .footer(Children::one(|| {
                button(ButtonProps::props().label("Show more").build())
            }))
            .build(),
    );
    let more = mounted.button("Show more").expect("the footer's button");
    let last_line = telar::inspect::snapshot(&mounted.tree.commands())
        .into_iter()
        .find(|node| node.name == "}")
        .expect("the last line");
    assert!(more.rect.y >= last_line.rect.y + last_line.rect.height);
}

#[test]
fn a_block_in_a_tone_is_framed_in_it() {
    let mounted = Mounted::new(source_props().copyable(false).tone(Tone::Danger).build());
    let frame = crate::test_support::first_painted(&mounted.tree);
    let danger = telar::use_theme_tokens().error();
    assert_eq!(
        frame.border.map(|border| border.paint),
        Some(Paint::Solid(danger))
    );
    drop(mounted);
    let plain = Mounted::new(source_props().copyable(false).build());
    let frame = crate::test_support::first_painted(&plain.tree);
    assert_ne!(
        frame.border.map(|border| border.paint),
        Some(Paint::Solid(danger))
    );
}

/// Wrapped, a line too long for the block takes more lines of its row rather than a sideways scroll.
#[test]
fn a_wrapped_line_takes_more_lines_instead_of_scrolling_sideways() {
    let long = format!("let x = [{}];", "0, ".repeat(400));
    let unwrapped = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code(long.clone())
            .copyable(false)
            .build(),
    )
    .height();
    let wrapped = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code(long)
            .copyable(false)
            .wrap(true)
            .build(),
    );
    assert!(wrapped.height() > unwrapped * 2.0);
    assert!(stop_names(&wrapped).is_empty(), "nothing scrolls");
}

#[test]
fn a_tall_block_stops_at_its_max_height() {
    let tall: String = (0..40).map(|i| format!("line {i}\n")).collect();
    let free = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code(tall.clone())
            .build(),
    );
    assert!(free.height() > 300.0, "{}", free.height());
    drop(free);
    let capped = Mounted::placed(
        CodeViewProps::props().label("Snippet").code(tall).build(),
        |style| style.max_height(120.0),
    );
    assert_eq!(capped.height(), 120.0);
}

#[test]
fn the_block_is_rounded_by_the_surface_role_until_the_tokens_name_a_radius() {
    crate::test_support::assert_panel_corner_follows_its_role(
        crate::test_support::PanelRole::Surface,
        || Mounted::new(source_props().copyable(false).build()).tree,
        |tree| crate::test_support::first_painted(tree).radius,
        BorderRadius::all,
        |radius| CodeViewTokens {
            radius: Some(radius),
            ..CodeViewTokens::default()
        },
    );
}

#[test]
fn a_style_amendment_restyles_the_frame() {
    let ink = Color::rgb(0.05, 0.05, 0.1);
    let mounted = Mounted::new(
        source_props()
            .copyable(false)
            .style(move |paint: RectStyle, _: telar::Rect| paint.with_fill(ink))
            .build(),
    );
    let paint = crate::test_support::first_painted(&mounted.tree);
    assert_eq!(paint.fill, Some(Paint::Solid(ink)));
    assert!(paint.border.is_some(), "the block's own frame is kept");
}

fn stop_names(mounted: &Mounted) -> Vec<String> {
    mounted
        .heard()
        .into_iter()
        .filter(|node| node.role == Role::ScrollArea)
        .map(|node| node.name)
        .collect()
}

fn tall_code() -> String {
    "let x = 1;\n".repeat(40)
}

fn wide_code() -> String {
    format!("let x = [{}];", "0, ".repeat(400))
}

#[test]
fn an_overflowing_block_is_a_named_stop_for_the_code() {
    let wide = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code(wide_code())
            .copyable(false)
            .build(),
    );
    assert_eq!(stop_names(&wide), ["Snippet"]);
    assert!(
        telar::focus::exposed()
            .iter()
            .any(|exposed| exposed.role == Role::ScrollArea),
        "a reader is told about the stop"
    );
}

#[test]
fn a_block_that_fits_is_no_stop_of_its_own() {
    let short = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code("let x = 1;")
            .copyable(false)
            .build(),
    );
    assert!(stop_names(&short).is_empty());
}

#[test]
fn a_block_taller_than_its_limit_is_a_named_stop_too() {
    let tall = Mounted::placed(
        CodeViewProps::props()
            .label("Snippet")
            .code(tall_code())
            .copyable(false)
            .build(),
        |style| style.max_height(100.0),
    );
    assert_eq!(stop_names(&tall), ["Snippet"]);
}

/// A block no wider than its code keeps the floating copy button beside the lines, so neither covers the other.
#[test]
fn the_copy_button_stands_beside_the_code_rather_than_over_it() {
    let mounted = Mounted::hugging(
        CodeViewProps::props()
            .label("Snippet")
            .code("let x = 1;")
            .line_numbers(false)
            .build(),
    );
    let copy = mounted.button("Copy").expect("a copy button").rect;
    let mut code = None;
    telar::backend::for_each_with_matrix(&mounted.tree.commands(), |command, matrix| {
        if let DrawCommand::Text { text, rect, .. } = command
            && text.as_ref() == "let x = 1;"
        {
            code = Some(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    let code = code.expect("the code is drawn");
    assert!(
        code.x + code.width <= copy.x,
        "the code ends at {} and the button starts at {}",
        code.x + code.width,
        copy.x
    );
}

#[test]
fn a_growing_block_takes_the_room_its_parent_leaves() {
    let kept = Mounted::new(source_props().build());
    assert!(
        kept.height() < 400.0,
        "keeps to its lines: {}",
        kept.height()
    );
    drop(kept);
    let grown = Mounted::placed(source_props().build(), |style| style.grow(1.0));
    assert_eq!(grown.height(), 400.0);
}

/// The lines sit the medium gap of the block's own size in, and its copy button is a button of that size.
#[test]
fn the_block_is_padded_and_its_copy_button_sized_at_the_block_s_size() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let mounted = Mounted::new(source_props().line_numbers(false).size(size).build());
        let frame = layout_signal(mounted.node).unwrap().get();
        let mut line = None;
        telar::backend::for_each_with_matrix(&mounted.tree.commands(), |command, matrix| {
            if let DrawCommand::Text { rect, .. } = command
                && line.is_none()
            {
                line = Some(rect.x + matrix.e);
            }
        });
        let x = line.expect("the code is drawn");
        assert_eq!(x - frame.x, crate::metrics::gap_md(size), "{size:?}");
        let copy = mounted.button("Copy").expect("the copy button is shown");
        assert_eq!(
            copy.rect.height,
            crate::metrics::control_height(size),
            "{size:?}"
        );
    }
}

fn labeled(code: String) -> Mounted {
    Mounted::placed(
        CodeViewProps::props()
            .label("Snippet")
            .code(code)
            .copyable(false)
            .build(),
        |style| style.max_height(100.0),
    )
}

/// The names of every node under the node of `role` named "Snippet".
fn read_under(mounted: &Mounted, role: Role) -> Vec<String> {
    let nodes = mounted.heard();
    let at = nodes
        .iter()
        .position(|node| node.role == role && node.name == "Snippet")
        .unwrap_or_else(|| panic!("a {role:?} named Snippet: {nodes:?}"));
    let mut inside = vec![at];
    let mut names = Vec::new();
    for (i, node) in nodes.iter().enumerate().skip(at + 1) {
        if node.parent.is_some_and(|parent| inside.contains(&parent)) {
            inside.push(i);
            names.push(node.name.clone());
        }
    }
    names
}

/// A label names the block without replacing it: a reader still finds the code inside it, whether it fits or scrolls.
#[test]
fn a_labeled_block_is_a_section_whose_code_is_still_read() {
    let short = labeled("let x = 1;".to_string());
    assert!(
        read_under(&short, Role::Section)
            .iter()
            .any(|name| name == "let x = 1;")
    );
    drop(short);

    let tall = labeled(tall_code());
    assert_eq!(stop_names(&tall), ["Snippet"]);
    let read = read_under(&tall, Role::ScrollArea);
    assert!(
        read.iter().any(|name| name.contains("let x = 1;")),
        "the code is read inside the stop: {read:?}"
    );
}

/// A log of thousands of lines builds only the rows its view shows, each heard as a row of the list placed among all of them, and turning the wheel to its end builds the last lines in their place.
#[test]
fn a_long_block_builds_only_the_lines_in_view_and_scrolls_to_the_rest() {
    let log: String = (1..=5_000).map(|at| format!("line {at}\n")).collect();
    let mut mounted = Mounted::placed(
        CodeViewProps::props()
            .label("Snippet")
            .code(log)
            .copyable(false)
            .line_numbers(false)
            .build(),
        |style| style.max_height(200.0),
    );
    let items = mounted.items();
    assert!(items.len() < 50, "{} rows built", items.len());
    assert_eq!(
        items.first(),
        Some(&("line 1".to_string(), 1, 5_000)),
        "{items:?}"
    );
    assert!(!mounted.drawn().iter().any(|text| text == "line 5000"));

    mounted.wheel(0.0, -1.0e7);
    let items = mounted.items();
    assert!(items.len() < 50, "{} rows built", items.len());
    assert_eq!(
        items.last(),
        Some(&("line 5000".to_string(), 5_000, 5_000)),
        "{items:?}"
    );
    assert!(mounted.drawn().iter().any(|text| text == "line 5000"));
    assert!(!mounted.drawn().iter().any(|text| text == "line 1"));
}

/// A block with no height of its own in a page that scrolls is as tall as all its lines, yet builds only those the page shows, and builds the later ones as the page scrolls down to them.
#[test]
fn a_long_block_in_a_scrolling_page_builds_only_the_lines_the_page_shows() {
    let log: String = (1..=5_000).map(|at| format!("line {at}\n")).collect();
    let (mut mounted, page) = Mounted::in_page(
        CodeViewProps::props()
            .label("Snippet")
            .code(log)
            .copyable(false)
            .line_numbers(false)
            .build(),
    );
    let places = |mounted: &Mounted| -> Vec<(u32, u32)> {
        mounted
            .items()
            .into_iter()
            .map(|(_, place, size)| (place, size))
            .collect()
    };
    let shown = places(&mounted);
    assert!(shown.len() < 60, "{} rows built", shown.len());
    assert_eq!(shown.first(), Some(&(1, 5_000)), "{shown:?}");
    assert!(mounted.drawn().iter().any(|text| text == "line 1"));
    assert!(mounted.height() > 5_000.0, "{}", mounted.height());

    page.scroll_to(0.0, mounted.height() / 2.0);
    mounted.settle();
    let shown = places(&mounted);
    assert!(shown.len() < 60, "{} rows built", shown.len());
    assert!(
        shown
            .iter()
            .all(|(place, _)| (2_400..2_600).contains(place)),
        "{shown:?}"
    );
    assert!(mounted.drawn().iter().any(|text| text == "line 2500"));
    assert!(!mounted.drawn().iter().any(|text| text == "line 1"));
}

/// The sideways scroll is as wide as the widest line before that line is built: scrolled to its end at the top, the view shows the end of a wide last line once scrolled down to it.
#[test]
fn the_sideways_scroll_reaches_the_end_of_a_line_not_yet_built() {
    let wide = format!("let end = [{}];", "0, ".repeat(200));
    let log: String = (1..=2_000)
        .map(|at| format!("line {at}\n"))
        .chain([wide.clone()])
        .collect();
    let mut mounted = Mounted::placed(
        CodeViewProps::props()
            .label("Snippet")
            .code(log)
            .copyable(false)
            .line_numbers(false)
            .build(),
        |style| style.max_height(200.0),
    );
    mounted.wheel(-1.0e7, 0.0);
    mounted.wheel(0.0, -1.0e7);
    let view = mounted
        .heard()
        .into_iter()
        .find(|node| node.role == Role::ScrollArea)
        .expect("the code scrolls")
        .rect;
    let mut end = None;
    telar::backend::for_each_with_matrix(&mounted.tree.commands(), |command, matrix| {
        if let DrawCommand::Text { text, rect, .. } = command
            && text.as_ref() == wide
        {
            let drawn = telar::backend::transform_clip_rect(matrix, *rect);
            end = Some(drawn.x + drawn.width);
        }
    });
    let end = end.expect("the wide line is drawn");
    assert!(
        end > view.x && end <= view.x + view.width,
        "the line ends at {end}, the view spans {view:?}"
    );
}

/// A message under its line is a row of its own, counted among the lines; one on a line the block does not show is no row.
#[test]
fn each_row_says_where_it_stands_among_all_the_rows() {
    let mounted = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code("let x = y;\nz\n")
            .notes(vec![
                CodeNote::new(1, 9..10).message("not found"),
                CodeNote::new(9, 1..2).message("elsewhere"),
            ])
            .copyable(false)
            .build(),
    );
    let places: Vec<(u32, u32)> = mounted
        .items()
        .into_iter()
        .map(|(_, place, size)| (place, size))
        .collect();
    assert_eq!(places, [(1, 3), (2, 3), (3, 3)]);
}

/// A program's output grows a line at a time: the lines already shown are not styled anew for it, as a palette of the caller's sees, asked only about the tokens of what was added.
#[test]
fn a_line_added_leaves_the_lines_above_it_as_they_were_drawn() {
    let code = signal(String::from("// a comment\nlet x = 1;\n"));
    let asked: Rc<RefCell<Vec<TokenKind>>> = Rc::default();
    let styled = Rc::clone(&asked);
    let mut mounted = Mounted::new(
        CodeViewProps::props()
            .label("Output")
            .code(code)
            .language(CodeLanguage::Rust)
            .restyle_token(move |kind| {
                styled.borrow_mut().push(kind);
                listing::theme_token_style(kind)
            })
            .build(),
    );
    assert!(asked.borrow().contains(&TokenKind::Comment));
    asked.take();

    code.update(|code| code.push_str("\"said\"\n"));
    let asked = asked.take();
    mounted.settle();

    assert!(mounted.drawn().iter().any(|text| text == "\"said\""));
    assert!(
        asked.contains(&TokenKind::String),
        "the line added is styled: {asked:?}"
    );
    assert!(
        !asked.contains(&TokenKind::Comment) && !asked.contains(&TokenKind::Number),
        "the lines above are not: {asked:?}"
    );
}

/// Code is set in the family the theme names for it, the generic monospace one by default.
#[test]
fn code_is_set_in_the_theme_s_monospace_family() {
    let mounted = Mounted::new(source_props().line_numbers(false).build());
    let family = mounted
        .tree
        .commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, style, .. } if text.as_ref() == "fn main() {" => {
                Some(style.font_family.clone())
            }
            _ => None,
        })
        .expect("the first line is drawn");
    assert_eq!(family, telar::use_theme_tokens().font_family_mono());
    assert_eq!(family, FontFamily::Monospace);
}

const RSX: &str = "\
[logic]
let count = signal(0);
[style]
@card: pad:8
[view]
// a counter
col @card gap:4
    if $count > 0
        text \"{$count} left\" tone:(Tone::Ink) color:$theme.ink
";

const KINDS: [TokenKind; 24] = [
    TokenKind::Keyword,
    TokenKind::Type,
    TokenKind::Function,
    TokenKind::String,
    TokenKind::Number,
    TokenKind::Comment,
    TokenKind::Punctuation,
    TokenKind::Attribute,
    TokenKind::Tag,
    TokenKind::Reactive,
    TokenKind::Class,
    TokenKind::Section,
    TokenKind::Property,
    TokenKind::Variable,
    TokenKind::Constant,
    TokenKind::Escape,
    TokenKind::Inserted,
    TokenKind::Deleted,
    TokenKind::Emphasis,
    TokenKind::Strong,
    TokenKind::Link,
    TokenKind::Invalid,
    TokenKind::Operator,
    TokenKind::Plain,
];

/// The `.rsx` sample in its language, its `>` marked as an operator by the caller.
fn rsx_props() -> CodeViewPropsBuilder<Reactive<String>> {
    let compare = RSX.find('>').expect("the sample compares");
    CodeViewProps::props()
        .label("Snippet")
        .code(RSX)
        .language(CodeLanguage::Rsx)
        .spans(vec![CodeSpan::new(
            compare..compare + 1,
            TokenKind::Operator,
        )])
        .line_numbers(false)
        .copyable(false)
}

/// Every run drawn with a style of its own, as `text Kind` by the kind whose style it is drawn in.
fn drawn_runs(mounted: &Mounted) -> Vec<String> {
    mounted
        .texts()
        .into_iter()
        .flat_map(|(text, spans)| {
            spans.unwrap_or_default().into_iter().map(move |span| {
                let kind = KINDS
                    .into_iter()
                    .find(|kind| listing::theme_token_style(*kind) == span.over)
                    .map_or_else(|| "Unstyled".to_string(), |kind| format!("{kind:?}"));
                let run = &text[span.range.start as usize..span.range.end as usize];
                format!("{run} {kind}")
            })
        })
        .collect()
}

#[test]
fn a_rsx_source_is_drawn_with_each_token_in_its_kind_s_style() {
    let mounted = Mounted::new(rsx_props().build());
    assert_eq!(
        drawn_runs(&mounted),
        [
            "[logic] Section",
            "let Keyword",
            "signal Function",
            "0 Number",
            "[style] Section",
            "@card Class",
            "pad Attribute",
            "8 Number",
            "[view] Section",
            "// a counter Comment",
            "col Tag",
            "@card Class",
            "gap Attribute",
            "4 Number",
            "if Keyword",
            "$count Reactive",
            "> Operator",
            "0 Number",
            "text Tag",
            "\"{ String",
            "$count Reactive",
            "} left\" String",
            "tone Attribute",
            "Tone Type",
            "Ink Type",
            "color Attribute",
            "$theme Reactive",
        ]
    );
}

#[test]
fn the_handles_baked_with_a_source_are_drawn_as_a_read_of_state_is() {
    let code = "[view]\ndialog open:open\n";
    let start = code.rfind("open").expect("the sample hands a handle on");
    let handle = start..start + "open".len();
    let mounted = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code(code)
            .language(CodeLanguage::Rsx)
            .spans(CodeSpan::handles(std::slice::from_ref(&handle)))
            .line_numbers(false)
            .copyable(false)
            .build(),
    );
    assert_eq!(
        drawn_runs(&mounted),
        [
            "[view] Section",
            "dialog Tag",
            "open Attribute",
            "open Reactive"
        ]
    );
}

/// A source thousands of lines long is read as it is mounted and never again however far it is scrolled, and the lines the wheel brings into view far below are drawn in the kinds the section opened at its top gives them.
#[test]
fn a_long_source_is_read_once_and_its_far_rows_keep_their_kinds() {
    let source = format!(
        "[logic]\n{}[view]\ncol gap:4\n",
        "let a = 1;\n".repeat(5_000)
    );
    let reads = Rc::new(std::cell::Cell::new(0usize));
    let code = {
        let reads = reads.clone();
        Reactive::of(move || {
            reads.set(reads.get() + 1);
            source.clone()
        })
    };
    let mut mounted = Mounted::placed(
        CodeViewProps::props()
            .label("Snippet")
            .code(code)
            .language(CodeLanguage::Rsx)
            .line_numbers(false)
            .copyable(false)
            .build(),
        |style| style.max_height(200.0),
    );
    let read_to_mount = reads.get();
    for _ in 0..4 {
        mounted.wheel(0.0, -2_000.0);
    }
    mounted.wheel(0.0, -1.0e7);
    let runs = drawn_runs(&mounted);
    let last = ["[view] Section", "col Tag", "gap Attribute", "4 Number"].map(String::from);
    assert!(runs.ends_with(&last), "{runs:?}");
    assert_eq!(
        reads.get(),
        read_to_mount,
        "the source is read again as it scrolls"
    );
}

/// Every way a line can be set apart, and none.
fn line_settings() -> Vec<Option<LineMark>> {
    let tones = [
        Tone::Accent,
        Tone::Neutral,
        Tone::Info,
        Tone::Success,
        Tone::Warning,
        Tone::Danger,
        Tone::Ink,
    ];
    [None, Some(LineMark::Added), Some(LineMark::Removed)]
        .into_iter()
        .chain(tones.map(|tone| Some(LineMark::Highlight(tone))))
        .collect()
}

/// A line for each kind of token but [`TokenKind::Plain`], with its runs.
fn every_kind() -> (String, Vec<CodeSpan>) {
    let mut code = String::new();
    let mut spans = Vec::new();
    for kind in KINDS.into_iter().filter(|kind| *kind != TokenKind::Plain) {
        let start = code.len();
        code.push_str(&format!("{kind:?}"));
        spans.push(CodeSpan::new(start..code.len(), kind));
        code.push('\n');
    }
    (code, spans)
}

#[test]
fn every_code_color_reads_on_its_line_s_ground_in_either_mode_at_high_contrast_and_set_apart() {
    let (code, spans) = every_kind();
    let mut shortfalls = Vec::new();
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for high in [false, true] {
            for setting in line_settings() {
                crate::test_support::fresh_layout_runtime();
                let mode = telar::register_mode(format!("{scheme:?}"), || {});
                telar::set_mode_scheme(&mode, scheme);
                telar::set_mode(&mode);
                telar::set_high_contrast_override(Some(high));
                let marks: Vec<(u32, LineMark)> = setting
                    .map(|mark| {
                        (1..=code.lines().count() as u32)
                            .map(|line| (line, mark))
                            .collect()
                    })
                    .unwrap_or_default();
                let mounted = Mounted::new(
                    CodeViewProps::props()
                        .label("Snippet")
                        .code(code.clone())
                        .spans(spans.clone())
                        .line_numbers(false)
                        .copyable(false)
                        .line_marks(marks)
                        .build(),
                );
                let ground = listing::row_ground(setting, crate::shared::surface_alt());
                let owed = match high {
                    true => telar::ENHANCED_TEXT_CONTRAST,
                    false => telar::BODY_TEXT_CONTRAST,
                };
                let drawn: Vec<(String, Color)> = mounted
                    .texts()
                    .into_iter()
                    .flat_map(|(text, spans)| {
                        spans
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(move |span| {
                                let run = text[span.range.start as usize..span.range.end as usize]
                                    .to_string();
                                span.over.color.map(|paint| (run, paint.solid_color()))
                            })
                    })
                    .collect();
                assert_eq!(drawn.len(), spans.len(), "each run is drawn: {drawn:?}");
                for (run, color) in drawn {
                    let ratio = color.over(ground).contrast_ratio(ground);
                    if ratio < owed {
                        shortfalls.push(format!(
                            "{scheme:?} high:{high} {setting:?} `{run}` at {ratio:.2}:1"
                        ));
                    }
                }
            }
        }
    }
    telar::set_high_contrast_override(None);
    assert!(shortfalls.is_empty(), "{shortfalls:#?}");
}

/// Words on their own, one kind for each first letter.
struct Initials;

impl Highlighter for Initials {
    type State = ();

    fn names(&self) -> &[&str] {
        &["Initials", "ini"]
    }

    fn start(&self) {}

    fn lines_per_frame(&self) -> usize {
        3
    }

    fn read(&self, code: &str, at: usize, (): (), out: &mut Tokens<()>) -> Reading {
        let mut start = at;
        for line in code[at..].split_inclusive('\n') {
            let mut from = start;
            for word in line.split_inclusive([' ', '\n']) {
                let end = from + word.trim_end().len();
                match word.as_bytes()[0] {
                    b'v' => out.token(from..end, TokenKind::Variable),
                    b'o' => out.token(from..end, TokenKind::Operator),
                    _ => {}
                }
                from += word.len();
            }
            start += line.len();
            out.resume(start, ())?;
        }
        Reading::Continue(())
    }
}

#[test]
fn a_language_of_the_application_s_own_colors_a_block() {
    let language = Grammars::default().with(Grammar::new(Initials)).find("INI");
    let mounted = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code("value over none\nvast")
            .language(language)
            .line_numbers(false)
            .copyable(false)
            .restyle_token(|kind| {
                Declared::default().with_color(match kind {
                    TokenKind::Variable => Color::rgba(1.0, 0.0, 0.0, 1.0),
                    TokenKind::Operator => Color::rgba(0.0, 1.0, 0.0, 1.0),
                    _ => Color::rgba(0.0, 0.0, 1.0, 1.0),
                })
            })
            .build(),
    );
    let colored: Vec<(String, Vec<String>)> = mounted
        .texts()
        .into_iter()
        .map(|(text, spans)| {
            let runs = spans
                .unwrap_or_default()
                .iter()
                .map(|span| text[span.range.start as usize..span.range.end as usize].to_string())
                .collect();
            (text, runs)
        })
        .collect();
    assert_eq!(
        colored,
        [
            (
                "value over none".to_string(),
                vec!["value".to_string(), "over".to_string()]
            ),
            ("vast".to_string(), vec!["vast".to_string()]),
        ]
    );
}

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

/// A block on a surface of its own, worked as a window works it.
struct Shown(telar::SurfaceCanvas);

impl Shown {
    fn new(props: CodeViewProps) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_clipboard(std::sync::Arc::new(ThreadClipboard));
        telar::set_locale(telar::locale_tag!("en"));
        let size = telar::Size::new(600.0, 400.0);
        let shown = Self(telar::SurfaceCanvas::new(size, || code_view(props)).unwrap());
        shown.0.resize(size);
        shown.settle();
        shown
    }

    fn settle(&self) {
        for _ in 0..3 {
            self.0.relayout_if_dirty();
        }
    }

    fn send(&self, event: &Event) {
        telar::backend::observe_pointer(event);
        self.0.dispatch_own(event);
        self.settle();
    }

    fn node(&self, role: Role, name: &str) -> telar::AccessNode {
        let heard = self.0.access_snapshot();
        let mut heard = heard.into_iter();
        heard
            .find(|node| node.role == role && node.name.contains(name))
            .unwrap_or_else(|| panic!("a {role:?} {name:?}"))
    }

    fn click(&self, (x, y): (f64, f64)) {
        self.send(&moved(x, y));
        self.send(&press(x, y));
        self.send(&release(x, y));
    }

    fn press_with_primary(&self, letter: &str) {
        let convention = self.0.with_entered(telar::keyboard_convention);
        let held = telar::ModifiersState::parse("Mod", convention).unwrap();
        let key = telar::Key::Char(letter.chars().next().unwrap());
        self.send(&telar::testing::key_with(key, held));
    }

    fn copied(&self) -> Option<String> {
        self.copied_content().map(|content| content.text)
    }

    fn copied_content(&self) -> Option<telar::ClipboardContent> {
        HELD.take()
    }
}

#[test]
fn all_of_the_code_selected_is_what_the_copy_button_copies() {
    let shown = Shown::new(
        CodeViewProps::props()
            .label("Snippet")
            .code("\tlet a;\r\n\n\tlet b;\n")
            .notes(vec![CodeNote::new(1, 2..5).message("unused")])
            .line_marks(vec![(3, LineMark::Added)])
            .title("a.rs")
            .build(),
    );
    shown.click(center(shown.node(Role::Button, "Copy").rect));
    let button = shown.copied().expect("the button copies");
    assert_eq!(button, "\tlet a;\n\n\tlet b;");

    let line = shown.node(Role::Label, "let b;").rect;
    shown.click((line.x as f64 + 40.0, line.y as f64 + 5.0));
    shown.press_with_primary("a");
    shown.press_with_primary("c");

    let selected = shown.copied_content().expect("the code is selected");
    assert_eq!(selected.text, button);
    let formatted = selected.formatted.expect("a selection says what it is");
    assert_eq!(
        formatted.html(),
        "<pre><code>\tlet a;\n\n\tlet b;</code></pre>"
    );
}

#[test]
fn a_line_a_checker_says_something_of_is_selected_without_its_number_its_sign_or_what_is_said() {
    let shown = Shown::new(
        CodeViewProps::props()
            .label("Snippet")
            .code("let a;\nlet b;\nlet c;")
            .notes(vec![CodeNote::new(1, 5..6).message("unused")])
            .line_marks(vec![(1, LineMark::Removed)])
            .build(),
    );
    let first = shown.node(Role::Label, "let a;").rect;
    let last = shown.node(Role::Label, "let b;").rect;
    let from = (first.x, first.y + 5.0);
    let to = (590.0, last.y + 5.0);

    shown.send(&moved(from.0, from.1));
    shown.send(&press(from.0, from.1));
    shown.send(&moved(to.0, to.1));
    shown.send(&release(to.0, to.1));
    shown.press_with_primary("c");

    assert_eq!(shown.copied().as_deref(), Some("let a;\nlet b;"));
}

#[test]
fn a_block_that_follows_its_end_shows_the_last_line_as_output_arrives_until_it_is_scrolled_away() {
    let output = signal(tall_code());
    let mut block = Mounted::placed(
        CodeViewProps::props()
            .label("Output")
            .code(output)
            .title("Terminal")
            .follow_end(true)
            .build(),
        |style| style.max_height(120.0),
    );
    let last = |block: &Mounted| block.items().last().unwrap().1;
    let count = |block: &Mounted| block.items().last().unwrap().2;
    assert_eq!(last(&block), count(&block), "it opens at its last line");

    output.update(|code| code.push_str("arrived\n"));
    block.settle();
    assert!(block.drawn().iter().any(|text| text == "arrived"));
    assert!(block.drawn().iter().any(|text| text == "Terminal"));

    block.wheel(0.0, 200.0);
    output.update(|code| code.push_str("later\n"));
    block.settle();
    assert!(!block.drawn().iter().any(|text| text == "later"));
}

#[test]
fn a_long_block_is_drawn_plain_at_once_and_colored_from_the_top_as_frames_pass() {
    let mut mounted = Mounted::new(
        CodeViewProps::props()
            .label("Snippet")
            .code("over\n".repeat(8))
            .language(CodeLanguage::Grammar(Grammar::new(Initials)))
            .line_numbers(false)
            .copyable(false)
            .build(),
    );
    assert_eq!(mounted.drawn().len(), 8);
    assert_eq!(drawn_runs(&mounted), ["over Operator"; 3]);

    telar::testing::settle_motion();
    mounted.settle();

    assert_eq!(drawn_runs(&mounted), ["over Operator"; 8]);
    assert!(!telar::motion::has_active());
}

fn output(written: impl telar::IntoReactive<String>) -> CodeViewProps {
    CodeViewProps::props()
        .label("Output")
        .code(written)
        .language(CodeLanguage::Grammar(Grammar::terminal()))
        .line_numbers(false)
        .build()
}

const BUILD: &str = "\u{1b}]0;a title\u{7}\u{1b}[1;31merror\u{1b}[0m: no \u{1b}[7mspace\u{1b}[27m\n\r\u{1b}[Kpart 1\r\u{1b}[Kpart 2\nsee \u{1b}]8;;https://example.com/e\u{1b}\\the docs\u{1b}]8;;\u{1b}\\\n";
const BUILD_WORDS: &str = "error: no space\npart 2\nsee the docs";

#[test]
fn a_program_s_output_is_drawn_in_its_styles_and_heard_and_copied_as_its_words() {
    let shown = Shown::new(output(BUILD));
    shown.click(center(shown.node(Role::Button, "Copy").rect));
    assert_eq!(shown.copied().as_deref(), Some(BUILD_WORDS));

    let mounted = Mounted::new(output(BUILD));
    assert_eq!(mounted.items().len(), 3, "a line rewritten is one line");
    let runs: Vec<(String, Span)> = mounted
        .texts()
        .into_iter()
        .flat_map(|(text, spans)| {
            let run = move |span: Span| {
                let words = &text[span.range.start as usize..span.range.end as usize];
                (words.to_string(), span)
            };
            spans.unwrap_or_default().into_iter().map(run)
        })
        .collect();
    let words: Vec<&str> = runs.iter().map(|(words, _)| words.as_str()).collect();
    assert_eq!(words, ["error", "space", "the docs"]);
    assert!(runs[0].1.over.font_weight.is_some() && runs[0].1.over.color.is_some());
    assert!(runs[1].1.fill.is_some(), "its ink is its ground");
    let link = telar::Destination::external("https://example.com/e").ok();
    assert_eq!(runs[2].1.link, link);
}

#[test]
fn an_output_that_grows_and_rewrites_itself_is_followed() {
    let written = signal(String::from("one\npart 1"));
    let mut mounted = Mounted::new(CodeViewProps {
        copyable: false,
        ..output(written.read_only())
    });
    written.update(|written| written.push_str("\r\u{1b}[32mpart 2\n\u{1b}["));
    mounted.settle();
    assert_eq!(mounted.drawn(), ["one", "part 2"]);
    written.update(|written| written.push_str("2A\u{1b}[31mONE"));
    mounted.settle();
    assert_eq!(mounted.drawn(), ["ONE", "part 2"]);
}

#[test]
fn every_color_of_a_terminal_reads_on_every_ground_in_either_mode_at_high_contrast() {
    use crate::display::code_view::listing::Look;
    use crate::display::code_view::terminal::{TerminalColor, TerminalStyle};
    use crate::display::code_view::terminal_look;

    let named = (0..16).map(TerminalColor::Named);
    let full = [[0; 3], [255; 3], [255, 0, 0], [128; 3], [0, 0, 160]].map(TerminalColor::Full);
    let colors: Vec<Option<TerminalColor>> = std::iter::once(None)
        .chain(named.chain(full).map(Some))
        .collect();
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for high in [false, true] {
            crate::test_support::fresh_layout_runtime();
            let mode = telar::register_mode(format!("{scheme:?}"), || {});
            telar::set_mode_scheme(&mode, scheme);
            telar::set_mode(&mode);
            telar::set_high_contrast_override(Some(high));
            let block = listing::row_ground(None, crate::shared::surface_alt());
            for index in 0..16 {
                let ratio = terminal_look::default_color(index).contrast_ratio(block);
                assert!(
                    ratio >= telar::BODY_TEXT_CONTRAST,
                    "{scheme:?} {index}: {ratio:.2}:1"
                );
            }
            let owed = match high {
                true => telar::ENHANCED_TEXT_CONTRAST,
                false => telar::BODY_TEXT_CONTRAST,
            };
            for (ink, ground) in colors
                .iter()
                .flat_map(|a| colors.iter().map(move |b| (*a, *b)))
            {
                for (inverse, faint) in [(false, false), (true, false), (false, true)] {
                    let style = TerminalStyle {
                        ink,
                        ground,
                        inverse,
                        faint,
                        ..TerminalStyle::default()
                    };
                    let span = style.span(0..1, block);
                    let ink = span
                        .over
                        .color
                        .expect("every run says its ink")
                        .solid_color();
                    let ratio = ink.contrast_ratio(span.fill.unwrap_or(block));
                    let most = span.fill.unwrap_or(block);
                    let reachable = most
                        .contrast_ratio(Color::BLACK)
                        .max(most.contrast_ratio(Color::WHITE));
                    assert!(
                        ratio >= owed.min(reachable) - 0.01,
                        "{scheme:?} high:{high} {style:?} at {ratio:.2}:1"
                    );
                }
            }
        }
    }
    telar::set_high_contrast_override(None);
}
