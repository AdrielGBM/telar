use std::cell::RefCell;
use std::rc::Rc;

use telar::__markup::{MarkupCall, markup};
use telar::focus::FocusId;
use telar::testing::{
    Scoped, finger_tap, key_with, named, play_motion, press, release, route, secondary_click,
    settle_motion,
};
use telar::{
    AccessId, AccessNode, Children, ComponentList, DrawCommand, Event, Key, LayoutItem,
    ModifiersState, NamedKey, Rect, Role, RwSignal, Value, relayout_if_dirty, signal,
    use_theme_tokens,
};

use crate::drawer_swipe_test::{Hand, Pace, hold, let_go, swipe};
use crate::test_support::{KEPT, inside, options, safe_area, scrim_opacity};
use crate::{
    ButtonProps, ColorInputProps, ContextMenuProps, ItemProps, MenuProps, PopoverProps,
    SelectProps, SubmenuProps, TextInputProps, button, color_input, context_menu, item, menu,
    popover, select, submenu, text_input,
};

/// A phone held upright: narrower than the theme's breakpoint.
const NARROW: (u32, u32) = (360, 640);
/// A desktop window: wider than the theme's breakpoint.
const WIDE: (u32, u32) = (800, 600);

/// A control whose panel opens on a sheet where the surface is narrow.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Opener {
    Popover,
    ColorInput,
    Select,
    Menu,
    ContextMenu,
    /// A select whose list is searched in a field over it.
    SearchedSelect,
    /// A popover holding a text field.
    FormPopover,
}

impl Opener {
    const ALL: [Self; 5] = [
        Self::Popover,
        Self::ColorInput,
        Self::Select,
        Self::Menu,
        Self::ContextMenu,
    ];

    /// The role a reader hears the panel as, beside its control or on a sheet.
    fn panel(self) -> Role {
        match self {
            Self::Popover | Self::ColorInput | Self::FormPopover => Role::Dialog,
            Self::Select | Self::SearchedSelect => Role::ListBox,
            Self::Menu | Self::ContextMenu => Role::Menu,
        }
    }

    /// The role of what opens the panel, which the keyboard goes back to as it closes.
    fn trigger(self) -> Role {
        match self {
            Self::Popover
            | Self::Menu
            | Self::ContextMenu
            | Self::FormPopover
            | Self::ColorInput => Role::Button,
            Self::Select | Self::SearchedSelect => Role::ComboBox,
        }
    }

    fn build(self, fixture: &Fixture) -> Box<dyn LayoutItem> {
        let activated = Rc::clone(&fixture.activated);
        let built = match self {
            Self::Popover => popover(
                PopoverProps::props()
                    .label("Filters")
                    .trigger(labelled("Filters"))
                    .children(labelled("Apply"))
                    .build(),
            ),
            Self::ColorInput => color_input(ColorInputProps::props().label("Tint").build()),
            Self::Select => select(
                SelectProps::props()
                    .label("Size")
                    .value(fixture.chosen)
                    .children(options([(0_usize, "Small"), (1, "Medium"), (2, "Large")]))
                    .build(),
            ),
            Self::Menu => menu(
                MenuProps::props()
                    .trigger(labelled("Actions"))
                    .on_activate(move |key| activated.borrow_mut().push(key))
                    .children(markup(|rows| {
                        MarkupCall::call(rows, row("Rename"), item)?;
                        let link = markup(|rows| MarkupCall::call(rows, row("Link"), item));
                        let share = SubmenuProps::props().label("Share").children(link).build();
                        MarkupCall::call(rows, share, submenu)
                    }))
                    .build(),
            ),
            Self::ContextMenu => context_menu(
                ContextMenuProps::props()
                    .target(labelled("Target"))
                    .on_activate(move |key| activated.borrow_mut().push(key))
                    .children(markup(|rows| MarkupCall::call(rows, row("Rename"), item)))
                    .build(),
            ),
            Self::SearchedSelect => select(
                SelectProps::props()
                    .label("Size")
                    .value(fixture.chosen)
                    .search(true)
                    .children(options([
                        (0_usize, "Small"),
                        (1, "Medium"),
                        (2, "Large"),
                        (3, "Huge"),
                    ]))
                    .build(),
            ),
            Self::FormPopover => popover(
                PopoverProps::props()
                    .label("Route")
                    .trigger(labelled("Route"))
                    .children(Children::one(|| {
                        text_input(TextInputProps::props().label("Heading").build())
                    }))
                    .build(),
            ),
        };
        built.expect("the control builds")
    }
}

