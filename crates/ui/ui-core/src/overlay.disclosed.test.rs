use std::cell::Cell;
use std::rc::Rc;

use platform_core::{Delivery, Key, ModifiersState, NamedKey, PointerButton, PointerSource};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, RectStyle, Role, TextStyle};

use super::*;
use crate::child_host::{ChildSlot, Outgoing, fragment_branches};
use crate::context::{relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus::{self, FocusId};
use crate::layout_item::box_item;
use crate::{ComponentList, StyledContainer, Text, WindowRoot};

fn words(caption: &'static str) -> Text {
    Text::new(
        move || caption.to_string(),
        LayoutStyle::new().height(20.0),
        || TextStyle::new(12.0, Color::BLACK),
    )
    .unwrap()
}

fn button(caption: &'static str, width: f32, pressed: impl Fn() + 'static) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(width).pad(5.0),
        |_| RectStyle::default(),
        vec![box_item(words(caption))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(move |_| pressed())
}

/// A 400 by 300 window holding, across its top, a button that discloses a panel of two links pinned to the window's right edge, and a wide button under it; the panel is declared after the wide button, as a menu declares its panel after its bar.
struct Page {
    tree: ComponentList,
    open: RwSignal<bool>,
    owner: RwSignal<Option<NodeId>>,
    opener: FocusId,
    wide: FocusId,
    wide_node: NodeId,
    wide_presses: Rc<Cell<u32>>,
    inside: Rc<Cell<Option<FocusId>>>,
    last_inside: Rc<Cell<Option<FocusId>>>,
}

impl Page {
    fn new() -> Self {
        reset_layout_runtime();
        focus::clear();
        motion_core::reset();
        let open = signal(false);
        let wide_presses = Rc::new(Cell::new(0));
        let inside: Rc<Cell<Option<FocusId>>> = Rc::default();
        let last_inside: Rc<Cell<Option<FocusId>>> = Rc::default();
        let opener = button("Products", 80.0, move || open.update(|open| *open = !*open));
        let opener_id = opener.focus_id().expect("a button is a stop");
        let owner = signal(Some(opener.layout_node()));
        let wide = {
            let presses = Rc::clone(&wide_presses);
            button("Page", 400.0, move || presses.set(presses.get() + 1))
        };
        let wide_id = wide.focus_id().expect("a button is a stop");
        let wide_node = wide.layout_node();
        let layer = {
            let (inside, last_inside) = (Rc::clone(&inside), Rc::clone(&last_inside));
            fragment_branches(
                Outgoing::PlayingTheirExits,
                move || (open.get(), open.get()),
                move |shown| {
                    let shown = shown.peek();
                    if !shown {
                        return Ok(Vec::new());
                    }
                    let (inside, last_inside) = (Rc::clone(&inside), Rc::clone(&last_inside));
                    let overlay = Overlay::disclosed(
                        LayoutStyle::new()
                            .flex_row()
                            .justify(layout_core::JustifyContent::END),
                        move |_: crate::CloseRequest| open.set(false),
                        PressAway::DismissesOnPress,
                        move || {
                            let link = button("Canvas", 100.0, || {});
                            inside.set(link.focus_id());
                            let last = button("Docs", 100.0, || {});
                            last_inside.set(last.focus_id());
                            let panel = StyledContainer::new(
                                LayoutStyle::new().flex_column().width(120.0),
                                |_| RectStyle::filled(Color::WHITE, 0.0),
                                vec![box_item(link), box_item(last)],
                            )?;
                            Ok(vec![box_item(panel)])
                        },
                    )?
                    .owned_by(owner);
                    Ok(vec![ChildSlot::stat(box_item(overlay))])
                },
            )
        };
        let root = StyledContainer::from_slots(
            LayoutStyle::new().flex_column().grow(1.0),
            |_| RectStyle::default(),
            vec![
                ChildSlot::stat(box_item(opener)),
                ChildSlot::stat(box_item(wide)),
                layer,
            ],
        )
        .unwrap();
        set_surface_size(geometry_core::Size::new(400.0, 300.0));
        let mut tree = ComponentList::new(WindowRoot::new(Box::new(root)));
        tree.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();
        focus::request(opener_id);
        Self {
            tree,
            open,
            owner,
            opener: opener_id,
            wide: wide_id,
            wide_node,
            wide_presses,
            inside,
            last_inside,
        }
    }

    fn set_open(&mut self, open: bool) {
        self.open.set(open);
        relayout_if_dirty();
    }

    /// A press and a release at `(x, y)`, routed as the runner routes them: the overlays first, then the tree if none took it.
    fn click(&mut self, x: f64, y: f64) {
        let pressed = Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        };
        let released = Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        };
        for event in [pressed, released] {
            if crate::dispatch_overlays(&event) == EventResult::Ignored {
                self.tree.on_event(&event);
            }
            relayout_if_dirty();
        }
    }

    fn press(&mut self, key: NamedKey, modifiers: ModifiersState) {
        let pressed = Event::KeyPressed {
            key: Key::Named(key),
            modifiers,
            unmodified: None,
            delivery: Delivery::Direct,
        };
        if crate::dispatch_overlays(&pressed) == EventResult::Ignored {
            self.tree.on_event(&pressed);
        }
        relayout_if_dirty();
    }

    fn press_escape(&mut self) {
        self.press(NamedKey::Escape, ModifiersState::default());
    }

    fn tab(&mut self) {
        self.press(NamedKey::Tab, ModifiersState::default());
    }

    fn shift_tab(&mut self) {
        self.press(
            NamedKey::Tab,
            ModifiersState {
                is_shift: true,
                ..ModifiersState::default()
            },
        );
    }
}

