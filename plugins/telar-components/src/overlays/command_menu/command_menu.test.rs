use crate::{
    CommandMenuProps, CommandMenuTokens, GroupProps, ItemProps, NoKey, Rows, SeparatorProps,
    command_menu, group, item, separator,
};
use telar::__markup::{Markup, MarkupCall, markup};
use telar::testing::{key_with, route};
use telar::{
    AccessNode, AvailableSpace, BorderRadius, Color, ComponentList, ControlSize, DrawCommand,
    Handler, Key, LayoutStyle, Paint, Rect, RectStyle, RwSignal, ShapeStyle, ThemeExtensions,
    ThemeTokens, compute_layout, focus, focus::Role, inspect, new_container, relayout_if_dirty,
    signal,
};

fn rows() -> Rows<NoKey> {
    crate::test_support::menu_items(&["Open file", "Save", "About"])
}

/// An open command menu, in a window of its own.
struct Mounted {
    tree: ComponentList,
}

impl Mounted {
    fn opened() -> Self {
        Self::opened_over(rows())
    }

    fn opened_over(rows: Rows<NoKey>) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::testing::reset_keyboard();
        focus::clear();
        let open: RwSignal<bool> = signal(false);
        let menu = command_menu(
            CommandMenuProps::props()
                .label("Commands")
                .open(open)
                .children(rows)
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(800.0).height(600.0),
            &[menu.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
        let mut mounted = Self {
            tree: ComponentList::new(menu),
        };
        mounted.settle();
        open.set(true);
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        telar::testing::settle_motion();
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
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

    fn field(&self) -> AccessNode {
        self.nodes()
            .into_iter()
            .find(|node| node.role == Role::TextInput && node.focused)
            .expect("the field holds the keyboard")
    }

    fn menu(&self) -> Option<AccessNode> {
        self.nodes()
            .into_iter()
            .find(|node| node.role == Role::Menu)
    }
}

/// The field names the menu of rows as the one it controls, so a reader knows where the row it points at is; while nothing matches there is no menu, and the field names none and points at nothing until something matches again.
#[test]
fn the_field_names_the_menu_it_controls_while_there_is_one() {
    let mut mounted = Mounted::opened();
    let menu = mounted.menu().expect("the rows are one menu");
    assert_eq!(mounted.field().controls, menu.id);

    mounted.type_text("qqq");
    assert!(mounted.menu().is_none());
    assert_eq!(mounted.field().controls, None);
    assert_eq!(mounted.field().active_descendant, None);

    for _ in 0..3 {
        route(
            &mut mounted.tree,
            &telar::testing::named(telar::NamedKey::Backspace),
        );
        mounted.settle();
    }
    let menu = mounted.menu().expect("the menu is back");
    assert_eq!(mounted.field().controls, menu.id);
    assert!(mounted.field().active_descendant.is_some());
}

/// The arrows walk the rows from the field, which keeps the keyboard: the field keeps its ring and points a reader at the row the cursor is on, and that row wears the cursor's highlight rather than a ring of its own.
#[test]
fn the_field_keeps_the_ring_while_the_arrows_walk_the_rows() {
    let mut mounted = Mounted::opened();
    route(
        &mut mounted.tree,
        &telar::testing::named(telar::NamedKey::ArrowDown),
    );
    mounted.settle();
    crate::test_support::assert_walked_from_beside(
        &mounted.tree,
        Role::TextInput,
        Role::MenuItem,
        "Save",
    );
}

/// The pointer resting on a row puts the cursor there without a ring on any row.
#[test]
fn the_pointer_resting_on_a_row_rings_no_row() {
    let mut mounted = Mounted::opened();
    let about = mounted
        .nodes()
        .into_iter()
        .find(|node| node.role == Role::MenuItem && node.name == "About")
        .expect("the row is shown");
    let (x, y) = telar::testing::center(about.rect);
    route(&mut mounted.tree, &telar::testing::moved(x, y));
    mounted.settle();
    assert_eq!(mounted.field().active_descendant, about.id);
    assert_eq!(
        crate::test_support::ringed_rows(&mounted.tree, Role::MenuItem),
        Vec::<String>::new()
    );
}

#[derive(Clone)]
struct Themed {
    menus: Option<CommandMenuTokens>,
}

impl ThemeTokens for Themed {
    fn radius(&self) -> f32 {
        4.0
    }
    fn register_extensions(&self, extensions: &mut ThemeExtensions) {
        if let Some(menus) = self.menus {
            extensions.insert(menus);
        }
    }
}

/// An open command menu's card, as it is drawn and as it is painted.
fn card(style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>) -> (Rect, RectStyle) {
    crate::test_support::fresh_layout_runtime();
    let open = signal(false);
    let props = CommandMenuProps::props()
        .label("Commands")
        .open(open)
        .children(rows());
    let props = props.maybe_style(style);
    let tree = telar::testing::scoped(|| {
        let menu = command_menu(props.build()).unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(800.0).height(600.0),
            &[menu.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
        ComponentList::new(menu)
    });
    let _ = tree.commands();
    open.set(true);
    telar::testing::settle_motion();
    relayout_if_dirty();
    let _ = tree.commands();
    relayout_if_dirty();
    let rect = inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Dialog)
        .expect("the command menu is drawn")
        .rect;
    let style = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Rect { rect: at, style } if *at == rect => Some(**style),
            _ => None,
        })
        .expect("the command menu is painted");
    (rect, style)
}