fn settled(tree: &ComponentList) {
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// Whether `tree` draws the theme's scrim anywhere.
fn scrim_drawn(tree: &ComponentList) -> bool {
    let scrim = Some(crate::shared::overlay().into());
    tree.commands()
        .iter()
        .any(|command| matches!(command, DrawCommand::Rect { style, .. } if style.fill == scrim))
}

/// A menu's row keyed by its label.
fn row(label: &'static str) -> ItemProps<&'static str> {
    ItemProps::props().key(label).label(label).build()
}

fn labelled(label: &'static str) -> Children {
    Children::one(move || button(ButtonProps::props().label(label).build()))
}

/// What a test reads back of the control it mounted: the rows a menu said were committed, and the choice a select holds.
struct Fixture {
    activated: Rc<RefCell<Vec<&'static str>>>,
    chosen: RwSignal<Option<usize>>,
}

/// `opener` at the top of a window of `size`, its trigger holding the keyboard and its panel not yet open.
struct Mounted {
    tree: Scoped<ComponentList>,
    opener: Opener,
    trigger: FocusId,
    size: (u32, u32),
    fixture: Fixture,
}

/// What the app's root is around the control a test mounts.
#[derive(Clone, Copy, Debug)]
enum Root {
    /// The control itself.
    Control,
    /// A box of this fixed size, smaller than the window, holding the control at its top.
    Fixed(f32, f32),
}

impl Mounted {
    fn new(opener: Opener, size: (u32, u32)) -> Self {
        Self::in_root(opener, size, Root::Control)
    }

    fn in_root(opener: Opener, size: (u32, u32), root: Root) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::testing::reset_keyboard();
        let fixture = Fixture {
            activated: Rc::default(),
            chosen: signal(None),
        };
        let tree = telar::testing::mount(
            || {
                let control = opener.build(&fixture);
                match root {
                    Root::Control => control,
                    Root::Fixed(width, height) => telar::box_item(
                        telar::Container::new(
                            telar::LayoutStyle::new().width(width).height(height),
                            vec![control],
                        )
                        .expect("the root builds"),
                    ),
                }
            },
            size.0,
            size.1,
        );
        settled(&tree);
        let trigger = telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == opener.trigger())
            .expect("a trigger")
            .id;
        telar::focus::request(trigger);
        settled(&tree);
        Self {
            tree,
            opener,
            trigger,
            size,
            fixture,
        }
    }

    /// Mounted as [`Mounted::new`], then opened by a tap on its trigger, or a secondary press for a context menu, and left until its entrance has played.
    fn opened(opener: Opener, size: (u32, u32)) -> Self {
        let mut mounted = Self::new(opener, size);
        mounted.open();
        settle_motion();
        mounted.settle();
        mounted
    }

    fn open(&mut self) {
        let (x, y) = self.center_of(self.opener.trigger(), None);
        let events = match self.opener {
            Opener::ContextMenu => secondary_click(x, y),
            _ => finger_tap(x, y),
        };
        self.send(&events);
    }

    fn settle(&mut self) {
        settled(&self.tree);
    }

    fn send(&mut self, events: &[Event]) {
        for event in events {
            route(&mut self.tree, event);
            self.settle();
        }
    }

    fn key(&mut self, key: NamedKey) {
        self.send(&[named(key)]);
    }

    fn type_text(&mut self, text: &str) {
        let typed: Vec<Event> = text
            .chars()
            .map(|c| key_with(Key::Char(c), ModifiersState::default()))
            .collect();
        self.send(&typed);
    }

    fn nodes(&self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
    }

    /// The panels a reader hears, of the opener's role, in the order they opened.
    fn panels(&self) -> Vec<AccessNode> {
        self.nodes()
            .into_iter()
            .filter(|node| node.role == self.opener.panel())
            .collect()
    }

    fn panel(&self) -> Option<AccessNode> {
        self.panels().pop()
    }

    fn center_of(&self, role: Role, name: Option<&str>) -> (f32, f32) {
        let node = self
            .nodes()
            .into_iter()
            .find(|node| node.role == role && name.is_none_or(|name| node.name == name))
            .unwrap_or_else(|| panic!("a {role:?} called {name:?}"));
        (
            node.rect.x + node.rect.width / 2.0,
            node.rect.y + node.rect.height / 2.0,
        )
    }

    fn tap(&mut self, role: Role, name: &str) {
        let (x, y) = self.center_of(role, Some(name));
        self.send(&finger_tap(x, y));
    }

    /// Where each sheet rests, in the order they opened: a box painted across the whole window from below its top down to its bottom edge, other than the scrim.
    fn sheets(&self) -> Vec<Rect> {
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        let scrim = Some(crate::shared::overlay().into());
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { rect, style }
                    if style.fill.is_some() && style.fill != scrim =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .filter(|rect| {
                rect.y > 0.5 && rect.width == width && (rect.y + rect.height - height).abs() < 0.5
            })
            .collect()
    }

    /// Whether the top panel stands on a sheet: inside the last one to open, pinned to the bottom edge across the whole window, over a scrim.
    fn on_sheet(&self) -> bool {
        let panel = self.panel().expect("a panel is open").rect;
        let inside = |sheet: &Rect| {
            panel.x >= sheet.x
                && panel.y >= sheet.y
                && panel.x + panel.width <= sheet.x + sheet.width + 0.5
                && panel.y + panel.height <= sheet.y + sheet.height + 0.5
        };
        self.sheets().last().is_some_and(inside) && self.scrim_drawn()
    }

    fn scrim_drawn(&self) -> bool {
        scrim_drawn(&self.tree)
    }

    /// Where the theme's scrim is drawn.
    fn scrims(&self) -> Vec<Rect> {
        let scrim = Some(crate::shared::overlay().into());
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { rect, style } if style.fill == scrim => Some(*rect),
                _ => None,
            })
            .collect()
    }

    /// Whether what a reader is at, the control holding the keyboard or the row it points at, is inside the top panel.
    fn keyboard_inside(&self) -> bool {
        let nodes = self.nodes();
        let Some(panel) = nodes
            .iter()
            .rposition(|node| node.role == self.opener.panel())
        else {
            return false;
        };
        let within = |mut at: usize| loop {
            if at == panel {
                break true;
            }
            match nodes[at].parent {
                Some(parent) => at = parent,
                None => break false,
            }
        };
        let Some(focused) = nodes.iter().position(|node| node.focused) else {
            return false;
        };
        let pointed = nodes[focused]
            .active_descendant
            .and_then(|id| nodes.iter().position(|node| node.id == Some(id)));
        within(focused) || pointed.is_some_and(within)
    }

    /// A press on the scrim, at the top of the window, well above the sheet.
    fn press_away(&mut self) {
        let (x, y) = (self.size.0 as f32 / 2.0, 8.0);
        self.send(&[press(x, y), release(x, y)]);
    }

    /// A slow mouse swipe down from the grab handle over the top sheet's top edge, as far as the window is tall.
    fn swipe_down(&mut self) {
        let sheet = *self.sheets().last().expect("a sheet is open");
        let from = (sheet.x + sheet.width / 2.0, sheet.y + 2.0);
        swipe(
            &mut self.tree,
            Hand::Mouse,
            from,
            (0.0, self.size.1 as f32),
            Pace::Slow,
        );
        self.settle();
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
}

