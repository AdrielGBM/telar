use telar::__markup::{MarkupCall, markup};
use telar::backend::{AppRuntime, LocalApp};
use telar::preview::{PreviewContext, PreviewEntry};
use telar::testing::{
    Scoped, center, hold, key_with, mount, named, press, release, route, secondary_click,
};
use telar::{
    AccessNode, App, Children, ComponentList, DrawCommand, Event, Key, LayoutError, LayoutItem,
    NamedKey, Rect, Role,
};
use telar_components::{ButtonProps, ContextMenuProps, ItemProps, button, context_menu, item};

use crate::WorkshopApp;
use crate::test_support::{control, settle};

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1000;
const TAB_LIMIT: usize = 60;

fn with_menu(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    context_menu(
        ContextMenuProps::props()
            .target(Children::one(|| {
                button(
                    ButtonProps::props()
                        .label("Press me")
                        .on_press(|_| {})
                        .build(),
                )
            }))
            .children(markup(|rows| {
                MarkupCall::call(rows, ItemProps::props().label("Copy").build(), item)
            }))
            .build(),
    )
}

struct Workshop {
    runtime: LocalApp<WorkshopApp>,
    tree: Scoped<ComponentList>,
}

impl Workshop {
    fn open() -> Self {
        telar::testing::install_test_face();
        let entries = vec![PreviewEntry::new(
            "fake--menu--target",
            "menu",
            "Target",
            with_menu,
        )];
        let runtime = LocalApp(WorkshopApp::new(entries));
        let tree = mount(|| runtime.0.root(), WIDTH, HEIGHT);
        let workshop = Self { runtime, tree };
        settle(&workshop.tree);
        workshop
    }

    fn nodes(&self) -> Vec<AccessNode> {
        self.runtime.access_snapshot(&self.tree.commands())
    }

    fn rect(&self, role: Role, name: &str) -> Rect {
        control(&self.nodes(), role, name).rect
    }

    fn send(&mut self, events: impl IntoIterator<Item = Event>) {
        for event in events {
            route(&mut self.tree, &event);
            settle(&self.tree);
        }
    }

    fn click(&mut self, role: Role, name: &str) {
        let (x, y) = center(self.rect(role, name));
        self.send([press(x, y), release(x, y)]);
    }

    fn secondary_click_at(&mut self, (x, y): (f64, f64)) {
        self.send(secondary_click(x, y));
    }

    fn key(&mut self, key: NamedKey) {
        self.send([named(key)]);
    }

    fn shows_row(&self, name: &str) -> bool {
        self.nodes()
            .iter()
            .any(|node| node.role == Role::MenuItem && node.name == name)
    }

    /// Whether the control the workshop's keyboard is on shows it: what a menu the workshop opened holds, while it is open.
    fn workshop_ring(&self) -> bool {
        let held = telar::focus::current().expect("the workshop's keyboard is somewhere");
        telar::focus::is_focus_visible(held)
    }

    /// How many focus rings are drawn in the theme the preview is drawn in.
    fn preview_rings(&self) -> usize {
        let band = telar::focus_ring().band;
        self.tree
            .commands()
            .iter()
            .filter(|command| match command {
                DrawCommand::Rect { style, .. } => style
                    .border
                    .is_some_and(|border| border.paint.solid_color() == band),
                _ => false,
            })
            .count()
    }

    /// A point on the stage around the preview's frame, which only the workshop's own menu answers.
    fn stage(&self) -> (f64, f64) {
        let button = self.rect(Role::Button, "Press me");
        let tools = self.rect(Role::Button, "More canvas tools");
        (
            f64::from(button.x + button.width / 2.0),
            f64::from(tools.y + tools.height + 8.0),
        )
    }

    fn focused(&self, role: Role, name: &str) -> bool {
        control(&self.nodes(), role, name).focused
    }

    fn tab_to(&mut self, role: Role, name: &str) {
        for _ in 0..TAB_LIMIT {
            if self.focused(role.clone(), name) {
                return;
            }
            self.key(NamedKey::Tab);
        }
        panic!("Tab never reached {name:?}");
    }