#[test]
fn the_card_takes_the_dialog_corner_and_the_token_width_until_its_tokens_name_their_own() {
    telar::set_theme(Themed { menus: None });
    let (rect, style) = card(None);
    assert_eq!(
        style.radius,
        BorderRadius::all(Themed { menus: None }.radius_dialog())
    );
    assert_eq!(
        rect.width,
        CommandMenuTokens::default().width(ControlSize::Regular)
    );

    telar::set_theme(Themed {
        menus: Some(CommandMenuTokens {
            radius: Some(5.0),
            width: Some(300.0),
            ..CommandMenuTokens::default()
        }),
    });
    let green = Color::rgba(0.1, 0.6, 0.2, 1.0);
    let (rect, style) = card(Some(Handler::from(
        move |style: RectStyle, _: telar::Rect| style.with_fill(green),
    )));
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
    telar::set_theme(Themed { menus: None });
    let (rect, _) = card(None);
    assert_eq!(
        rect.y,
        CommandMenuTokens::current().inset_top(ControlSize::Regular)
    );
    assert!(rect.y > 0.0);

    telar::set_theme(Themed {
        menus: Some(CommandMenuTokens {
            inset_top: Some(40.0),
            ..CommandMenuTokens::default()
        }),
    });
    let (rect, _) = card(None);
    assert_eq!(rect.y, 40.0);
}