/// Each way of putting a sheet away.
#[derive(Clone, Copy, Debug)]
enum Away {
    Escape,
    Scrim,
    Swipe,
}

impl Away {
    const ALL: [Self; 3] = [Self::Escape, Self::Scrim, Self::Swipe];

    fn put(self, mounted: &mut Mounted) {
        match self {
            Self::Escape => mounted.key(NamedKey::Escape),
            Self::Scrim => mounted.press_away(),
            Self::Swipe => mounted.swipe_down(),
        }
    }
}

#[test]
fn on_a_narrow_surface_every_panel_opens_on_a_sheet_over_a_scrim() {
    for opener in Opener::ALL {
        let mounted = Mounted::opened(opener, NARROW);
        assert!(mounted.on_sheet(), "{opener:?}");
    }
}

/// An app whose root is a box smaller than the surface still opens every sheet across the whole surface, over a scrim that covers all of it.
#[test]
fn a_sheet_spans_the_surface_whatever_box_the_app_s_root_is() {
    let surface = Rect::new(0.0, 0.0, NARROW.0 as f32, NARROW.1 as f32);
    for opener in Opener::ALL {
        let mut mounted = Mounted::in_root(opener, NARROW, Root::Fixed(200.0, 60.0));
        mounted.open();
        settle_motion();
        mounted.settle();
        assert!(
            mounted.on_sheet(),
            "{opener:?} opens on a sheet as wide as the surface"
        );
        assert_eq!(
            mounted.scrims(),
            vec![surface],
            "{opener:?}'s scrim covers the surface"
        );
    }
}

