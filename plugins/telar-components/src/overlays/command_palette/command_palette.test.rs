use std::rc::Rc;

use crate::overlays::command_palette::palette_body::VISIBLE_ROWS;
use crate::shared::row_height;
use crate::{Command, CommandPaletteProps, CommandPaletteTokens, command_palette};
use telar::testing::{key_with, named, route};
use telar::{
    AccessNode, AvailableSpace, BorderRadius, Chord, Color, ComponentList, ControlSize,
    DrawCommand, Key, LayoutStyle, NamedKey, Paint, Rect, RectStyle, RwSignal, ShapeStyle,
    SurfaceAmendment, ThemeExtensions, ThemeTokens, compute_layout, focus, focus::Role, inspect,
    new_container, relayout_if_dirty, signal,
};

fn catalog() -> Vec<Command> {
    vec![
        Command::new("open", "Open file")
            .in_group("File")
            .with_shortcut(Chord::new(Key::Char('o')).with_primary()),
        Command::new("save", "Save")
            .in_group("File")
            .with_shortcut(Chord::new(Key::Char('s')).with_primary()),
        Command::new("theme", "Toggle dark mode")
            .in_group("View")
            .with_keywords(["theme", "appearance"]),
        Command::new("zoom", "Zoom in")
            .in_group("View")
            .disabled(true),
        Command::new("about", "About"),
    ]
}

fn numbered(count: usize) -> Vec<Command> {
    (0..count)
        .map(|i| Command::new(format!("c{i}"), format!("Command {i}")))
        .collect()
}

fn bottom(rect: Rect) -> f32 {
    rect.y + rect.height
}

/// An open palette, in a window of its own.
struct Mounted {
    tree: ComponentList,
}

impl Mounted {
    fn opened() -> Self {
        Self::in_size(catalog(), 800.0, 600.0)
    }

    fn in_size(commands: Vec<Command>, width: f32, height: f32) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::testing::reset_keyboard();
        focus::clear();
        let open: RwSignal<bool> = signal(false);
        let palette = command_palette(
            CommandPaletteProps::props()
                .control(open)
                .commands(commands)
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(width).height(height),
            &[palette.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(width),
            AvailableSpace::Definite(height),
        )
        .unwrap();
        let mut mounted = Self {
            tree: ComponentList::new(palette),
        };
        mounted.settle();
        open.set(true);
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
    }

    fn key(&mut self, key: NamedKey) {
        route(&mut self.tree, &named(key));
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            route(&mut self.tree, &key_with(Key::Char(c), Default::default()));
            self.settle();
        }
    }

    fn nodes(&self) -> Vec<AccessNode> {
        inspect::snapshot(&self.tree.commands())
    }

    fn rect_of(&self, role: Role, name: Option<&str>) -> Rect {
        self.nodes()
            .into_iter()
            .find(|node| node.role == role && name.is_none_or(|name| node.name == name))
            .unwrap_or_else(|| panic!("a {role:?} named {name:?} is drawn"))
            .rect
    }

    /// The name of the row the focused field points a reader at.
    fn pointed(&self) -> Option<String> {
        let nodes = self.nodes();
        let field = nodes
            .iter()
            .find(|node| node.role == Role::TextInput && node.focused)?;
        let row = field.active_descendant?;
        nodes
            .iter()
            .find(|node| node.id == Some(row))
            .map(|node| node.name.clone())
    }
}

#[test]
fn a_reader_is_pointed_at_the_row_the_cursor_is_on() {
    let mut mounted = Mounted::opened();
    let first = mounted.pointed().expect("the field points at a row");
    assert!(first.starts_with("Open file"), "{first}");
    mounted.key(NamedKey::ArrowDown);
    let second = mounted.pointed().expect("and follows the cursor");
    assert!(second.starts_with("Save"), "{second}");
}

