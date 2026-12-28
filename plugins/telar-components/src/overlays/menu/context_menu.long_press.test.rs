use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::testing::{
    Scoped, advance_time, finger_moved, finger_press, finger_release, mount, named, press, release,
    route, secondary_click, settle_motion,
};
use telar::{
    AccessNode, Children, ComponentList, Container, DrawCommand, Event, LayoutItem, LayoutStyle,
    NamedKey, Rect, RectStyle, Role, ScrollDelta, StyledContainer, box_item, relayout_if_dirty,
    use_theme_tokens,
};

use crate::{ButtonProps, ContextMenuProps, button, context_menu};

/// A desktop window: wider than the theme's breakpoint.
const WIDE: (u32, u32) = (800, 600);
/// A phone held upright: narrower than the theme's breakpoint.
const NARROW: (u32, u32) = (360, 640);

struct Mounted {
    tree: Scoped<ComponentList>,
    taps: Rc<Cell<u32>>,
}

impl Mounted {
    /// A context menu of two rows whose target is a button called "Document", which counts its taps.
    fn new(size: (u32, u32)) -> Self {
        Self::in_region(size, |menu| menu)
    }

    /// [`new`](Self::new), the menu built inside what `region` builds around it.
    fn in_region(
        size: (u32, u32),
        region: impl FnOnce(Box<dyn LayoutItem>) -> Box<dyn LayoutItem>,
    ) -> Self {
        Self::build(size, document, region)
    }

    fn over(size: (u32, u32), target: impl FnOnce(Rc<Cell<u32>>) -> Children) -> Self {
        Self::build(size, target, |menu| menu)
    }

    fn build(
        size: (u32, u32),
        target: impl FnOnce(Rc<Cell<u32>>) -> Children,
        region: impl FnOnce(Box<dyn LayoutItem>) -> Box<dyn LayoutItem>,
    ) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::testing::reset_keyboard();
        let taps = Rc::new(Cell::new(0));
        let target = target(Rc::clone(&taps));
        let tree = mount(
            move || {
                region(
                    context_menu(
                        ContextMenuProps::props()
                            .target(target)
                            .children(crate::test_support::menu_items(&["Cut", "Copy"]))
                            .build(),
                    )
                    .expect("the menu builds"),
                )
            },
            size.0,
            size.1,
        );
        let mounted = Self { tree, taps };
        mounted.settle();
        mounted
    }

    fn settle(&self) {
        settle_motion();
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

    fn hold(&self, by: Duration) {
        advance_time(by);
        self.settle();
    }

    /// Holds on until the clock reaches `moment`, which what the test did since must not have played past.
    fn hold_until(&self, moment: web_time::Instant) {
        self.hold(
            moment
                .checked_duration_since(telar::clock_now())
                .expect("the clock has not passed the moment yet"),
        );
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

    fn document(&self) -> (f32, f32) {
        let rect = self
            .node(Role::Button, "Document")
            .expect("the target")
            .rect;
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    /// Where the open menu is drawn, `None` while it is shut.
    fn menu(&self) -> Option<Rect> {
        self.nodes()
            .into_iter()
            .find(|node| node.role == Role::Menu)
            .map(|node| node.rect)
    }

    fn long_press(&mut self, (x, y): (f32, f32)) {
        let pressed = telar::clock_now();
        self.send(&[finger_press(x, y)]);
        self.hold_until(pressed + long_press_time());
    }

    fn focused(&self) -> Option<AccessNode> {
        self.nodes().into_iter().find(|node| node.focused)
    }

    /// How the target button is painted now: pressed, or at rest.
    fn document_paint(&self) -> Vec<RectStyle> {
        let at = self
            .node(Role::Button, "Document")
            .expect("the target")
            .rect;
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { rect, style } if *rect == at => Some(**style),
                _ => None,
            })
            .collect()
    }

    fn scrim_drawn(&self) -> bool {
        let scrim = Some(crate::shared::overlay().into());
        self.tree.commands().iter().any(
            |command| matches!(command, DrawCommand::Rect { style, .. } if style.fill == scrim),
        )
    }
}

/// A button called "Document", which counts its taps on `taps`.
fn document(taps: Rc<Cell<u32>>) -> Children {
    Children::one(move || {
        let taps = Rc::clone(&taps);
        button(
            ButtonProps::props()
                .label("Document")
                .on_press(move |_| taps.set(taps.get() + 1))
                .build(),
        )
    })
}