#[test]
fn on_a_wide_surface_every_panel_opens_beside_its_control_with_no_scrim() {
    for opener in Opener::ALL {
        let mounted = Mounted::opened(opener, WIDE);
        let panel = mounted.panel().expect("open").rect;
        assert!(
            panel.width < WIDE.0 as f32 && !mounted.scrim_drawn(),
            "{opener:?} floats beside its control: {panel:?}"
        );
    }
}

#[test]
fn a_sheet_crosses_in_from_the_bottom_edge() {
    for opener in Opener::ALL {
        let mut mounted = Mounted::new(opener, NARROW);
        mounted.open();
        play_motion(use_theme_tokens().motion_long() / 2);
        let midway = mounted.panel().expect("drawn as it enters").rect;
        settle_motion();
        let rest = mounted.panel().expect("drawn once in").rect;
        assert!(
            midway.y > rest.y,
            "{opener:?} rises from below: {midway:?} then {rest:?}"
        );
        assert_eq!(midway.x, rest.x, "{opener:?} straight up");
    }
}

/// The scrim dims the page as far as the sheet is open, as a drawer's does: fully at rest, less while the sheet is dragged down, and fully again once it springs back.
#[test]
fn the_scrim_follows_how_far_a_sheet_is_open() {
    for opener in Opener::ALL {
        let mut mounted = Mounted::opened(opener, NARROW);
        assert_eq!(scrim_opacity(&mounted.tree), 1.0, "{opener:?} at rest");

        let sheet = *mounted.sheets().last().expect("a sheet is open");
        let from = (sheet.x + sheet.width / 2.0, sheet.y + 2.0);
        let by = (0.0, 24.0);
        hold(&mut mounted.tree, Hand::Mouse, from, by, Pace::Slow);
        let dragged = scrim_opacity(&mounted.tree);
        assert!(
            dragged < 1.0 && dragged > 0.0,
            "{opener:?} lighter as it is dragged down: {dragged}"
        );

        let_go(
            &mut mounted.tree,
            Hand::Mouse,
            (from.0 + by.0, from.1 + by.1),
        );
        settle_motion();
        assert!(mounted.on_sheet(), "{opener:?} springs back");
        assert_eq!(scrim_opacity(&mounted.tree), 1.0, "{opener:?} once back");
    }
}

/// A sheet held partway down as the window widens moves beside its control, and once the window narrows again stands on a sheet whole, over a scrim fully dim.
#[test]
fn a_sheet_held_down_as_the_window_widens_comes_back_whole() {
    for opener in Opener::ALL {
        let mut mounted = Mounted::opened(opener, NARROW);
        let rest = *mounted.sheets().last().expect("a sheet is open");
        let from = (rest.x + rest.width / 2.0, rest.y + 2.0);
        hold(
            &mut mounted.tree,
            Hand::Mouse,
            from,
            (0.0, 24.0),
            Pace::Slow,
        );

        mounted.resize(WIDE);
        mounted.resize(NARROW);
        settle_motion();
        mounted.settle();
        assert_eq!(
            mounted.sheets().last(),
            Some(&rest),
            "{opener:?} stands whole"
        );
        assert_eq!(scrim_opacity(&mounted.tree), 1.0, "{opener:?} fully dim");
    }
}

#[test]
fn with_reduced_motion_a_sheet_stands_in_place_the_moment_it_opens() {
    telar::set_reduced_motion_override(Some(true));
    for opener in Opener::ALL {
        let mut mounted = Mounted::new(opener, NARROW);
        mounted.open();
        let opened = mounted.panel().map(|panel| panel.rect);
        settle_motion();
        let rest = mounted.panel().map(|panel| panel.rect);
        assert!(opened.is_some(), "{opener:?}");
        assert_eq!(opened, rest, "{opener:?}");
    }
    telar::set_reduced_motion_override(None);
}