/// The field names the list of results as the one it controls, so a reader knows where the row it points at is, and the document can find that row there.
#[test]
fn the_field_names_the_list_of_results_it_controls() {
    let mounted = Mounted::opened();
    let nodes = mounted.nodes();
    let field = nodes
        .iter()
        .find(|node| node.role == Role::TextInput && node.focused)
        .expect("the field holds the keyboard");
    let list = nodes
        .iter()
        .find(|node| node.role == Role::ListBox)
        .expect("the results are one list");
    assert_eq!(field.controls, list.id);
}

#[test]
fn with_nothing_matching_the_field_points_at_no_list_until_something_matches_again() {
    let mut mounted = Mounted::opened();
    mounted.type_text("qqq");
    let field = |mounted: &Mounted| {
        mounted
            .nodes()
            .into_iter()
            .find(|node| node.role == Role::TextInput && node.focused)
            .expect("the field keeps the keyboard")
    };
    let empty = field(&mounted);
    assert_eq!(empty.controls, None);
    assert_eq!(empty.active_descendant, None);
    assert!(
        mounted
            .nodes()
            .iter()
            .all(|node| node.role != Role::ListBox)
    );

    mounted.key(NamedKey::Backspace);
    mounted.key(NamedKey::Backspace);
    mounted.key(NamedKey::Backspace);
    assert!(
        mounted
            .nodes()
            .iter()
            .any(|node| node.role == Role::ListBox)
    );
    assert!(field(&mounted).controls.is_some());
    assert!(
        mounted
            .pointed()
            .is_some_and(|row| row.starts_with("Open file"))
    );
}

#[test]
fn a_reader_hears_each_row_with_its_shortcut_and_is_told_its_keys() {
    let mounted = Mounted::opened();
    let rows: Vec<(String, Option<String>)> = mounted
        .nodes()
        .into_iter()
        .filter(|node| node.role == Role::Option)
        .map(|node| (node.name, node.keyboard_shortcut))
        .collect();
    let expected = [
        ("Open file, Ctrl+O", Some("Control+O")),
        ("Save, Ctrl+S", Some("Control+S")),
        ("Toggle dark mode", None),
        ("Zoom in", None),
        ("About", None),
    ]
    .map(|(name, keys)| (name.to_owned(), keys.map(str::to_owned)));
    assert_eq!(rows, expected);
}

#[test]
fn only_the_rows_in_view_are_built_and_the_cursor_s_row_is_built_as_it_moves_there() {
    let mut mounted = Mounted::in_size(numbered(40), 800.0, 600.0);
    let built = |mounted: &Mounted| {
        mounted
            .nodes()
            .into_iter()
            .filter(|node| node.role == Role::Option)
            .count()
    };
    assert!(built(&mounted) < 40, "{}", built(&mounted));
    mounted.key(NamedKey::ArrowUp);
    assert_eq!(mounted.pointed().as_deref(), Some("Command 39"));
    assert!(built(&mounted) < 40, "{}", built(&mounted));
}

#[test]
fn a_short_list_is_as_tall_as_its_rows() {
    let mounted = Mounted::opened();
    assert_eq!(
        mounted.rect_of(Role::ListBox, None).height,
        7.0 * row_height(ControlSize::Regular)
    );
}

/// Eight rows under a field, below the offset the palette keeps from the top, are more than a short window holds: the list used to run out of the bottom of the surface.
#[test]
fn in_a_short_window_the_list_gives_up_rows_to_fit_and_keeps_the_cursor_in_view() {
    let height = 300.0;
    let mut mounted = Mounted::in_size(numbered(40), 800.0, height);
    let card = mounted.rect_of(Role::Dialog, None);
    let list = mounted.rect_of(Role::ListBox, None);
    assert!(bottom(card) <= height, "the palette fits: {card:?}");
    assert!(
        list.height < VISIBLE_ROWS as f32 * row_height(ControlSize::Regular),
        "the list gave up rows: {list:?}"
    );
    assert!(
        list.height >= row_height(ControlSize::Regular),
        "and still shows some: {list:?}"
    );

    mounted.key(NamedKey::ArrowUp);
    let last = mounted.rect_of(Role::Option, Some("Command 39"));
    assert!(
        last.y >= list.y - 0.5 && bottom(last) <= bottom(list) + 0.5,
        "the cursor's row is in view: {last:?} in {list:?}"
    );
}

