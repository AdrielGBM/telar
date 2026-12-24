use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::test_support::tick_at;
use layout_core::AvailableSpace;
use motion_core::{Easing, tween};
use platform_core::{AccessNode, Event, PointerButton, PointerSource};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, DrawCommand, RectStyle, Role, ShapeStyle};
use ui_tree::ComponentList;
use web_time::Instant;

use super::*;
use crate::accessibility::snapshot;
use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus;
use crate::layout_item::box_item;
use crate::styled_container::StyledContainer;

const MS: u64 = 200;
const PANEL: f32 = 40.0;
const INK: Color = Color::BLACK;
const AFTER: f32 = 20.0;

/// Which of its `presence` and its `shown:` a box declares first, or that it is handed no presence at all.
#[derive(Clone, Copy)]
enum Declared {
    PresenceFirst,
    ShownFirst,
    HandedNone,
}

/// A column holding a pressable panel `open` shows and hides, which comes and goes as `transition` says, above a button that stands wherever the panel leaves room for it.
struct Page {
    tree: ComponentList,
    open: RwSignal<bool>,
    presses: Rc<Cell<u32>>,
    clock: Instant,
}

impl Page {
    fn new(transition: Transition, open: bool) -> Self {
        Self::declared(Declared::PresenceFirst, transition, open)
    }