/// The keyboard goes in as it does beside the control: onto the panel's first control or first row, or, for a select, kept on its field and pointing into its list once an arrow moves.
#[test]
fn the_keyboard_goes_into_a_sheet_and_back_to_the_trigger_each_way_it_is_put_away() {
    for opener in Opener::ALL {
        for away in Away::ALL {
            let mut mounted = Mounted::opened(opener, NARROW);
            if opener == Opener::Select {
                mounted.key(NamedKey::ArrowDown);
            }
            assert!(
                mounted.keyboard_inside(),
                "{opener:?} takes the keyboard in"
            );
            away.put(&mut mounted);
            settle_motion();
            mounted.settle();
            assert_eq!(mounted.panel(), None, "{opener:?} is put away by {away:?}");
            assert_eq!(
                telar::focus::current(),
                Some(mounted.trigger),
                "{opener:?} gives the keyboard back to its trigger after {away:?}"
            );
        }
    }
}

/// The sheet adds nothing a reader hears: the same roles and names, the panel modal and the keyboard on the same control as beside its control.
#[test]
fn a_reader_hears_the_same_panel_on_a_sheet_as_beside_its_control() {
    let heard = |mounted: &Mounted| -> Vec<(Role, String, bool, bool)> {
        mounted
            .nodes()
            .into_iter()
            .map(|node| (node.role, node.name, node.modal, node.focused))
            .collect()
    };
    for opener in Opener::ALL {
        let wide = heard(&Mounted::opened(opener, WIDE));
        let narrow = heard(&Mounted::opened(opener, NARROW));
        assert_eq!(narrow, wide, "{opener:?}");
        let panels = narrow
            .iter()
            .filter(|(role, ..)| *role == opener.panel())
            .count();
        assert_eq!(
            panels,
            1,
            "{opener:?} is one {:?}, said once",
            opener.panel()
        );
    }
}

#[test]
fn a_choice_tapped_on_a_select_s_sheet_is_kept_and_puts_the_sheet_away() {
    let mut mounted = Mounted::opened(Opener::Select, NARROW);
    mounted.tap(Role::Option, "Large");
    assert_eq!(mounted.fixture.chosen.get(), Some(2));
    settle_motion();
    assert_eq!(mounted.panel(), None);
    assert_eq!(telar::focus::current(), Some(mounted.trigger));
}

#[test]
fn a_row_tapped_on_a_menu_s_sheet_is_committed_and_puts_the_sheet_away() {
    for opener in [Opener::Menu, Opener::ContextMenu] {
        let mut mounted = Mounted::opened(opener, NARROW);
        mounted.tap(Role::MenuItem, "Rename");
        assert_eq!(
            *mounted.fixture.activated.borrow(),
            ["Rename"],
            "{opener:?}"
        );
        settle_motion();
        assert_eq!(mounted.panel(), None, "{opener:?}");
    }
}

/// A submenu opens on a sheet of its own over the menu's, which Escape, a press on its scrim or a swipe puts away alone, back to the menu under it.
#[test]
fn a_submenu_on_a_narrow_surface_stacks_a_sheet_over_its_menu_s() {
    for away in Away::ALL {
        let mut mounted = Mounted::opened(Opener::Menu, NARROW);
        mounted.tap(Role::MenuItem, "Share");
        settle_motion();
        let panels = mounted.panels();
        assert_eq!(panels.len(), 2, "the submenu opened over the menu");
        assert!(mounted.on_sheet(), "on a sheet of its own");
        assert!(mounted.keyboard_inside(), "holding the keyboard");

        away.put(&mut mounted);
        settle_motion();
        mounted.settle();
        let left = mounted.panels();
        assert_eq!(left.len(), 1, "{away:?} put the submenu away alone");
        assert!(mounted.on_sheet(), "the menu's sheet still stands");
        assert!(
            mounted.keyboard_inside(),
            "the keyboard is back in the menu"
        );
    }
}

#[test]
fn a_row_of_a_submenu_s_sheet_is_committed_and_puts_every_sheet_away() {
    let mut mounted = Mounted::opened(Opener::Menu, NARROW);
    mounted.tap(Role::MenuItem, "Share");
    settle_motion();
    mounted.tap(Role::MenuItem, "Link");
    assert_eq!(*mounted.fixture.activated.borrow(), ["Link"]);
    settle_motion();
    assert_eq!(mounted.panels().len(), 0);
}