#[test]
fn in_a_narrow_window_the_palette_stays_inside_it() {
    for width in [200.0, 320.0, 480.0] {
        let mounted = Mounted::in_size(numbered(40), width, 600.0);
        let card = mounted.rect_of(Role::Dialog, None);
        assert!(
            card.x >= 0.0 && card.x + card.width <= width,
            "inside {width}: {card:?}"
        );
        let field = mounted.rect_of(Role::TextInput, None);
        assert!(
            field.x >= card.x && field.x + field.width <= card.x + card.width + 0.5,
            "the field stays in the palette at {width}: {field:?} in {card:?}"
        );
    }
}

#[derive(Clone)]
struct Themed {
    palettes: Option<CommandPaletteTokens>,
}

impl ThemeTokens for Themed {
    fn radius(&self) -> f32 {
        4.0
    }
    fn register_extensions(&self, extensions: &mut ThemeExtensions) {
        if let Some(palettes) = self.palettes {
            extensions.insert(palettes);
        }
    }
}

/// An open palette's card, as it is drawn and as it is painted.
fn card(style: Option<SurfaceAmendment>) -> (Rect, RectStyle) {
    crate::test_support::fresh_layout_runtime();
    let open = signal(false);
    let props = CommandPaletteProps::props()
        .control(open)
        .commands(catalog());
    let props = match style {
        Some(style) => props.style(style),
        None => props,
    };
    let tree = telar::testing::scoped(|| {
        let palette = command_palette(props.build()).unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(800.0).height(600.0),
            &[palette.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
        ComponentList::new(palette)
    });
    let _ = tree.commands();
    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    relayout_if_dirty();
    let rect = inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Dialog)
        .expect("the palette is drawn")
        .rect;
    let style = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Rect { rect: at, style } if *at == rect => Some(**style),
            _ => None,
        })
        .expect("the palette is painted");
    (rect, style)
}

#[test]
fn the_card_takes_the_dialog_corner_and_the_token_width_until_the_palette_tokens_name_their_own() {
    telar::set_theme(Themed { palettes: None });
    let (rect, style) = card(None);
    assert_eq!(
        style.radius,
        BorderRadius::all(Themed { palettes: None }.radius_dialog())
    );
    assert_eq!(
        rect.width,
        CommandPaletteTokens::default().width(ControlSize::Regular)
    );

    telar::set_theme(Themed {
        palettes: Some(CommandPaletteTokens {
            radius: Some(5.0),
            width: Some(300.0),
            ..CommandPaletteTokens::default()
        }),
    });
    let green = Color::rgba(0.1, 0.6, 0.2, 1.0);
    let (rect, style) = card(Some(Rc::new(move |style: RectStyle| {
        style.with_fill(green)
    })));
    assert_eq!(style.radius, BorderRadius::all(5.0));
    assert_eq!(rect.width, 300.0);
    assert_eq!(
        style.fill,
        Some(Paint::Solid(green)),
        "the caller's amendment comes last"
    );
}

#[test]
fn the_card_stands_the_token_inset_below_the_top_of_the_window() {
    telar::set_theme(Themed { palettes: None });
    let (rect, _) = card(None);
    assert_eq!(
        rect.y,
        CommandPaletteTokens::current().inset_top(ControlSize::Regular)
    );
    assert!(rect.y > 0.0);

    telar::set_theme(Themed {
        palettes: Some(CommandPaletteTokens {
            inset_top: Some(40.0),
            ..CommandPaletteTokens::default()
        }),
    });
    let (rect, _) = card(None);
    assert_eq!(rect.y, 40.0);
}
