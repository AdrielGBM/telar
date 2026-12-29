use std::cell::Cell;
use std::rc::Rc;

use telar::focus::FocusId;
use telar::testing::{Scoped, key_with, named, play_motion, press, release, route, settle_motion};
use telar::{
    AccessId, AccessNode, Children, ComponentList, Event, Key, ModifiersState, NamedKey, PressAway,
    Rect, Role, RwSignal, SurfaceConventions, Value, relayout_if_dirty, signal, use_theme_tokens,
};

use crate::drawer_swipe_test::{Hand, Pace, hold, let_go, swipe};
use crate::test_support::scrim_opacity;
use crate::{
    ButtonProps, CheckboxProps, DialogForm, DialogKind, DialogProps, DrawerProps, TextInputProps,
    button, checkbox, dialog, drawer, text_input,
};

/// A phone held upright: narrower than the theme's breakpoint.
const NARROW: (u32, u32) = (360, 640);
/// A desktop window: wider than the theme's breakpoint.
const WIDE: (u32, u32) = (800, 600);

fn labelled(label: &'static str) -> Children {
    Children::one(move || button(ButtonProps::props().label(label).build()))
}

/// The "Export" dialog a test opens: a choice of background and the footer that answers it, opened from an "Export…" button, standing as a drawer when narrow where `narrow` says.
fn export(narrow: bool) -> DialogProps {
    DialogProps {
        children: Children::one(|| {
            checkbox(
                CheckboxProps::props()
                    .label("Transparent background")
                    .build(),
            )
        }),
        ..named_export(narrow)
    }
}

/// The "Export" dialog with a field to name the file in place of its choice.
fn named_export(narrow: bool) -> DialogProps {
    DialogProps::props()
        .title("Export")
        .narrow_form(match narrow {
            true => DialogForm::Drawer,
            false => DialogForm::Centered,
        })
        .trigger(labelled("Export…"))
        .children(Children::one(|| {
            text_input(TextInputProps::props().label("File name").build())
        }))
        .footer(labelled("Save"))
        .build()
}

/// A dialog mounted on a window of `size`, opened from its trigger by a press, and left until its entrance has played.
struct Mounted {
    tree: Scoped<ComponentList>,
    open: RwSignal<bool>,
    size: (u32, u32),
    trigger: FocusId,
    opened: Rc<Cell<u32>>,
    closed: Rc<Cell<u32>>,
}