/// Resting the pointer on a submenu's row opens it beside its menu; on a sheet only a tap or a key does, a key as it does beside the menu.
#[test]
fn the_pointer_resting_on_a_submenu_s_row_opens_it_beside_a_menu_and_not_on_a_sheet() {
    for (size, opens) in [(WIDE, true), (NARROW, false)] {
        let mut mounted = Mounted::opened(Opener::Menu, size);
        let (x, y) = mounted.center_of(Role::MenuItem, Some("Share"));
        mounted.send(&[telar::testing::moved(x, y)]);
        telar::testing::advance_time(crate::HoverTokens::current().submenu_delay());
        settle_motion();
        mounted.settle();
        assert_eq!(mounted.panels().len() == 2, opens, "{size:?}");
        mounted.key(NamedKey::ArrowRight);
        settle_motion();
        assert_eq!(mounted.panels().len(), 2, "{size:?}: a key opens it");
    }
}
/// One control as a reader knows it: by its identity, role and name, whether it holds the keyboard, the row it points at, and what it holds.
#[derive(Debug, PartialEq)]
struct Known {
    id: AccessId,
    role: Role,
    name: String,
    focused: bool,
    pointed: Option<AccessId>,
    value: Option<Value>,
}

/// Every control a reader knows on the surface.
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
                pointed: node.active_descendant,
                value: node.value,
            })
        })
        .collect()
}

/// Whether the top panel floats beside its control: narrower than the window, with no sheet and no scrim drawn.
fn beside(mounted: &Mounted) -> bool {
    let panel = mounted.panel().expect("a panel is open").rect;
    panel.width < mounted.size.0 as f32 && mounted.sheets().is_empty() && !mounted.scrim_drawn()
}

/// A select's sheet with a search typed and its cursor moved crosses to beside its field as the window widens, and back as it narrows: the same search, the same row under the cursor, the keyboard where it was, and the same controls, by identity, for a reader.
#[test]
fn a_select_s_sheet_moves_beside_its_field_and_back_keeping_its_search_cursor_and_focus() {
    let mut mounted = Mounted::opened(Opener::SearchedSelect, NARROW);
    mounted.type_text("l");
    mounted.key(NamedKey::ArrowDown);
    assert!(mounted.on_sheet());
    let before = known(&mounted);
    let found: Vec<&str> = before
        .iter()
        .filter(|known| known.role == Role::Option)
        .map(|known| known.name.as_str())
        .collect();
    assert_eq!(found, ["Small", "Large"], "the search finds two");
    let pointed = before
        .iter()
        .find(|known| known.focused)
        .and_then(|known| known.pointed);
    assert_eq!(
        pointed,
        before
            .iter()
            .find(|known| known.name == "Large")
            .map(|known| known.id),
        "the cursor rests on the second"
    );

    mounted.resize(WIDE);
    assert!(mounted.sheets().is_empty(), "the sheet is gone at once");
    settle_motion();
    mounted.settle();
    assert!(beside(&mounted), "beside its field");
    assert_eq!(known(&mounted), before, "nothing a reader knows changed");

    mounted.resize(NARROW);
    settle_motion();
    mounted.settle();
    assert!(mounted.on_sheet(), "on a sheet again");
    assert_eq!(known(&mounted), before, "and still nothing changed");
}

/// A menu beside its button with a submenu open moves onto a sheet as the window narrows, its submenu onto a sheet of its own stacked over it, and back beside its row as it widens.
#[test]
fn a_menu_and_its_open_submenu_move_onto_stacked_sheets_and_back() {
    let mut mounted = Mounted::opened(Opener::Menu, WIDE);
    mounted.key(NamedKey::End);
    mounted.key(NamedKey::ArrowRight);
    settle_motion();
    mounted.settle();
    assert_eq!(mounted.panels().len(), 2, "the submenu is open");
    assert!(beside(&mounted));
    let before = known(&mounted);
    let held = telar::focus::current().expect("the submenu holds the keyboard");
    assert!(telar::focus::is_focus_visible(held), "showing its ring");

    mounted.resize(NARROW);
    settle_motion();
    mounted.settle();
    assert_eq!(
        mounted.sheets().len(),
        2,
        "a sheet each, the submenu's on top"
    );
    assert_eq!(mounted.scrims().len(), 2);
    assert!(mounted.on_sheet() && mounted.keyboard_inside());
    assert!(
        telar::focus::is_focus_visible(held),
        "still showing its ring"
    );
    assert_eq!(known(&mounted), before);

    mounted.resize(WIDE);
    settle_motion();
    mounted.settle();
    let [menu, submenu] = mounted.panels().try_into().expect("both still open");
    assert!(beside(&mounted));
    assert!(
        submenu.rect.x >= menu.rect.x + menu.rect.width - 0.5,
        "the submenu beside the menu again: {menu:?} {submenu:?}"
    );
    assert_eq!(known(&mounted), before);

    mounted.key(NamedKey::Escape);
    settle_motion();
    mounted.settle();
    assert_eq!(
        mounted.panels().len(),
        1,
        "Escape still shuts the submenu alone"
    );
    assert!(mounted.keyboard_inside());
}