/// Every opening runs `on_open` once, before the rows are built, and `on_close` once as it ends, whether the person closed it or the app wrote false to its `open`.
#[test]
fn each_opening_of_a_command_menu_is_told_once_whoever_opens_and_closes_it() {
    crate::test_support::fresh_layout_runtime();
    telar::set_locale(telar::locale_tag!("en"));
    telar::testing::reset_keyboard();
    focus::clear();
    let told = crate::test_support::Told::default();
    let open: RwSignal<bool> = signal(false);
    let tree = telar::testing::scoped(|| {
        let menu = command_menu(
            CommandMenuProps::props()
                .label("Commands")
                .open(open)
                .on_open(told.on_open())
                .on_close(told.on_close())
                .children(rows())
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(800.0).height(600.0),
            &[menu.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
        ComponentList::new(menu)
    });
    let settle = || {
        telar::testing::settle_motion();
        relayout_if_dirty();
        let _ = tree.commands();
        relayout_if_dirty();
    };
    settle();
    assert!(told.so_far().is_empty(), "nothing is told while it is shut");

    open.set(true);
    settle();
    assert_eq!(told.so_far(), ["open"]);

    open.set(false);
    settle();
    assert_eq!(told.so_far(), ["open", "close"], "the app closed it");

    open.set(true);
    settle();
    assert!(telar::dismiss_top(telar::CloseCause::Escape));
    settle();
    assert!(!open.peek(), "the person closed it");
    assert_eq!(told.so_far(), ["open", "close", "open", "close"]);
}

type Sink = <Rows<NoKey> as Markup>::Sink;

fn row(rows: &mut Sink, label: &'static str, keywords: &[&str]) -> Result<(), telar::LayoutError> {
    let keywords: Vec<String> = keywords.iter().map(|word| word.to_string()).collect();
    let row = ItemProps::props().label(label).keywords(keywords).build();
    MarkupCall::call(rows, row, item)
}

fn grouped(
    rows: &mut Sink,
    label: &'static str,
    held: impl Fn(&mut Sink) -> Result<(), telar::LayoutError> + 'static,
) -> Result<(), telar::LayoutError> {
    let held = GroupProps::props()
        .label(label)
        .children(markup(held))
        .build();
    MarkupCall::call(rows, held, group::<NoKey>)
}

/// Rows a search for "button" finds all but one of: by letters spread over a label, by a keyword, by a word inside a label, by how a label starts, and by a group's name.
fn searched_rows() -> Rows<NoKey> {
    markup(|rows| {
        grouped(rows, "Navigation", |rows| {
            row(rows, "Go home", &["button"])?;
            row(rows, "Bluntest option", &[])?;
            row(rows, "Go back", &[])
        })?;
        MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
        grouped(rows, "Inputs", |rows| {
            row(rows, "Icon button", &[])?;
            row(rows, "Button", &[])?;
            row(rows, "Button group", &[])
        })?;
        MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
        grouped(rows, "Buttons", |rows| row(rows, "Icon", &[]))?;
        MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
        row(rows, "Press a button", &[])
    })
}

impl Mounted {
    fn menu_rows(&self) -> Vec<AccessNode> {
        let mut nodes = self.nodes();
        nodes.retain(|node| node.role == Role::MenuItem);
        nodes
    }

    fn row_names(&self) -> Vec<String> {
        self.menu_rows().into_iter().map(|row| row.name).collect()
    }

    /// The headings drawn, from the top.
    fn headings(&self) -> Vec<String> {
        let drawn = telar::testing::texts(&self.tree);
        drawn
            .into_iter()
            .filter(|text| ["Navigation", "Inputs", "Buttons"].contains(&text.as_str()))
            .collect()
    }
}

/// The best match comes first, among the rows of a group and among the groups, a match of a label before one of a keyword and that before one of a group's name; rows matched alike stay as written, and the rows in no group stand as one more group.
#[test]
fn what_is_typed_puts_the_best_match_first() {
    let mut mounted = Mounted::opened_over(searched_rows());
    assert_eq!(mounted.row_names()[0], "Go home", "as written until then");
    mounted.type_text("button");
    assert_eq!(
        mounted.row_names(),
        [
            "Button",
            "Button group",
            "Icon button",
            "Press a button",
            "Bluntest option",
            "Go home",
            "Icon",
        ]
    );
    assert_eq!(mounted.headings(), ["Inputs", "Navigation", "Buttons"]);
}

/// The cursor starts on the best match, which is what Enter then runs, and a reader hears where each row stands as it is shown.
#[test]
fn the_cursor_and_a_reader_s_count_follow_the_order_shown() {
    let mut mounted = Mounted::opened_over(searched_rows());
    mounted.type_text("button");
    let rows = mounted.menu_rows();
    assert_eq!(mounted.field().active_descendant, rows[0].id);
    let counted: Vec<_> = rows[..3]
        .iter()
        .map(|row| {
            let at = row.position.expect("a row of a menu is counted");
            (at.position.get(), at.size.map(|size| size.get()))
        })
        .collect();
    assert_eq!(counted, [(1, Some(3)), (2, Some(3)), (3, Some(3))]);
}