#[test]
fn a_disclosed_panel_leaves_the_keyboard_on_the_control_that_opened_it() {
    let mut page = Page::new();
    page.set_open(true);
    assert_eq!(focus::current(), Some(page.opener), "the keyboard stays");
    assert!(
        focus::tab_order()
            .iter()
            .any(|stop| Some(stop.id) == page.inside.get()),
        "and Tab can reach what it holds"
    );
}

#[test]
fn escape_on_the_control_closes_a_disclosed_panel_and_the_keyboard_stays_there() {
    let mut page = Page::new();
    page.set_open(true);
    page.press_escape();
    assert!(!page.open.get(), "Escape closed it");
    assert_eq!(focus::current(), Some(page.opener));
}

#[test]
fn escape_inside_a_disclosed_panel_closes_it_and_gives_the_keyboard_back_to_where_it_was() {
    let mut page = Page::new();
    page.set_open(true);
    focus::request(page.inside.get().expect("the panel is built"));
    page.press_escape();
    assert!(!page.open.get(), "Escape closed it");
    assert_eq!(focus::current(), Some(page.opener));
}

#[test]
fn a_press_away_closes_a_disclosed_panel_and_still_reaches_the_page_but_a_press_on_it_does_not() {
    let mut page = Page::new();
    page.set_open(true);
    page.click(380.0, 45.0);
    assert!(page.open.get(), "a press on the panel keeps it");
    assert_eq!(
        page.wide_presses.get(),
        0,
        "and the page under it heard nothing"
    );

    page.click(40.0, 45.0);
    assert!(!page.open.get(), "a press away closed it");
    assert_eq!(page.wide_presses.get(), 1, "and still pressed the page");
}

#[test]
fn tab_walks_a_disclosed_panel_right_after_the_control_that_opened_it_and_shift_tab_walks_it_back()
{
    let mut page = Page::new();
    page.set_open(true);
    let (first, last) = (page.inside.get(), page.last_inside.get());

    page.tab();
    assert_eq!(
        focus::current(),
        first,
        "Tab enters the panel from its control"
    );
    page.tab();
    assert_eq!(focus::current(), last);
    page.tab();
    assert_eq!(
        focus::current(),
        Some(page.wide),
        "past its last stop Tab goes on to what follows its control"
    );

    page.shift_tab();
    assert_eq!(focus::current(), last, "Shift+Tab comes back into it");
    page.shift_tab();
    assert_eq!(focus::current(), first);
    page.shift_tab();
    assert_eq!(
        focus::current(),
        Some(page.opener),
        "and out to its control"
    );
}

#[test]
fn a_disclosed_panel_follows_the_control_it_is_owned_by_now() {
    let mut page = Page::new();
    page.set_open(true);
    page.owner.set(Some(page.wide_node));
    relayout_if_dirty();

    page.tab();
    assert_eq!(
        focus::current(),
        Some(page.wide),
        "the panel no longer follows the first control"
    );
    page.tab();
    assert_eq!(
        focus::current(),
        page.inside.get(),
        "it follows the one it is owned by now"
    );
    focus::request(page.wide);
    page.press_escape();
    assert!(!page.open.get(), "which Escape is heard from too");
}