/// What was typed into a field on a popover stays in it as the popover moves between its sheet and beside its button, with the keyboard still in it.
#[test]
fn a_field_on_a_popover_keeps_what_was_typed_as_the_popover_moves() {
    let mut mounted = Mounted::opened(Opener::FormPopover, NARROW);
    let field = |mounted: &Mounted| {
        mounted
            .nodes()
            .into_iter()
            .find(|node| node.role == Role::TextInput)
            .expect("the field")
    };
    mounted.tap(Role::TextInput, &field(&mounted).name);
    mounted.type_text("north");
    let typed = field(&mounted);
    assert_eq!(typed.value, Some(Value::Text("north".into())));
    assert!(typed.focused);
    for size in [WIDE, NARROW] {
        mounted.resize(size);
        settle_motion();
        mounted.settle();
        let now = field(&mounted);
        assert_eq!(
            (now.id, now.focused, now.value),
            (typed.id, true, typed.value.clone()),
            "{size:?}"
        );
    }
}

/// The form a panel moves into plays its entrance: a sheet rises from the bottom edge as its scrim fades in, and both are gone at once as the panel moves back beside its control.
#[test]
fn a_panel_crossing_onto_a_sheet_rises_from_the_bottom_edge() {
    for opener in Opener::ALL {
        let mut mounted = Mounted::opened(opener, WIDE);
        mounted.resize(NARROW);
        play_motion(use_theme_tokens().motion_long() / 2);
        let midway = mounted.panel().expect("drawn as it crosses").rect;
        assert!(mounted.scrim_drawn(), "{opener:?}'s scrim fades in");
        settle_motion();
        let rest = mounted.panel().expect("drawn once in").rect;
        assert!(
            midway.y > rest.y,
            "{opener:?} rises: {midway:?} then {rest:?}"
        );

        mounted.resize(WIDE);
        assert!(
            mounted.sheets().is_empty(),
            "{opener:?}'s sheet is gone at once"
        );
        assert_eq!(mounted.panels().len(), 1, "{opener:?} is drawn once");
        settle_motion();
        mounted.settle();
        assert!(beside(&mounted), "{opener:?}");
    }
}

/// Under reduced motion a panel stands in its new form the moment the window crosses the breakpoint, scrim and all.
#[test]
fn with_reduced_motion_a_panel_moves_between_its_forms_at_once() {
    telar::set_reduced_motion_override(Some(true));
    for opener in Opener::ALL {
        let mut mounted = Mounted::opened(opener, NARROW);
        mounted.resize(WIDE);
        assert!(beside(&mounted), "{opener:?} beside at once");
        mounted.resize(NARROW);
        let moved = mounted.panel().map(|panel| panel.rect);
        assert!(mounted.on_sheet(), "{opener:?} on its sheet at once");
        settle_motion();
        assert_eq!(mounted.panel().map(|panel| panel.rect), moved, "{opener:?}");
    }
    telar::set_reduced_motion_override(None);
}

/// A window dragged back and forth across the breakpoint leaves one panel, in the form the last width says, still holding the keyboard and known to a reader as it was.
#[test]
fn a_window_resized_back_and_forth_leaves_one_panel_in_the_last_form() {
    for opener in Opener::ALL {
        for last in [NARROW, WIDE] {
            let mut mounted = Mounted::opened(opener, NARROW);
            if opener == Opener::Select {
                mounted.key(NamedKey::ArrowDown);
            }
            let before = known(&mounted);
            for size in [WIDE, NARROW, WIDE, NARROW, WIDE, last] {
                mounted.resize(size);
                play_motion(use_theme_tokens().motion_short() / 3);
                assert_eq!(mounted.panels().len(), 1, "{opener:?} is drawn once");
                assert!(
                    mounted.sheets().len() <= 1,
                    "{opener:?} on one sheet at most"
                );
            }
            settle_motion();
            mounted.settle();
            match last == NARROW {
                true => assert!(mounted.on_sheet(), "{opener:?}"),
                false => assert!(beside(&mounted), "{opener:?}"),
            }
            assert_eq!(
                mounted.scrims().len(),
                usize::from(last == NARROW),
                "{opener:?}"
            );
            assert!(mounted.keyboard_inside(), "{opener:?}");
            assert_eq!(known(&mounted), before, "{opener:?}");
        }
    }
}