/// A box of `width` × `height` around `menu`, smaller than the window: an app whose root has a size of its own.
fn sized_root(width: f32, height: f32) -> impl FnOnce(Box<dyn LayoutItem>) -> Box<dyn LayoutItem> {
    move |menu| {
        box_item(
            Container::new(LayoutStyle::new().width(width).height(height), vec![menu])
                .expect("the root builds"),
        )
    }
}

fn long_press_time() -> Duration {
    use_theme_tokens().motion_long_press()
}

/// How far short of the long press a finger is checked as not having pressed long yet.
const STEP: Duration = Duration::from_millis(1);

/// How the pointer asks for a context menu.
#[derive(Clone, Copy, Debug)]
enum Opener {
    SecondaryClick,
    LongPress,
}

#[test]
fn a_long_press_on_the_target_opens_the_menu_where_the_finger_rests() {
    let mut mounted = Mounted::new(WIDE);
    let (x, y) = mounted.document();
    let pressed = telar::clock_now();
    mounted.send(&[finger_press(x, y)]);
    mounted.hold_until(pressed + long_press_time() - STEP);
    assert_eq!(mounted.menu(), None, "not held long enough yet");

    mounted.hold_until(pressed + long_press_time());
    let menu = mounted.menu().expect("held long enough, the menu opens");
    let (after, below) = (menu.x - x, menu.y - y);
    let near = use_theme_tokens().spacing();
    assert!(
        (0.0..near).contains(&after) && (0.0..near).contains(&below),
        "its list starts at the finger, just inside the panel's edge: {menu:?} from {x}, {y}"
    );
    assert!(
        mounted
            .focused()
            .is_some_and(|node| node.role == Role::Menu || node.role == Role::MenuItem),
        "the menu takes the keyboard, as it does for a secondary click"
    );
}

#[test]
fn a_long_press_asks_for_the_menu_down_the_path_a_secondary_click_does() {
    let mut mounted = Mounted::new(WIDE);
    telar::focus::focus_next();
    let (x, y) = mounted.document();
    let mut opened = Vec::new();
    for opener in [Opener::SecondaryClick, Opener::LongPress] {
        match opener {
            Opener::SecondaryClick => mounted.send(&secondary_click(x, y)),
            Opener::LongPress => {
                mounted.long_press((x, y));
                mounted.send(&[finger_release(x, y)]);
            }
        }
        let menu = mounted
            .menu()
            .unwrap_or_else(|| panic!("{opener:?} opens the menu"));
        opened.push(menu);
        mounted.send(&[named(NamedKey::Escape)]);
        assert_eq!(mounted.menu(), None, "{opener:?}: Escape closes it");
        assert_eq!(
            mounted.focused().map(|node| node.name),
            Some("Document".to_string()),
            "{opener:?}: the keyboard goes back to what held it"
        );
    }
    assert_eq!(opened[0], opened[1], "the same menu, at the same place");
}

#[test]
fn lifting_the_finger_after_a_long_press_activates_nothing_under_it() {
    let mut mounted = Mounted::new(WIDE);
    let at = mounted.document();
    mounted.long_press(at);
    mounted.send(&[finger_release(at.0, at.1)]);
    assert_eq!(mounted.taps.get(), 0, "the button under the finger");
    assert!(mounted.menu().is_some(), "and the menu stays open");

    mounted.send(&[press(790.0, 590.0), release(790.0, 590.0)]);
    assert_eq!(mounted.menu(), None, "a press away closes it");
    let (x, y) = mounted.document();
    mounted.send(&[finger_press(x, y), finger_release(x, y)]);
    assert_eq!(mounted.taps.get(), 1, "the next tap is a tap again");
}

#[test]
fn a_short_press_opens_nothing_and_taps() {
    let mut mounted = Mounted::new(WIDE);
    let (x, y) = mounted.document();
    let pressed = telar::clock_now();
    mounted.send(&[finger_press(x, y)]);
    mounted.hold_until(pressed + long_press_time() - STEP);
    mounted.send(&[finger_release(x, y)]);
    mounted.hold(long_press_time());
    assert_eq!(mounted.menu(), None);
    assert_eq!(mounted.taps.get(), 1);
}

