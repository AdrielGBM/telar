use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::testing::{
    Scoped, advance_time, finger_press, finger_release, finger_tap, mount, moved, named, press,
    release, route, settle_motion,
};
use telar::{
    AccessNode, AlignItems, Children, ComponentList, Container, Direction, Event, JustifyContent,
    LayoutItem, LayoutStyle, NamedKey, Rect, RwSignal, Side, Text, TextRun, box_item,
    relayout_if_dirty, signal, use_theme_tokens,
};

use crate::{ButtonProps, HoverCardProps, HoverTokens, TooltipProps, button, hover_card, tooltip};

/// A desktop window: wider than the theme's breakpoint.
const WIDE: (u32, u32) = (800, 600);
/// A phone held upright: narrower than the theme's breakpoint.
const NARROW: (u32, u32) = (360, 640);

/// What the card holds, which nothing else draws.
const WORDS: &str = "Product designer";

struct Mounted {
    tree: Scoped<ComponentList>,
    presses: Rc<Cell<u32>>,
}

impl Mounted {
    /// A hover card called "Mira Okafor" holding [`WORDS`], whose trigger is a button of the same name counting its presses, opening on `side` and held open while `held` reads true, alone in the middle of a window of `size`.
    fn new(size: (u32, u32), held: RwSignal<bool>, side: Side) -> Self {
        Self::beside(size, held, side, false)
    }

    /// [`new`](Self::new), with a button called "Move" beside the trigger, inside a tooltip saying "Moves the layers" where `hinted`.
    fn beside(size: (u32, u32), held: RwSignal<bool>, side: Side, hinted: bool) -> Self {
        Self::holding(
            size,
            held,
            side,
            hinted,
            crate::test_support::text_body(WORDS),
        )
    }

    /// [`beside`](Self::beside), the card holding `body`.
    fn holding(
        size: (u32, u32),
        held: RwSignal<bool>,
        side: Side,
        hinted: bool,
        body: Children,
    ) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::testing::reset_keyboard();
        let presses = Rc::new(Cell::new(0));
        let counted = Rc::clone(&presses);
        let tree = mount(
            move || {
                let card = hover_card(
                    HoverCardProps::props()
                        .label("Mira Okafor")
                        .held_open(held)
                        .side(side)
                        .trigger(Children::one(move || {
                            let counted = Rc::clone(&counted);
                            button(
                                ButtonProps::props()
                                    .label("Mira Okafor")
                                    .on_press(move |_| counted.set(counted.get() + 1))
                                    .build(),
                            )
                        }))
                        .children(body)
                        .build(),
                )
                .expect("the card builds");
                let mut row = vec![card];
                if hinted {
                    row.push(
                        tooltip(
                            TooltipProps::props()
                                .description("Moves the layers")
                                .children(Children::one(|| {
                                    button(ButtonProps::props().label("Move").build())
                                }))
                                .build(),
                        )
                        .expect("the hint builds"),
                    );
                }
                centered(row)
            },
            size.0,
            size.1,
        );
        let mounted = Self { tree, presses };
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