/// A combobox's list is typed into from its field, so it stays beside the field however narrow the surface.
#[test]
fn a_combobox_s_list_stays_beside_its_field_on_a_narrow_surface() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let mut tree = telar::testing::mount(
        || {
            crate::combobox(
                crate::ComboboxProps::props()
                    .label("Typeface")
                    .children(options([
                        ("atlas", "Atlas Sans"),
                        ("ledger", "Ledger Mono"),
                    ]))
                    .build(),
            )
            .expect("the field builds")
        },
        NARROW.0,
        NARROW.1,
    );
    settled(&tree);
    let field = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::EditableComboBox)
        .expect("a field")
        .id;
    telar::focus::request(field);
    route(&mut tree, &named(NamedKey::ArrowDown));
    settle_motion();
    settled(&tree);
    let nodes = telar::inspect::snapshot(&tree.commands());
    let list = nodes
        .iter()
        .find(|node| node.role == Role::ListBox)
        .expect("the list opened");
    assert!(!scrim_drawn(&tree), "no scrim");
    assert!(
        list.rect.y + list.rect.height < NARROW.1 as f32 / 2.0,
        "under its field at the top of the window: {:?}",
        list.rect
    );
}

/// The sheet's handle is a grip for the pointer alone: a reader does not hear it and Tab does not stop on it.
#[test]
fn the_handle_of_a_sheet_is_neither_heard_nor_a_tab_stop() {
    let mut mounted = Mounted::opened(Opener::Popover, NARROW);
    let stops: Vec<Role> = telar::focus::exposed()
        .into_iter()
        .map(|exposed| exposed.role)
        .collect();
    assert_eq!(
        stops,
        [Role::Button, Role::Button, Role::Dialog],
        "the trigger, Apply and the panel"
    );
    mounted.key(NamedKey::Tab);
    assert!(mounted.keyboard_inside(), "Tab stays in the panel");
}

/// On a phone with bars and a notch, a sheet reaches the bottom edge under the home indicator, while its grab handle and its last row stand clear of every bar.
#[test]
fn a_sheet_reaches_under_the_bottom_bar_and_keeps_its_handle_and_rows_clear_of_the_bars() {
    let mut mounted = Mounted::new(Opener::Menu, NARROW);
    telar::backend::set_safe_area_insets(KEPT);
    mounted.open();
    settle_motion();
    mounted.settle();
    assert!(
        mounted.on_sheet(),
        "reaching the bottom edge across the window"
    );

    let safe = safe_area(NARROW.0 as f32, NARROW.1 as f32, KEPT);
    let last = mounted
        .nodes()
        .into_iter()
        .filter(|node| node.role == Role::MenuItem)
        .map(|node| node.rect)
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("the menu's rows");
    assert!(inside(last, safe), "{last:?} in {safe:?}");

    let bar = Some(crate::DrawerTokens::current().handle().into());
    let handles: Vec<Rect> = mounted
        .tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style } if style.fill == bar => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(handles.len(), 1, "one grab handle: {handles:?}");
    assert!(inside(handles[0], safe), "{handles:?} in {safe:?}");
}

/// A field on a sheet takes the sheet's whole width, standing as far from either side of it, rather than the width it prefers.
#[test]
fn a_field_on_a_sheet_reaches_across_it() {
    let gaps = || {
        let mounted = Mounted::opened(Opener::FormPopover, NARROW);
        let nodes = mounted.nodes();
        let find = |role: Role| {
            nodes
                .iter()
                .find(|node| node.role == role)
                .map(|node| node.rect)
                .unwrap_or_else(|| panic!("a {role:?}"))
        };
        let (dialog, field) = (find(Role::Dialog), find(Role::TextInput));
        (
            field.x - dialog.x,
            dialog.x + dialog.width - (field.x + field.width),
        )
    };
    let (start, end) = gaps();
    assert!(
        (start - end).abs() < 1.0,
        "{start} from the start, {end} from the end"
    );
}