    fn declared(declared: Declared, transition: Transition, open: bool) -> Self {
        reset_layout_runtime();
        focus::clear();
        motion_core::reset();
        set_surface_size(geometry_core::Size::new(200.0, 200.0));
        let open = signal(open);
        let presses: Rc<Cell<u32>> = Rc::default();
        let panel_style = move || {
            LayoutStyle::new()
                .width(100.0)
                .height(PANEL)
                .flex_shrink(0.0)
                .shown(open.get())
        };
        let panel = {
            let presses = Rc::clone(&presses);
            let panel = StyledContainer::new(
                panel_style(),
                |_| RectStyle::default().with_fill(INK),
                Vec::new(),
            )
            .unwrap()
            .stop(Role::Button)
            .a11y_label(|| "Panel")
            .on_press(move |_| presses.set(presses.get() + 1));
            match declared {
                Declared::PresenceFirst => panel.presence(transition).styled_by(panel_style),
                Declared::ShownFirst => panel.styled_by(panel_style).presence(transition),
                Declared::HandedNone => panel.maybe_presence(None).styled_by(panel_style),
            }
        };
        let after = Container::new(
            LayoutStyle::new()
                .width(100.0)
                .height(AFTER)
                .flex_shrink(0.0),
            Vec::new(),
        )
        .unwrap()
        .role(Role::NamedGroup)
        .a11y_label(|| "After");
        let column = Container::new(
            LayoutStyle::column().width(200.0).height(200.0),
            vec![box_item(panel), box_item(after)],
        )
        .unwrap();
        compute_layout(
            column.layout_node(),
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
        let page = Self {
            tree: ComponentList::new(column),
            open,
            presses,
            clock: reactive_core::thread_clock_now(),
        };
        relayout_if_dirty();
        page
    }

    fn play(&mut self, ms: u64) {
        tick_at(self.clock);
        self.clock += Duration::from_millis(ms);
        tick_at(self.clock);
        relayout_if_dirty();
    }

    fn set_open(&mut self, open: bool) {
        self.open.set(open);
        relayout_if_dirty();
    }

    fn read(&self) -> Vec<AccessNode> {
        snapshot(&self.tree.commands())
    }

    fn hears_panel(&self) -> bool {
        self.read().iter().any(|node| node.name == "Panel")
    }

    /// Where the top of the group under the panel stands, from the top of the column.
    fn after_top(&self) -> f32 {
        self.read()
            .iter()
            .find(|node| node.name == "After")
            .map(|node| node.rect.y)
            .expect("the group under the panel is heard")
    }

    /// The opacity the panel is drawn at, 1 when it is drawn whole and 0 when it is not drawn.
    fn panel_opacity(&self) -> f32 {
        let commands = self.tree.commands();
        let drawn = commands.iter().any(|command| {
            matches!(command, DrawCommand::Rect { style, .. } if style.fill == Some(INK.into()))
        });
        if !drawn {
            return 0.0;
        }
        commands
            .iter()
            .find_map(|command| match command {
                DrawCommand::PushLayer { opacity, .. } => Some(*opacity),
                _ => None,
            })
            .unwrap_or(1.0)
    }

    /// Presses the middle of where the panel stands, answering whether anything took the press.
    fn press_panel(&mut self) -> bool {
        let at = |pressed: bool| {
            let (x, y) = (50.0, f64::from(PANEL) / 2.0);
            let (button, source) = (PointerButton::Primary, PointerSource::Mouse);
            match pressed {
                true => Event::PointerPressed {
                    x,
                    y,
                    button,
                    source,
                    count: None,
                },
                false => Event::PointerReleased {
                    x,
                    y,
                    button,
                    source,
                    delivery: platform_core::Delivery::Direct,
                },
            }
        };
        let before = self.presses.get();
        self.tree.on_event(&at(true));
        self.tree.on_event(&at(false));
        self.presses.get() > before
    }
}

fn fade() -> Transition {
    Transition::fade(tween(Duration::from_millis(MS), Easing::Linear))
}

/// Hidden, a box that declares how it leaves stays in its place, drawn but unheard and taking no press, until its exit has played; then it is gone and what follows it moves up.
#[test]
fn a_box_hidden_in_place_plays_its_exit_inert_and_then_gives_up_its_room() {
    let mut page = Page::new(fade(), true);
    page.play(MS + 50);
    assert_eq!(page.panel_opacity(), 1.0);
    assert!(page.hears_panel());
    assert!(page.press_panel());
    assert_eq!(page.after_top(), PANEL);

    page.set_open(false);
    page.play(MS / 2);
    let midway = page.panel_opacity();
    assert!(
        midway > 0.0 && midway < 1.0,
        "drawn partway through its exit, at {midway}"
    );
    assert!(!page.hears_panel(), "a reader no longer hears it");
    assert!(!page.press_panel(), "a press on it reaches nothing");
    assert_eq!(page.after_top(), PANEL, "it keeps its room meanwhile");

    page.play(MS);
    assert_eq!(page.panel_opacity(), 0.0, "gone once its exit has played");
    assert_eq!(page.after_top(), 0.0, "and what follows moves up");
}

/// Handed no presence, a box hidden in place is gone at once, as one that declares none.
#[test]
fn a_box_handed_no_presence_is_gone_the_moment_it_is_hidden() {
    let mut page = Page::declared(Declared::HandedNone, fade(), true);
    assert_eq!(page.panel_opacity(), 1.0);
    page.set_open(false);
    assert_eq!(page.panel_opacity(), 0.0);
    assert_eq!(page.after_top(), 0.0);
}

/// Shown again partway through its exit, the box turns back from where it had got to and takes presses again.
#[test]
fn a_box_shown_again_mid_exit_turns_back() {
    let mut page = Page::new(fade(), true);
    page.play(MS + 50);
    page.set_open(false);
    page.play(MS / 2);
    page.set_open(true);
    page.play(MS / 4);
    let turning = page.panel_opacity();
    assert!(
        turning > 0.5 && turning < 1.0,
        "on its way back, at {turning}"
    );
    assert!(page.hears_panel());
    assert!(page.press_panel());

    page.play(MS);
    assert_eq!(page.panel_opacity(), 1.0);
}

/// A box hidden from the start is not drawn, and plays its entrance the first time it is shown.
#[test]
fn a_box_hidden_from_the_start_enters_when_first_shown() {
    let mut page = Page::new(fade(), false);
    page.play(MS + 50);
    assert_eq!(page.panel_opacity(), 0.0);
    assert_eq!(page.after_top(), 0.0);

    page.set_open(true);
    page.play(MS / 2);
    let midway = page.panel_opacity();
    assert!(midway > 0.0 && midway < 1.0, "fading in, at {midway}");
    assert_eq!(page.after_top(), PANEL);
    page.play(MS);
    assert_eq!(page.panel_opacity(), 1.0);
}

/// Under reduced motion a box hidden in place goes at once, giving up its room, and comes back whole.
#[test]
fn with_reduced_motion_a_box_hidden_in_place_goes_at_once() {
    let mut page = Page::new(fade(), true);
    page.play(MS + 50);
    preferences_core::set_system_preferences(preferences_core::SystemPreferences {
        reduced_motion: Some(true),
        ..preferences_core::SystemPreferences::default()
    });
    page.set_open(false);
    let (gone, top) = (page.panel_opacity(), page.after_top());
    page.set_open(true);
    let back = page.panel_opacity();
    preferences_core::set_system_preferences(preferences_core::SystemPreferences::default());
    assert_eq!(gone, 0.0, "taken out with no frame of exit");
    assert_eq!(top, 0.0);
    assert_eq!(back, 1.0, "and shown whole at once");
}

/// A box that collapses opens its height, moving what follows it along, and shuts it again before it is hidden; it does not fade.
#[test]
fn a_collapsing_box_opens_and_shuts_its_height() {
    let mut page = Page::new(
        Transition::collapse(tween(Duration::from_millis(MS), Easing::Linear)),
        false,
    );
    page.set_open(true);
    page.play(MS / 2);
    let opening = page.after_top();
    assert!(
        opening > 0.0 && opening < PANEL,
        "what follows moves along as it opens, at {opening}"
    );
    assert_eq!(page.panel_opacity(), 1.0, "drawn whole as it opens");
    page.play(MS);
    assert_eq!(page.after_top(), PANEL);

    page.set_open(false);
    page.play(MS / 2);
    let shutting = page.after_top();
    assert!(
        shutting > 0.0 && shutting < PANEL,
        "and back as it shuts, at {shutting}"
    );
    assert!(!page.hears_panel());
    page.play(MS);
    assert_eq!(page.after_top(), 0.0);
    assert_eq!(page.panel_opacity(), 0.0);
}

/// A box that declares its `shown:` before how it comes and goes plays it all the same: in the first time it is shown, and out, inert and keeping its room, when hidden.
#[test]
fn a_box_that_declares_its_shown_first_still_plays_its_presence() {
    let mut page = Page::declared(Declared::ShownFirst, fade(), false);
    page.play(MS + 50);
    assert_eq!(page.panel_opacity(), 0.0, "not drawn while hidden");
    assert_eq!(page.after_top(), 0.0);

    page.set_open(true);
    page.play(MS / 2);
    let entering = page.panel_opacity();
    assert!(entering > 0.0 && entering < 1.0, "fading in, at {entering}");
    page.play(MS);
    assert_eq!(page.panel_opacity(), 1.0);

    page.set_open(false);
    page.play(MS / 2);
    let leaving = page.panel_opacity();
    assert!(
        leaving > 0.0 && leaving < 1.0,
        "drawn partway through its exit, at {leaving}"
    );
    assert!(!page.hears_panel(), "a reader no longer hears it");
    assert!(!page.press_panel(), "a press on it reaches nothing");
    assert_eq!(page.after_top(), PANEL, "it keeps its room meanwhile");
    page.play(MS);
    assert_eq!(page.panel_opacity(), 0.0);
    assert_eq!(page.after_top(), 0.0);
}

/// A box tells it has arrived once its entrance has played to the end, at once where it starts in place, and never for an entrance it left before the end.
#[test]
fn a_box_tells_it_has_arrived_once_its_entrance_has_played() {
    reset_layout_runtime();
    focus::clear();
    motion_core::reset();
    set_surface_size(geometry_core::Size::new(200.0, 200.0));
    let open = signal(true);
    let arrived: Rc<Cell<u32>> = Rc::default();
    let style = move || {
        LayoutStyle::new()
            .width(100.0)
            .height(PANEL)
            .shown(open.get())
    };
    let panel = {
        let arrived = Rc::clone(&arrived);
        StyledContainer::new(style(), |_| RectStyle::default().with_fill(INK), Vec::new())
            .unwrap()
            .on_arrived(move || arrived.set(arrived.get() + 1))
            .presence(Transition::fade(tween(
                Duration::from_millis(MS),
                Easing::Linear,
            )))
            .styled_by(style)
    };
    let column = Container::new(
        LayoutStyle::column().width(200.0).height(200.0),
        vec![box_item(panel)],
    )
    .unwrap();
    compute_layout(
        column.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let _tree = ComponentList::new(column);
    relayout_if_dirty();
    let mut clock = reactive_core::thread_clock_now();
    let mut play = |ms: u64| {
        tick_at(clock);
        clock += Duration::from_millis(ms);
        tick_at(clock);
        relayout_if_dirty();
    };
    assert_eq!(arrived.get(), 1, "drawn with the view, it is there at once");

    open.set(false);
    play(MS);
    open.set(true);
    play(MS / 2);
    assert_eq!(arrived.get(), 1, "halfway in, it has not arrived");
    play(MS);
    assert_eq!(arrived.get(), 2, "its entrance played, it has");

    open.set(false);
    play(MS);
    open.set(true);
    play(MS / 2);
    open.set(false);
    play(MS);
    assert_eq!(arrived.get(), 2, "taken out halfway in, it never arrived");
}
