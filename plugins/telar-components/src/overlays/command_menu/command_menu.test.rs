use std::rc::Rc;

use crate::{CommandMenuProps, CommandMenuTokens, ItemProps, command_menu, item};
use telar::testing::{key_with, route};
use telar::{
    AccessNode, AvailableSpace, BorderRadius, Children, Color, ComponentList, ControlSize,
    DrawCommand, Key, LayoutStyle, Paint, Rect, RectStyle, RwSignal, ShapeStyle, SurfaceAmendment,
    ThemeExtensions, ThemeTokens, compute_layout, focus, focus::Role, inspect, new_container,
    relayout_if_dirty, signal,
};

fn rows() -> Children {
    Children::new(|| {
        ["Open file", "Save", "About"]
            .into_iter()
            .map(|label| item(ItemProps::props().label(label).build()))
            .collect()
    })
}

/// An open command menu, in a window of its own.
struct Mounted {
    tree: ComponentList,
}

impl Mounted {
    fn opened() -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::testing::reset_keyboard();
        focus::clear();
        let open: RwSignal<bool> = signal(false);
        let menu = command_menu(
            CommandMenuProps::props()
                .control(open)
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
        let mut mounted = Self {
            tree: ComponentList::new(menu),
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
fn card(style: Option<SurfaceAmendment>) -> (Rect, RectStyle) {
    crate::test_support::fresh_layout_runtime();
    let open = signal(false);
    let props = CommandMenuProps::props().control(open).children(rows());
    let props = match style {
        Some(style) => props.style(style),
        None => props,
    };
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