    fn nodes(&self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn node(&self, role: telar::Role, name: &str) -> Option<AccessNode> {
        self.nodes()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
    }

    fn trigger(&self) -> AccessNode {
        self.node(telar::Role::Button, "Mira Okafor")
            .expect("the trigger")
    }

    fn middle_of(&self, role: telar::Role, name: &str) -> (f32, f32) {
        let rect = self.node(role, name).expect("the node is read").rect;
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    fn at_trigger(&self) -> (f32, f32) {
        self.middle_of(telar::Role::Button, "Mira Okafor")
    }

    /// Where the card stands, `None` while it is away.
    fn card(&self) -> Option<Rect> {
        self.node(telar::Role::Dialog, "Mira Okafor")
            .map(|node| node.rect)
    }

    fn shows(&self) -> bool {
        self.card().is_some()
    }

    /// Whether `words` are drawn, which a reader hears nothing of while a modal layer covers them.
    fn draws(&self, words: &str) -> bool {
        crate::test_support::find_text(&self.tree.commands(), words)
    }

    fn rest_on_trigger(&mut self) {
        let (x, y) = self.at_trigger();
        self.send(&[moved(x, y)]);
        self.hold(open_delay());
    }

    fn tab(&mut self) {
        self.send(&[named(NamedKey::Tab)]);
    }

    fn focused(&self) -> Option<String> {
        self.nodes()
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
    }

    fn scrim_drawn(&self) -> bool {
        let scrim = Some(crate::shared::overlay().into());
        self.tree.commands().iter().any(|command| {
            matches!(command, telar::DrawCommand::Rect { style, .. } if style.fill == scrim)
        })
    }
}

/// `items` side by side in the middle of the window.
fn centered(items: Vec<Box<dyn LayoutItem>>) -> Box<dyn LayoutItem> {
    box_item(
        Container::new(
            LayoutStyle::row()
                .gap(16.0)
                .grow(1.0)
                .align(AlignItems::CENTER)
                .justify(JustifyContent::CENTER),
            items,
        )
        .expect("the window's content builds"),
    )
}

fn open_delay() -> Duration {
    HoverTokens::current().open_delay()
}

fn leave_delay() -> Duration {
    HoverTokens::current().leave_delay()
}

/// Touch has no hover: a tap on the trigger does what the trigger does and shows nothing, and a finger held on it shows the card without pressing it.
#[test]
fn a_tap_presses_the_trigger_and_a_long_press_shows_the_card_pressing_nothing() {
    let mut mounted = Mounted::new(WIDE, signal(false), Side::Below);
    let (x, y) = mounted.at_trigger();
    mounted.send(&finger_tap(x, y));
    mounted.hold(Duration::from_secs(1));
    assert_eq!(mounted.presses.get(), 1, "the tap pressed the trigger");
    assert!(!mounted.shows(), "a tap shows no card");

    mounted.send(&[finger_press(x, y)]);
    mounted.hold(use_theme_tokens().motion_long_press());
    assert!(mounted.shows(), "the finger held on it shows the card");
    mounted.send(&[finger_release(x, y)]);
    mounted.hold(Duration::from_secs(1));
    assert_eq!(mounted.presses.get(), 1, "lifting it pressed nothing");
    assert!(mounted.shows(), "and the card stays once it is lifted");
}

/// A long press holds the card as `held_open` does: it is told the card is open, and told again once a press away from the card has put it away.
#[test]
fn a_long_press_holds_the_card_until_a_press_away_puts_it_away() {
    let held = signal(false);
    let mut mounted = Mounted::new(WIDE, held, Side::Below);
    let (x, y) = mounted.at_trigger();
    mounted.send(&[finger_press(x, y)]);
    mounted.hold(use_theme_tokens().motion_long_press());
    mounted.send(&[finger_release(x, y)]);
    assert!(held.get(), "the long press holds it");

    mounted.send(&[press(10.0, 10.0), release(10.0, 10.0)]);
    assert!(!mounted.shows(), "a press away puts it away");
    assert!(!held.get(), "and tells whoever holds it");
}

/// A card held open from outside stays while no pointer or keyboard is near it, and Escape with the keyboard on its trigger puts it away and writes `held_open` false.
#[test]
fn a_card_held_from_outside_stays_until_escape_puts_it_away() {
    let held = signal(true);
    let mut mounted = Mounted::new(WIDE, held, Side::Below);
    mounted.hold(Duration::from_secs(2));
    assert!(mounted.shows(), "held, it shows with nothing near it");

    mounted.tab();
    assert_eq!(mounted.focused().as_deref(), Some("Mira Okafor"));
    mounted.send(&[named(NamedKey::Escape)]);
    assert!(!mounted.shows(), "Escape puts it away");
    assert!(!held.get(), "and writes `held_open` false");
    assert_eq!(
        mounted.focused().as_deref(),
        Some("Mira Okafor"),
        "the keyboard stays on the trigger"
    );
}

/// What the card holds is extra: the trigger is heard as itself alone, described by nothing the card says and opening nothing a reader is told of, while the card is a dialog of its own called by its label.
#[test]
fn a_reader_does_not_hear_the_card_as_part_of_its_trigger() {
    let mut mounted = Mounted::new(WIDE, signal(false), Side::Below);
    mounted.rest_on_trigger();
    assert!(mounted.shows());
    let trigger = mounted.trigger();
    assert_eq!(trigger.description, None);
    assert_eq!(trigger.expanded, None);
    assert_eq!(trigger.has_popup, None);
    assert_eq!(trigger.controls, None);
    let words = mounted
        .node(telar::Role::Label, WORDS)
        .expect("what the card holds is read");
    let card = mounted
        .node(telar::Role::Dialog, "Mira Okafor")
        .expect("the card is read");
    assert!(!card.modal, "the card shuts nothing out");
    let nodes = mounted.nodes();
    let parent = words.parent.map(|at| nodes[at].role.clone());
    assert_eq!(
        parent,
        Some(telar::Role::Dialog),
        "the words are read inside the card"
    );
}

/// The pointer resting on a neighboring hint shows no card at once: a hint and a card are not neighbors, so the card waits its delay.
#[test]
fn a_hint_shown_does_not_hand_the_pointer_to_a_card_at_once() {
    let mut mounted = Mounted::beside(WIDE, signal(false), Side::Below, true);
    let (x, y) = mounted.middle_of(telar::Role::Button, "Move");
    mounted.send(&[moved(x, y)]);
    mounted.hold(open_delay());
    assert!(
        mounted
            .nodes()
            .iter()
            .any(|node| node.description.as_deref() == Some("Moves the layers")),
        "the hint shows"
    );

    let (x, y) = mounted.at_trigger();
    mounted.send(&[moved(x, y)]);
    assert!(!mounted.shows(), "the card waits its own delay");
    mounted.hold(open_delay());
    assert!(mounted.shows());
}

/// A card put away by Escape stays away while the pointer rests on its trigger and while the keyboard stays there, and shows again once both have left and the pointer comes back.
#[test]
fn a_card_put_away_comes_back_only_once_the_pointer_and_the_keyboard_have_left() {
    let mut mounted = Mounted::beside(WIDE, signal(false), Side::Below, true);
    mounted.rest_on_trigger();
    assert!(mounted.shows());
    let (x, y) = mounted.at_trigger();
    mounted.send(&[press(x, y), release(x, y)]);
    assert_eq!(
        mounted.presses.get(),
        1,
        "the trigger's own press does its thing"
    );
    assert!(mounted.shows(), "and leaves the card where it is");
    mounted.send(&[named(NamedKey::Escape)]);
    assert!(!mounted.shows(), "Escape puts it away");
    mounted.hold(open_delay() * 2);
    assert!(
        !mounted.shows(),
        "and it stays away under the resting pointer"
    );

    mounted.send(&[moved(10.0, 10.0)]);
    mounted.hold(leave_delay());
    mounted.send(&[moved(x, y)]);
    mounted.hold(open_delay());
    assert!(!mounted.shows(), "the keyboard is still on the trigger");

    mounted.send(&[moved(10.0, 10.0)]);
    mounted.tab();
    assert_eq!(mounted.focused().as_deref(), Some("Move"));
    mounted.hold(leave_delay());
    mounted.send(&[moved(x, y)]);
    mounted.hold(open_delay());
    assert!(mounted.shows(), "back once both had left");
}

/// A pointer that leaves the window from over the card is heading nowhere: the card stays the theme's `leave_delay`, as for a pointer gone anywhere else, and no longer.
#[test]
fn a_pointer_leaving_the_window_from_the_card_lets_it_go_after_the_leave_delay() {
    let mut mounted = Mounted::new(WIDE, signal(false), Side::Below);
    mounted.rest_on_trigger();
    let card = mounted.card().expect("the pointer rested on the trigger");
    let (x, y) = (card.x + card.width / 2.0, card.y + card.height / 2.0);
    mounted.send(&[moved(x, y)]);
    mounted.hold(Duration::from_secs(1));
    assert!(mounted.shows(), "the pointer crossed into the card");

    mounted.send(&[Event::CursorLeft]);
    mounted.hold(leave_delay() / 2);
    assert!(
        mounted.shows(),
        "it stays a moment for a pointer coming back"
    );
    mounted.hold(leave_delay() / 2);
    assert!(!mounted.shows(), "and goes once the leave delay is over");
}

/// On a narrow window resting on the trigger shows nothing, since a sheet would cover the page: a card held open stands on a sheet over a scrim, which a press on puts away.
#[test]
fn on_a_narrow_window_only_a_held_card_shows_on_a_sheet() {
    let held = signal(false);
    let mut mounted = Mounted::new(NARROW, held, Side::Below);
    mounted.rest_on_trigger();
    mounted.hold(Duration::from_secs(1));
    assert!(!mounted.shows(), "resting shows nothing on a narrow window");
    let trigger = mounted.at_trigger();

    held.set(true);
    mounted.settle();
    assert!(mounted.shows(), "held, it shows");
    assert!(mounted.scrim_drawn(), "on a sheet over a scrim");
    let card = mounted.card().expect("the card");
    assert!(
        card.y + card.height >= NARROW.1 as f32 - 1.0,
        "pinned to the bottom of the window: {card:?}"
    );

    let (x, y) = trigger;
    mounted.send(&[press(x, y), release(x, y)]);
    assert!(
        !mounted.shows(),
        "a press on the scrim over the trigger puts it away"
    );
    assert!(!held.get());
    assert_eq!(
        mounted.presses.get(),
        0,
        "and does not reach the trigger under it"
    );
}

/// A card at the start or the end of its trigger takes the side the surface reads it on: at the end it stands right of the trigger left to right, and left of it right to left.
#[test]
fn a_card_at_the_end_takes_the_side_the_surface_reads_it_on() {
    for (direction, after) in [(Direction::Ltr, true), (Direction::Rtl, false)] {
        crate::test_support::fresh_layout_runtime();
        telar::set_direction(direction);
        let mounted = Mounted::new(WIDE, signal(true), Side::End);
        let trigger = mounted.trigger().rect;
        let card = mounted.card().expect("held, it shows");
        telar::set_direction(Direction::Ltr);
        match after {
            true => assert!(card.x >= trigger.x + trigger.width, "{card:?} {trigger:?}"),
            false => assert!(card.x + card.width <= trigger.x, "{card:?} {trigger:?}"),
        }
    }
}

/// A name in a sentence whose card is open keeps it as another name arrives after it, the sentence still one paragraph.
#[test]
fn a_card_open_over_a_name_among_words_stays_as_another_name_arrives_after_it() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::testing::reset_keyboard();
    let names = signal(vec!["Mira Okafor"]);
    let tree = mount(
        move || {
            let paragraph = Text::runs(
                vec![
                    TextRun::new(|| "By ".to_string()),
                    TextRun::each(
                        move || names.get(),
                        |name| *name,
                        |name| {
                            let name = name.peek();
                            let card = hover_card(
                                HoverCardProps::props()
                                    .label(name)
                                    .trigger(Children::one(move || {
                                        button(ButtonProps::props().label(name).build())
                                    }))
                                    .children(crate::test_support::text_body(WORDS))
                                    .build(),
                            )?;
                            Ok(vec![
                                TextRun::holding(card),
                                TextRun::new(|| ", ".to_string()),
                            ])
                        },
                    ),
                    TextRun::new(|| "2026".to_string()),
                ],
                LayoutStyle::new(),
                |style| style,
            )
            .expect("the sentence builds");
            centered(vec![box_item(paragraph)])
        },
        WIDE.0,
        WIDE.1,
    );
    let mut mounted = Mounted {
        tree,
        presses: Rc::default(),
    };
    mounted.settle();
    mounted.rest_on_trigger();
    assert!(mounted.shows());

    names.set(vec!["Mira Okafor", "Ada Lovelace"]);
    mounted.settle();

    assert!(mounted.shows(), "the card stays open");
    assert!(
        mounted.node(telar::Role::Button, "Ada Lovelace").is_some(),
        "and the new name is in the sentence"
    );
}

/// A card on whose "More" button a menu of one row opens.
fn with_a_menu() -> Mounted {
    let menu = Children::one(|| {
        crate::menu(
            crate::MenuProps::props()
                .trigger(crate::test_support::menu_trigger("More"))
                .children(crate::test_support::menu_items(&["Mute"]))
                .build(),
        )
    });
    Mounted::holding(WIDE, signal(false), Side::Below, false, menu)
}

/// A menu opened from the card keeps it while the pointer is in the menu, however long, and the card goes as it does once the menu is shut and the pointer is elsewhere.
#[test]
fn a_menu_opened_from_the_card_keeps_the_card() {
    let mut mounted = with_a_menu();
    mounted.rest_on_trigger();
    let (x, y) = mounted.middle_of(telar::Role::Button, "More");
    mounted.send(&[moved(x, y), press(x, y), release(x, y)]);
    let (x, y) = mounted.middle_of(telar::Role::MenuItem, "Mute");
    mounted.send(&[moved(x, y)]);
    mounted.hold(leave_delay() * 4);
    assert!(mounted.draws("More"));
    assert!(mounted.node(telar::Role::MenuItem, "Mute").is_some());

    mounted.send(&[moved(10.0, 10.0)]);
    mounted.hold(leave_delay() * 4);
    assert!(mounted.draws("More"), "the menu is still open");
    mounted.send(&[press(10.0, 10.0), release(10.0, 10.0), moved(12.0, 10.0)]);
    mounted.hold(leave_delay());
    mounted.hold(leave_delay());
    assert!(!mounted.draws("More"));
}

/// So does one opened with the keyboard, which goes back into the card as the menu shuts.
#[test]
fn a_menu_opened_from_the_card_with_the_keyboard_keeps_the_card() {
    let mut mounted = with_a_menu();
    mounted.tab();
    mounted.hold(open_delay());
    mounted.tab();
    assert_eq!(mounted.focused().as_deref(), Some("More"));
    mounted.send(&[named(NamedKey::Enter)]);
    mounted.hold(leave_delay() * 4);
    assert!(mounted.node(telar::Role::MenuItem, "Mute").is_some());
    assert!(mounted.draws("More"));
    mounted.send(&[named(NamedKey::Escape)]);
    assert!(mounted.shows());
    assert_eq!(mounted.focused().as_deref(), Some("More"));
}

/// A pointer on its way into the card is waited for while it draws nearer, however slowly, and not once it stops.
#[test]
fn a_pointer_drawing_nearer_the_card_slowly_keeps_it_and_one_that_stops_does_not() {
    for stops in [false, true] {
        let mut mounted = Mounted::new(WIDE, signal(false), Side::Below);
        mounted.rest_on_trigger();
        let trigger = mounted.trigger().rect;
        let card = mounted.card().expect("the pointer rested on the trigger");
        let x = trigger.x + trigger.width / 2.0;
        let (from, to) = (trigger.y + trigger.height, card.y);
        mounted.send(&[moved(x, from - 0.5)]);
        let steps = 6;
        for step in 0..steps {
            let along = match stops {
                true => 0.5,
                false => (step as f32 + 0.5) / steps as f32,
            };
            mounted.send(&[moved(x, from + (to - from) * along)]);
            mounted.hold(HoverTokens::current().close_delay() * 4 / 5);
        }
        mounted.hold(leave_delay());
        match stops {
            true => assert!(!mounted.shows()),
            false => {
                mounted.send(&[moved(x, card.y + 4.0)]);
                mounted.hold(leave_delay() * 2);
                assert!(mounted.shows());
            }
        }
    }
}

#[test]
fn a_card_taller_than_the_window_scrolls_what_it_holds_and_the_keyboard_reaches_it() {
    let mut mounted = Mounted::holding(
        WIDE,
        signal(true),
        Side::Below,
        false,
        crate::test_support::tall_body(60),
    );
    let card = mounted.card().expect("the card shows");
    assert!(
        card.y >= 0.0 && card.y + card.height <= WIDE.1 as f32,
        "{card:?}"
    );
    crate::test_support::assert_the_bar_stands_beside_the_lines(&mounted.tree);

    let first = |mounted: &Mounted| {
        telar::testing::drawn_text(&mounted.tree, "Line 0").map(|drawn| drawn.rect.y)
    };
    let before = first(&mounted);
    mounted.tab();
    mounted.tab();
    mounted.send(&[named(NamedKey::End)]);
    assert_ne!(first(&mounted), before, "the keyboard scrolls the card");
}

#[test]
fn a_card_with_no_trigger_shows_beside_the_rect_it_is_given_while_held() {
    crate::test_support::fresh_layout_runtime();
    let held = telar::signal(false);
    let tree = telar::testing::mount(
        || {
            crate::hover_card(
                crate::HoverCardProps::props()
                    .held_open(held)
                    .label("Ada")
                    .anchor(telar::Rect::new(200.0, 40.0, 30.0, 20.0))
                    .children(crate::test_support::text_body("Mathematician"))
                    .build(),
            )
            .unwrap()
        },
        800,
        600,
    );
    assert!(!telar::testing::find_text(&tree, "Mathematician"));
    held.set(true);
    telar::relayout_if_dirty();
    telar::testing::settle_motion();
    telar::relayout_if_dirty();
    let card = telar::testing::rect_of(&tree, "Mathematician").expect("the card is drawn");
    assert!(
        card.y > 60.0 && card.x < 230.0 && card.x + card.width > 200.0,
        "{card:?}"
    );
}