    /// Tab out of the canvas and Shift+Tab back onto the preview's button, then the context-menu key: the preview's menu, with its ring.
    fn open_the_preview_s_menu_from_the_keyboard(&mut self) {
        self.click(Role::Button, "Press me");
        self.key(NamedKey::Tab);
        assert!(
            !self.focused(Role::Button, "Press me"),
            "Tab left the canvas"
        );
        self.send([key_with(Key::Named(NamedKey::Tab), hold(true, false))]);
        assert!(
            self.focused(Role::Button, "Press me"),
            "Shift+Tab came back"
        );
        self.key(NamedKey::ContextMenu);
        assert!(self.shows_row("Copy"), "the preview's menu opened");
        assert!(
            self.preview_rings() > 0,
            "the preview's menu shows its ring"
        );
    }

    /// Tab onto the previews, then the context-menu key: the sidebar's menu, with its ring.
    fn open_the_sidebar_s_menu_from_the_keyboard(&mut self) {
        self.click(Role::Button, "Press me");
        self.tab_to(Role::Tree, "Previews");
        self.key(NamedKey::ContextMenu);
        assert!(self.shows_row("Copy link"), "the sidebar's menu opened");
        assert!(self.workshop_ring(), "the sidebar's menu shows its ring");
    }
}

/// A press on a control inside a preview is the pointer's, inside the canvas and out: a menu then opened and closed with the pointer, the workshop's own or the preview's, shows no ring, and neither does the preview's button the keyboard goes back to.
#[test]
fn menus_opened_with_the_pointer_after_a_press_in_the_canvas_show_no_ring() {
    let mut workshop = Workshop::open();
    workshop.click(Role::Button, "Press me");

    let stage = workshop.stage();
    workshop.secondary_click_at(stage);
    assert!(workshop.shows_row("Remount"), "the stage's menu opened");
    assert!(!workshop.workshop_ring(), "the stage's menu");
    workshop.click(Role::MenuItem, "Copy link");
    assert!(
        !workshop.shows_row("Remount"),
        "a pick closed the stage's menu"
    );
    assert_eq!(workshop.preview_rings(), 0, "the preview's button");

    let target = center(workshop.rect(Role::Button, "Press me"));
    workshop.secondary_click_at(target);
    assert!(workshop.shows_row("Copy"), "the preview's menu opened");
    assert_eq!(workshop.preview_rings(), 0, "the preview's menu");
    workshop.click(Role::MenuItem, "Copy");
    assert!(
        !workshop.shows_row("Copy"),
        "a pick closed the preview's menu"
    );

    workshop.click(Role::Button, "Press me");
    let row = center(workshop.rect(Role::TreeItem, "Target"));
    workshop.secondary_click_at(row);
    assert!(workshop.shows_row("Copy link"), "the sidebar's menu opened");
    assert!(!workshop.workshop_ring(), "the sidebar's menu");
}

/// Keyboard all the way through: a menu the context-menu key opened, the preview's or the sidebar's, shows its ring, and Escape gives the keyboard back ring and all.
#[test]
fn menus_opened_and_closed_from_the_keyboard_show_their_ring() {
    let mut workshop = Workshop::open();
    workshop.open_the_preview_s_menu_from_the_keyboard();
    workshop.key(NamedKey::Escape);
    assert!(
        !workshop.shows_row("Copy"),
        "Escape closed the preview's menu"
    );
    assert!(workshop.focused(Role::Button, "Press me"));
    assert!(workshop.preview_rings() > 0, "the preview's button");

    workshop.open_the_sidebar_s_menu_from_the_keyboard();
    workshop.key(NamedKey::Escape);
    assert!(
        !workshop.shows_row("Copy link"),
        "Escape closed the sidebar's menu"
    );
    assert!(workshop.workshop_ring(), "the previews");
}

/// A row picked with the pointer from a menu the keyboard opened, inside the canvas or out, gives the keyboard back as the press left it: without a ring, though the menu's layer took the press.
#[test]
fn a_pick_with_the_pointer_from_a_menu_the_keyboard_opened_leaves_no_ring() {
    let mut workshop = Workshop::open();
    workshop.open_the_preview_s_menu_from_the_keyboard();
    workshop.click(Role::MenuItem, "Copy");
    assert!(
        !workshop.shows_row("Copy"),
        "the pick closed the preview's menu"
    );
    assert!(workshop.focused(Role::Button, "Press me"));
    assert_eq!(workshop.preview_rings(), 0, "the preview's button");

    workshop.open_the_sidebar_s_menu_from_the_keyboard();
    workshop.click(Role::MenuItem, "Copy link");
    assert!(
        !workshop.shows_row("Copy link"),
        "the pick closed the sidebar's menu"
    );
    assert!(!workshop.workshop_ring(), "the previews");
}