#[test]
fn moving_past_the_tap_slop_opens_nothing() {
    let mut mounted = Mounted::new(WIDE);
    let (x, y) = mounted.document();
    mounted.send(&[
        finger_press(x, y),
        finger_moved(x + telar::TAP_SLOP + 1.0, y),
        finger_moved(x, y),
    ]);
    mounted.hold(long_press_time());
    assert_eq!(mounted.menu(), None);
}

#[test]
fn a_drag_taking_the_stroke_opens_nothing() {
    let mut mounted = Mounted::over(WIDE, |_| {
        Children::one(|| {
            Ok(telar::box_item(
                StyledContainer::new(
                    LayoutStyle::new().width(200.0).height(100.0),
                    |_| RectStyle::default(),
                    Vec::new(),
                )?
                .on_drag(|_, _| {})
                .drag_threshold(telar::TAP_SLOP / 2.0),
            ))
        })
    });
    mounted.send(&[
        finger_press(50.0, 50.0),
        finger_moved(50.0, 50.0 + telar::TAP_SLOP * 0.75),
    ]);
    mounted.hold(long_press_time());
    assert_eq!(mounted.menu(), None, "within the tap slop, but dragged");
}

#[test]
fn a_scroll_inside_a_scroll_area_wins_over_a_long_press() {
    let mut mounted = Mounted::over(WIDE, |taps| {
        Children::one(move || {
            let rows = (0..40)
                .map(|row| {
                    let taps = Rc::clone(&taps);
                    button(
                        ButtonProps::props()
                            .label(format!("Row {row}"))
                            .on_press(move |_| taps.set(taps.get() + 1))
                            .build(),
                    )
                    .map(telar::box_item)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let list = telar::Container::column(rows)?;
            Ok(telar::box_item(telar::LayoutScrollArea::new(
                LayoutStyle::new().width(300.0).height(200.0),
                telar::box_item(list),
            )?))
        })
    });
    let row = mounted.node(Role::Button, "Row 2").expect("a row").rect;
    let (x, y) = (row.x + row.width / 2.0, row.y + row.height / 2.0);
    mounted.send(&[finger_press(x, y)]);
    let step = telar::TAP_SLOP / 3.0 + 0.1;
    for moved in 1..=3 {
        let at = y - step * moved as f32;
        mounted.send(&[
            Event::Scrolled {
                delta: ScrollDelta::Pixels { x: 0.0, y: -step },
                x: f64::from(x),
                y: f64::from(at),
                delivery: telar::Delivery::Direct,
            },
            finger_moved(x, at),
        ]);
    }
    mounted.hold(long_press_time());
    assert_eq!(mounted.menu(), None, "the list scrolled under the finger");
    mounted.send(&[finger_release(x, y - step * 3.0)]);
    assert_eq!(mounted.taps.get(), 0, "and the row under it was not tapped");
}

#[test]
fn a_mouse_held_still_opens_nothing_and_clicks() {
    let mut mounted = Mounted::new(WIDE);
    let (x, y) = mounted.document();
    mounted.send(&[press(x, y)]);
    mounted.hold(long_press_time() * 2);
    assert_eq!(mounted.menu(), None);
    mounted.send(&[release(x, y)]);
    assert_eq!(mounted.taps.get(), 1, "a press held still is a click");
}

#[test]
fn reduced_motion_leaves_the_long_press_as_long() {
    telar::set_reduced_motion_override(Some(true));
    let mut mounted = Mounted::new(WIDE);
    let (x, y) = mounted.document();
    let pressed = telar::clock_now();
    mounted.send(&[finger_press(x, y)]);
    mounted.hold_until(pressed + long_press_time() - STEP);
    let early = mounted.menu();
    mounted.hold_until(pressed + long_press_time());
    let held = mounted.menu();
    telar::set_reduced_motion_override(None);
    assert_eq!(early, None, "a gesture, not an animation: not shortened");
    assert!(held.is_some(), "and not lengthened");
}

#[test]
fn on_a_narrow_surface_a_long_press_opens_the_menu_on_a_sheet() {
    let mut mounted = Mounted::new(NARROW);
    let at_rest = mounted.document_paint();
    let at = mounted.document();
    mounted.send(&[finger_press(at.0, at.1)]);
    assert_ne!(
        mounted.document_paint(),
        at_rest,
        "pressed while the finger waits"
    );
    mounted.hold(long_press_time());
    let menu = mounted.menu().expect("the menu opens");
    assert_eq!(
        mounted.document_paint(),
        at_rest,
        "the long press answered the press, so the button is at rest under the finger still down"
    );
    mounted.send(&[finger_release(at.0, at.1)]);
    assert!(mounted.scrim_drawn(), "over a scrim");
    assert!(
        menu.y + menu.height > NARROW.1 as f32 / 2.0,
        "on a sheet from the bottom edge"
    );
    let away = (NARROW.0 as f64 / 2.0, 10.0);
    mounted.send(&[finger_press(away.0, away.1), finger_release(away.0, away.1)]);
    assert_eq!(mounted.menu(), None);
    assert_eq!(
        mounted.document_paint(),
        at_rest,
        "the finger lifted over the scrim still let go of the button it pressed"
    );
    assert_eq!(mounted.taps.get(), 0);
}

/// An app whose root is a box smaller than the window still opens the menu at the finger, laid out against the window: it reaches past the root's bottom edge rather than being squeezed into it.
#[test]
fn in_a_root_smaller_than_the_window_a_long_press_opens_the_menu_at_the_finger() {
    let mut mounted = Mounted::in_region(WIDE, sized_root(200.0, 60.0));
    let (x, y) = mounted.document();
    mounted.long_press((x, y));
    let menu = mounted.menu().expect("the menu opens");
    let near = use_theme_tokens().spacing();
    assert!(
        (0.0..near).contains(&(menu.x - x)) && (0.0..near).contains(&(menu.y - y)),
        "its list starts at the finger: {menu:?} from {x}, {y}"
    );
    assert!(
        menu.y + menu.height > 60.0,
        "past the root's bottom edge: {menu:?}"
    );
}

/// On a narrow window, a menu long-pressed open inside a root smaller than the window stands on a sheet as wide as the window, at its bottom edge.
#[test]
fn in_a_root_smaller_than_a_narrow_window_a_long_press_opens_the_menu_on_a_sheet_across_it() {
    let mut mounted = Mounted::in_region(NARROW, sized_root(200.0, 60.0));
    let at = mounted.document();
    mounted.long_press(at);
    mounted.send(&[finger_release(at.0, at.1)]);
    let menu = mounted.menu().expect("the menu opens");
    assert!(mounted.scrim_drawn(), "over a scrim");
    assert!(
        menu.y + menu.height > NARROW.1 as f32 / 2.0,
        "on a sheet from the window's bottom edge, far below the root: {menu:?}"
    );
    assert!(
        menu.width > 200.0,
        "across the window, wider than the root: {menu:?}"
    );
}

/// Inside a right-to-left region, a long press opens the menu at the finger reading that way: its list starts at the finger and runs to the left.
#[test]
fn in_a_right_to_left_region_a_long_press_opens_the_menu_at_the_finger_toward_the_left() {
    use telar::Accessible;
    let mut mounted = Mounted::in_region(WIDE, |menu| {
        box_item(
            Container::new(LayoutStyle::new().width(400.0).height(60.0), vec![menu])
                .expect("the region builds")
                .dir(telar::Direction::Rtl),
        )
    });
    let (x, y) = mounted.document();
    mounted.long_press((x, y));
    let menu = mounted.menu().expect("the menu opens");
    let near = use_theme_tokens().spacing();
    assert!(
        (0.0..near).contains(&(x - (menu.x + menu.width))) && (0.0..near).contains(&(menu.y - y)),
        "its list starts at the finger and runs left: {menu:?} from {x}, {y}"
    );
}

#[test]
fn a_mouse_opens_a_context_menu_as_its_secondary_button_goes_down() {
    let mut mounted = Mounted::new(WIDE);
    let (x, y) = mounted.document();
    let [down, up] = secondary_click(x, y);
    mounted.send(&[down]);
    assert!(mounted.menu().is_some());
    mounted.hold(long_press_time());
    mounted.send(&[up]);
    assert!(
        mounted.menu().is_some(),
        "let go where it was asked for, it stays open"
    );
}

#[test]
fn a_mouse_chooses_from_a_context_menu_where_its_secondary_button_is_let_go() {
    let mut mounted = Mounted::new(WIDE);
    let (x, y) = mounted.document();
    let [down, _] = secondary_click(x, y);
    mounted.send(&[down]);
    let (x, y) = telar::testing::center(crate::test_support::drawn(Role::MenuItem)[0]);
    mounted.hold(long_press_time());
    let [_, up] = secondary_click(x, y);
    mounted.send(&[telar::testing::moved(x, y), up]);
    assert_eq!(mounted.menu(), None, "choosing closed the menu");
}