impl Mounted {
    fn opened(props: DialogProps, size: (u32, u32)) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::testing::reset_keyboard();
        let open = signal(false);
        let (opened, closed): (Rc<Cell<u32>>, Rc<Cell<u32>>) = Default::default();
        let tree = {
            let (opened, closed) = (Rc::clone(&opened), Rc::clone(&closed));
            telar::testing::mount(
                move || {
                    let (opened, closed) = (Rc::clone(&opened), Rc::clone(&closed));
                    dialog(DialogProps {
                        open: Some(open.into()),
                        on_opened: Some(telar::Handler::from(move || opened.set(opened.get() + 1))),
                        on_close: Some(telar::Handler::from(move || closed.set(closed.get() + 1))),
                        ..props
                    })
                    .expect("the dialog builds")
                },
                size.0,
                size.1,
            )
        };
        relayout_if_dirty();
        let _ = tree.commands();
        let trigger = telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::Button)
            .expect("the trigger")
            .id;
        let mut mounted = Self {
            tree,
            open,
            size,
            trigger,
            opened,
            closed,
        };
        mounted.reopen();
        mounted
    }

    /// Presses the trigger and lets the entrance play.
    fn reopen(&mut self) {
        let (x, y) = self.center_of(Role::Button, "Export…");
        self.send(&[press(x, y), release(x, y)]);
        settle_motion();
        self.settle();
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn send(&mut self, events: &[Event]) {
        for event in events {
            route(&mut self.tree, event);
            self.settle();
        }
    }

    fn nodes(&self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn node(&self, role: Role, name: &str) -> Option<AccessNode> {
        self.nodes()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
    }

    fn center_of(&self, role: Role, name: &str) -> (f32, f32) {
        let rect = self
            .node(role.clone(), name)
            .unwrap_or_else(|| panic!("a {role:?} called {name}"))
            .rect;
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    fn dialog(&self) -> Option<Rect> {
        self.nodes()
            .into_iter()
            .find(|node| matches!(node.role, Role::Dialog | Role::AlertDialog))
            .map(|node| node.rect)
    }

    /// Whether the dialog stands as a drawer below: across the whole window, its bottom on the window's bottom edge, over a scrim.
    fn on_drawer(&self) -> bool {
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        self.dialog().is_some_and(|rect| {
            rect.x.abs() < 0.5
                && (rect.width - width).abs() < 0.5
                && (rect.y + rect.height - height).abs() < 0.5
        }) && scrim_opacity(&self.tree) > 0.0
    }

    /// Whether the dialog stands centered over the page: narrower than the window and as far from its left edge as from its right, over a scrim.
    fn centered(&self) -> bool {
        let width = self.size.0 as f32;
        self.dialog().is_some_and(|rect| {
            rect.width < width && (rect.x - (width - rect.x - rect.width)).abs() < 1.0
        }) && scrim_opacity(&self.tree) > 0.0
    }

    fn resize(&mut self, size: (u32, u32)) {
        self.size = size;
        telar::backend::set_surface_size(telar::Size::new(size.0 as f32, size.1 as f32));
        telar::batch(|| {
            self.tree.on_event(&Event::WindowResized {
                width: size.0,
                height: size.1,
            })
        });
        self.settle();
    }

    fn resize_settled(&mut self, size: (u32, u32)) {
        self.resize(size);
        settle_motion();
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        let typed: Vec<Event> = text
            .chars()
            .map(|c| key_with(Key::Char(c), ModifiersState::default()))
            .collect();
        self.send(&typed);
    }

    /// A slow mouse swipe from the dialog's title down by as far as the window is tall.
    fn swipe_down(&mut self) {
        let from = self.center_of(Role::Heading(telar::HeadingLevel::Two), "Export");
        swipe(
            &mut self.tree,
            Hand::Mouse,
            from,
            (0.0, self.size.1 as f32),
            Pace::Slow,
        );
        settle_motion();
        self.settle();
    }

    /// A press on the scrim at the top of the window, above the dialog in either form.
    fn press_scrim(&mut self) {
        let x = self.size.0 as f32 / 2.0;
        self.send(&[press(x, 8.0), release(x, 8.0)]);
        settle_motion();
        self.settle();
    }
}

#[test]
fn told_to_on_a_narrow_surface_a_dialog_stands_as_a_drawer_below() {
    let mounted = Mounted::opened(export(true), NARROW);
    assert!(mounted.on_drawer(), "{:?}", mounted.dialog());
    assert_eq!(scrim_opacity(&mounted.tree), 1.0, "the page fully dimmed");
    for (role, name) in [
        (Role::Heading(telar::HeadingLevel::Two), "Export"),
        (Role::Button, "Close"),
        (Role::CheckBox, "Transparent background"),
        (Role::Button, "Save"),
    ] {
        assert!(mounted.node(role, name).is_some(), "{name} is on it");
    }
}

#[test]
fn told_to_on_a_wide_surface_a_dialog_stands_centered() {
    let mounted = Mounted::opened(export(true), WIDE);
    assert!(mounted.centered(), "{:?}", mounted.dialog());
}

#[test]
fn not_told_to_a_dialog_stays_centered_on_a_narrow_surface() {
    let mounted = Mounted::opened(export(false), NARROW);
    assert!(mounted.centered(), "{:?}", mounted.dialog());
}

#[test]
fn told_to_on_a_narrow_surface_an_alert_stays_centered_and_holds_against_a_press_on_its_scrim() {
    let mut mounted = Mounted::opened(
        DialogProps {
            kind: DialogKind::Alert,
            ..export(true)
        },
        NARROW,
    );
    assert!(mounted.centered(), "{:?}", mounted.dialog());
    assert!(mounted.node(Role::AlertDialog, "Export").is_some());
    mounted.press_scrim();
    assert!(mounted.open.get(), "it stays up");
    assert_eq!(mounted.closed.get(), 0);
}

/// The drawer adds nothing a reader hears: the same roles and names, the dialog modal and the keyboard on the same control as centered.
#[test]
fn a_reader_hears_the_same_dialog_as_a_drawer_as_centered() {
    let heard = |mounted: &Mounted| -> Vec<(Role, String, bool, bool)> {
        mounted
            .nodes()
            .into_iter()
            .map(|node| (node.role, node.name, node.modal, node.focused))
            .collect()
    };
    let wide = heard(&Mounted::opened(export(true), WIDE));
    let narrow = heard(&Mounted::opened(export(true), NARROW));
    assert_eq!(narrow, wide);
    assert_eq!(
        narrow
            .iter()
            .filter(|(role, ..)| *role == Role::Dialog)
            .count(),
        1,
        "one dialog, said once"
    );
}

/// How far in from the edge of a `NARROW` window a title stands: a dialog's on its sheet, and a drawer's below.
fn title_inset_from_a_sheet_and_a_drawer() -> (f32, f32) {
    let title = Role::Heading(telar::HeadingLevel::Two);
    let sheet = Mounted::opened(export(true), NARROW);
    let on_sheet = sheet.node(title.clone(), "Export").expect("a title").rect.x;
    drop(sheet);

    crate::test_support::fresh_layout_runtime();
    let drawer = telar::testing::mount(
        || {
            let props = DrawerProps::props()
                .open(signal(true))
                .side(telar::Side::Below)
                .title("Export");
            drawer(props.build()).expect("the drawer builds")
        },
        NARROW.0,
        NARROW.1,
    );
    settle_motion();
    relayout_if_dirty();
    let on_drawer = telar::inspect::snapshot(&drawer.commands())
        .into_iter()
        .find(|node| node.role == title && node.name == "Export")
        .expect("a title");
    (on_sheet, on_drawer.rect.x)
}

/// A frame takes a cell of its box in a terminal, and the sheet's is the only one drawn, so what the dialog holds gives up one cell to it, as it does to a drawer's.
#[test]
fn a_dialog_on_its_sheet_gives_its_frame_the_room_a_drawer_does() {
    let (on_sheet, on_drawer) = title_inset_from_a_sheet_and_a_drawer();
    assert_eq!(on_sheet, on_drawer, "in a window, where a frame takes none");

    let window = telar::surface_conventions();
    telar::backend::set_surface_conventions(SurfaceConventions {
        grid: telar::LayoutGrid::new(8.0, 16.0).expect("a positive, finite step"),
        ..window
    });
    let (on_sheet, on_drawer) = title_inset_from_a_sheet_and_a_drawer();
    telar::backend::set_surface_conventions(window);
    assert_eq!(on_sheet, on_drawer, "in a terminal");
}

/// One control as a reader knows it: by its identity, role and name, whether it holds the keyboard, and what it holds.
#[derive(Debug, PartialEq)]
struct Known {
    id: AccessId,
    role: Role,
    name: String,
    focused: bool,
    value: Option<Value>,
}

fn known(mounted: &Mounted) -> Vec<Known> {
    mounted
        .nodes()
        .into_iter()
        .filter_map(|node| {
            Some(Known {
                id: node.id?,
                role: node.role,
                name: node.name,
                focused: node.focused,
                value: node.value,
            })
        })
        .collect()
}

/// A dialog with a name typed into its field moves onto a drawer as the window narrows and back as it widens: the same field holding the same text and the keyboard, the same controls, by identity, for a reader.
#[test]
fn a_dialog_moves_between_centered_and_a_drawer_as_the_window_is_resized_keeping_what_it_holds() {
    let mut mounted = Mounted::opened(named_export(true), WIDE);
    mounted.type_text("Logo");
    let before = known(&mounted);
    let field = before
        .iter()
        .find(|known| known.role == Role::TextInput)
        .expect("the field");
    assert!(field.focused);
    assert_eq!(field.value, Some(Value::Text("Logo".into())));

    mounted.resize_settled(NARROW);
    assert!(mounted.on_drawer(), "a drawer once narrow");
    assert_eq!(known(&mounted), before, "nothing a reader knows changed");

    mounted.resize_settled(WIDE);
    assert!(mounted.centered(), "centered once wide again");
    assert_eq!(known(&mounted), before, "and still nothing changed");
}

/// The scrim stays as the dialog moves between its forms, dimming the page fully in both rather than fading in again.
#[test]
fn the_scrim_stays_as_the_dialog_moves_between_its_forms() {
    let mut mounted = Mounted::opened(export(true), WIDE);
    for size in [NARROW, WIDE, NARROW] {
        mounted.resize(size);
        play_motion(use_theme_tokens().motion_long() / 2);
        assert_eq!(scrim_opacity(&mounted.tree), 1.0, "{size:?}");
    }
}

/// On the drawer the scrim dims the page as far as the drawer is open: lighter as it is dragged down, fully again once it springs back.
#[test]
fn the_scrim_follows_how_far_the_drawer_is_open() {
    let mut mounted = Mounted::opened(export(true), NARROW);
    let from = mounted.center_of(Role::Heading(telar::HeadingLevel::Two), "Export");
    let by = (0.0, 24.0);
    hold(&mut mounted.tree, Hand::Mouse, from, by, Pace::Slow);
    let dragged = scrim_opacity(&mounted.tree);
    assert!(dragged > 0.0 && dragged < 1.0, "{dragged}");
    let_go(
        &mut mounted.tree,
        Hand::Mouse,
        (from.0 + by.0, from.1 + by.1),
    );
    settle_motion();
    mounted.settle();
    assert!(mounted.on_drawer(), "springs back");
    assert_eq!(scrim_opacity(&mounted.tree), 1.0);
}

/// A swipe down puts the drawer away as Escape does: closed, `on_close` run once, the keyboard back on the trigger.
#[test]
fn a_swipe_down_puts_the_drawer_away() {
    let mut mounted = Mounted::opened(export(true), NARROW);
    mounted.swipe_down();
    assert!(!mounted.open.get());
    assert_eq!(mounted.dialog(), None);
    assert_eq!(mounted.closed.get(), 1);
    assert_eq!(telar::focus::current(), Some(mounted.trigger));
}

/// Each way of putting the drawer away closes it and gives the keyboard back to the trigger: its Close, Escape, a press on the scrim and a swipe.
#[test]
fn every_way_of_putting_the_drawer_away_gives_the_keyboard_back() {
    let ways: [fn(&mut Mounted); 4] = [
        |mounted| {
            let (x, y) = mounted.center_of(Role::Button, "Close");
            mounted.send(&[press(x, y), release(x, y)]);
        },
        |mounted| mounted.send(&[named(NamedKey::Escape)]),
        Mounted::press_scrim,
        Mounted::swipe_down,
    ];
    for (way, put_away) in ways.into_iter().enumerate() {
        let mut mounted = Mounted::opened(export(true), NARROW);
        put_away(&mut mounted);
        settle_motion();
        mounted.settle();
        assert_eq!(mounted.dialog(), None, "way {way}");
        assert_eq!(mounted.closed.get(), 1, "way {way}");
        assert_eq!(telar::focus::current(), Some(mounted.trigger), "way {way}");
    }
}

#[test]
fn a_press_on_the_drawer_s_scrim_holds_where_the_dialog_does() {
    let mut mounted = Mounted::opened(
        DialogProps {
            press_away: PressAway::Holds,
            ..export(true)
        },
        NARROW,
    );
    assert!(mounted.on_drawer(), "{:?}", mounted.dialog());
    mounted.press_scrim();
    assert!(mounted.open.get(), "it stays up");
    assert_eq!(mounted.closed.get(), 0);
}

/// `on_opened` runs once for an opening, as its first form has played its entrance, however often it moves between forms, and again for the next opening.
#[test]
fn on_opened_runs_once_an_opening_however_often_the_dialog_moves() {
    let mut mounted = Mounted::opened(export(true), WIDE);
    assert_eq!(mounted.opened.get(), 1);
    for size in [NARROW, WIDE, NARROW] {
        mounted.resize_settled(size);
    }
    assert_eq!(mounted.opened.get(), 1, "moving is not opening");

    mounted.send(&[named(NamedKey::Escape)]);
    settle_motion();
    mounted.settle();
    mounted.reopen();
    assert!(mounted.on_drawer());
    assert_eq!(mounted.opened.get(), 2, "the next opening, on a drawer");
}

/// Under reduced motion the dialog stands in its new form the moment the window crosses the breakpoint.
#[test]
fn with_reduced_motion_the_dialog_moves_between_its_forms_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let mut mounted = Mounted::opened(export(true), WIDE);
    mounted.resize(NARROW);
    let on_drawer = mounted.on_drawer();
    mounted.resize(WIDE);
    let centered = mounted.centered();
    telar::set_reduced_motion_override(None);
    assert!(on_drawer && centered);
}
