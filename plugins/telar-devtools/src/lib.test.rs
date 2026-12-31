use std::cell::Cell;

use telar::backend::{
    GuestPanic, PanelBlock, PanelControl, PanelFact, PanelHistory, PanelInfo, PanelKey,
    PanelReport, PanelTone,
};
use telar::testing::{key_with, moved, named, press, release};
use telar::{Delivery, Insets, Key, ModifiersState, Rect};

use super::*;
use web_time::Instant;

const WIDTH: f32 = 1000.0;
const HEIGHT: f32 = 700.0;
const ERROR: &str = "error[E0425]: cannot find value `count` in this scope\n --> src/app.rs:12:9\n  |\n12 |     count + 1\n  |     ^^^^^ not found in this scope";

fn chord(key: char) -> Event {
    let modifiers = ModifiersState {
        is_ctrl: true,
        is_shift: true,
        ..ModifiersState::default()
    };
    key_with(Key::Char(key), modifiers)
}

/// Every string the overlay draws over an empty app, with where it lands.
fn drawn(dev: &mut DevTools) -> Vec<(String, Rect)> {
    let mut found = Vec::new();
    let frame = dev.on_frame(&[], WIDTH, HEIGHT, false);
    telar::backend::for_each_with_matrix(&frame, |command, matrix| {
        if let DrawCommand::Text { text, rect, .. } = command {
            found.push((
                text.to_string(),
                telar::backend::transform_clip_rect(matrix, *rect),
            ));
        }
    });
    found
}

fn texts(dev: &mut DevTools) -> Vec<String> {
    drawn(dev).into_iter().map(|(text, _)| text).collect()
}

fn shows(dev: &mut DevTools, needle: &str) -> bool {
    texts(dev).iter().any(|text| text.contains(needle))
}

/// Whether the overlay draws exactly `text`, as one string.
fn draws(dev: &mut DevTools, text: &str) -> bool {
    texts(dev).iter().any(|drawn| drawn == text)
}

fn center_of(dev: &mut DevTools, needle: &str) -> (f32, f32) {
    let (_, rect) = drawn(dev)
        .into_iter()
        .find(|(text, _)| text == needle)
        .unwrap_or_else(|| panic!("{needle:?} is not drawn"));
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// Where the overlay's control named `name` is, as a reader is told: a button drawn as an icon has no text of its own.
fn control(dev: &mut DevTools, name: &str) -> Option<Rect> {
    let frame = dev.on_frame(&[], WIDTH, HEIGHT, false);
    telar::inspect::snapshot(&frame)
        .into_iter()
        .find(|node| node.name == name && node.role == telar::Role::Button)
        .map(|node| node.rect)
}

fn press_control(dev: &mut DevTools, name: &str) -> OverlayResponse {
    let rect = control(dev, name).unwrap_or_else(|| panic!("a {name} button"));
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    dev.on_event(&moved(x, y));
    drawn(dev);
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y))
}

/// A failed build with two errors in `.rsx` files.
fn two_errors() -> BuildOutcome {
    let error = |message: &str, file: &str, line: u32| telar::backend::BuildError {
        message: message.into(),
        at: Some(telar::backend::SourceSpot {
            file: file.into(),
            line,
            columns: Some(9..14),
        }),
        excerpt: Some(telar::backend::SourceExcerpt {
            first_line: line,
            lines: vec!["    count + 1".into()],
        }),
        notes: vec![],
    };
    BuildOutcome::Failed(telar::backend::BuildReport {
        errors: vec![
            error("cannot find value `count` in this scope", "src/app.rsx", 12),
            error("mismatched types", "src/totals.rsx", 4),
        ],
        text: ERROR.into(),
    })
}

fn node(id: u64, name: &'static str, depth: usize, rect: Rect) -> SegmentNodeInfo {
    SegmentNodeInfo {
        id,
        name: name.into(),
        depth,
        rect,
        padding: Insets::new(4.0, 8.0, 4.0, 8.0),
        margin: Insets::default(),
        border: Insets::new(1.0, 1.0, 1.0, 1.0),
        gap: Size::new(6.0, 0.0),
    }
}

fn walk() -> Vec<SegmentNodeInfo> {
    vec![
        node(0, "AppRoot", 0, Rect::new(0.0, 0.0, WIDTH, HEIGHT)),
        node(1, "Column", 1, Rect::new(500.0, 100.0, 300.0, 200.0)),
        node(2, "SaveButton", 2, Rect::new(520.0, 120.0, 120.0, 32.0)),
        node(3, "Caption", 1, Rect::new(500.0, 320.0, 200.0, 20.0)),
    ]
}

#[test]
fn the_badge_shows_the_frame_rate() {
    let mut dev = devtools();
    dev.on_frame(&[], WIDTH, HEIGHT, true);
    let text = texts(&mut dev);
    assert!(text.iter().any(|t| t == "DEV"), "{text:?}");
    assert!(text.iter().any(|t| t == "1 fps"), "{text:?}");
}

#[test]
fn the_chords_toggle_the_overlay_and_still_reach_the_app() {
    let mut dev = devtools();
    dev.set_renderer_info("software", true);
    drawn(&mut dev);
    assert_eq!(
        dev.on_event(&chord('b')),
        OverlayResponse {
            consumed: false,
            action: Some(DevAction::ToggleBackend),
        }
    );

    assert!(!shows(&mut dev, "Telar devtools"));
    assert_eq!(
        dev.on_event(&chord('d')),
        OverlayResponse {
            consumed: false,
            action: Some(DevAction::Redraw),
        }
    );
    assert!(
        shows(&mut dev, "Telar devtools"),
        "Ctrl+Shift+D opens the panel"
    );

    assert!(!draws(&mut dev, "0 components"));
    assert!(!dev.on_event(&chord('I')).consumed);
    assert!(
        draws(&mut dev, "0 components"),
        "Ctrl+Shift+I opens the inspector"
    );

    dev.on_event(&chord('d'));
    dev.on_event(&chord('i'));
    assert!(
        !shows(&mut dev, "Telar devtools"),
        "and the chords close them"
    );
    assert!(!draws(&mut dev, "0 components"));

    let plain = key_with(Key::Char('i'), ModifiersState::default());
    assert_eq!(dev.on_event(&plain), OverlayResponse::IGNORED);
}

#[test]
fn a_chord_held_down_toggles_the_overlay_once() {
    let mut dev = devtools();
    drawn(&mut dev);
    let Event::KeyPressed(press) = chord('d') else {
        unreachable!("a chord is a key press")
    };
    dev.on_event(&Event::KeyPressed(press.clone()));
    dev.on_event(&Event::KeyPressed(press.repeated()));
    assert!(shows(&mut dev, "Telar devtools"));
}

#[test]
fn the_badge_leads_to_the_inspector_with_presses_alone() {
    let mut dev = devtools();
    press_control(&mut dev, "Devtools panel");
    press_control(&mut dev, "Inspector");
    assert!(draws(&mut dev, "0 components"), "the inspector opened");

    press_control(&mut dev, "Inspector");
    assert!(
        !draws(&mut dev, "0 components"),
        "and it closes the same way"
    );
}

#[test]
fn the_panel_switches_the_renderer_as_its_chord_does() {
    let mut dev = devtools();
    dev.set_renderer_info("software", true);
    press_control(&mut dev, "Devtools panel");
    assert_eq!(
        press_control(&mut dev, "Switch renderer"),
        OverlayResponse {
            consumed: true,
            action: Some(DevAction::ToggleBackend),
        }
    );
    assert_eq!(
        dev.on_event(&moved(WIDTH / 2.0, HEIGHT / 2.0)).action,
        Some(DevAction::Redraw),
        "it is asked for once"
    );
}

#[test]
fn the_panel_closes_itself_as_its_chord_does() {
    let mut dev = devtools();
    press_control(&mut dev, "Devtools panel");
    press_control(&mut dev, "This panel");
    assert!(!shows(&mut dev, "Telar devtools"));
}

#[test]
fn the_chords_it_answers_are_the_keys_it_keeps_from_the_host() {
    let mut dev = devtools();
    let held = telar::ChordModifiers::CTRL | telar::ChordModifiers::SHIFT;
    let panels =
        ConsumedKeys::character('d').chord(held) | ConsumedKeys::character('i').chord(held);
    dev.set_renderer_info("document", false);
    assert_eq!(dev.command_keys(), panels);
    dev.set_renderer_info("software", true);
    let switch = ConsumedKeys::character('b').chord(held);
    assert_eq!(dev.command_keys(), panels | switch);
}

#[test]
fn the_panel_names_the_backend_that_is_drawing_and_follows_a_switch() {
    let mut dev = devtools();
    dev.on_event(&chord('d'));
    assert!(shows(&mut dev, "Starting"));
    dev.set_renderer_info("software", true);
    assert!(shows(&mut dev, "software"));
    dev.set_renderer_info("hardware (wgpu)", true);
    let text = texts(&mut dev);
    assert!(text.iter().any(|t| t == "hardware (wgpu)"), "{text:?}");
    assert!(!text.iter().any(|t| t == "software"), "{text:?}");
}

/// A page and a terminal draw with the one renderer they were installed with.
#[test]
fn where_there_is_nothing_to_switch_to_neither_the_panel_nor_a_chord_offers_it() {
    let mut dev = devtools();
    dev.set_renderer_info("document", false);
    dev.on_event(&chord('d'));
    assert!(shows(&mut dev, "document"));
    assert!(!shows(&mut dev, "Switch renderer"));
    assert_ne!(
        dev.on_event(&chord('b')).action,
        Some(DevAction::ToggleBackend)
    );
}

#[test]
fn the_inspector_lists_the_mounted_components_nested() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    let text = texts(&mut dev);
    for name in ["AppRoot", "Column", "SaveButton", "Caption", "4 components"] {
        assert!(text.iter().any(|t| t == name), "{name} is listed: {text:?}");
    }
    let (_, column) = center_of(&mut dev, "Column");
    let (_, button) = center_of(&mut dev, "SaveButton");
    let (_, caption) = center_of(&mut dev, "Caption");
    assert!(
        column < button && button < caption,
        "in walk order, every branch open"
    );
    assert!(
        shows(&mut dev, "0 · #0"),
        "with the outermost one chosen, so its details are shown"
    );
}

#[test]
fn choosing_a_component_shows_its_box_and_marks_it_over_the_app() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    let (x, y) = center_of(&mut dev, "SaveButton");
    assert!(dev.on_event(&press(x, y)).consumed);
    dev.on_event(&release(x, y));

    let text = texts(&mut dev);
    for fact in ["520, 120", "120 × 32", "4 8 4 8", "6 × 0", "2 · #2"] {
        assert!(text.iter().any(|t| t == fact), "{fact} is shown: {text:?}");
    }
    let frame = dev.on_frame(&[], WIDTH, HEIGHT, false);
    let marked = frame.iter().any(|command| {
        matches!(command, DrawCommand::Rect { rect, .. } if *rect == Rect::new(520.0, 120.0, 120.0, 32.0))
    });
    assert!(marked, "the chosen component is outlined over the app");
}

#[test]
fn a_press_on_the_badge_is_the_overlays_and_one_elsewhere_is_the_apps() {
    let mut dev = devtools();
    drawn(&mut dev);
    assert_eq!(
        dev.on_event(&press(WIDTH / 2.0, HEIGHT / 2.0)),
        OverlayResponse::IGNORED
    );

    let (x, y) = center_of(&mut dev, "DEV");
    let badge = dev.on_event(&press(x, y));
    assert!(badge.consumed, "the badge press is the overlay's");
    assert_eq!(badge.action, Some(DevAction::Redraw));
    assert!(
        dev.on_event(&release(x, y)).consumed,
        "and so is its release"
    );
    assert!(shows(&mut dev, "Telar devtools"), "and it opens the panel");

    let (x, y) = center_of(&mut dev, "Telar devtools");
    assert!(
        dev.on_event(&press(x, y)).consumed,
        "a press on the panel too"
    );
    dev.on_event(&release(x, y));
    assert!(dev.on_event(&moved(x, y)).consumed, "and a move over it");
    assert!(!dev.on_event(&moved(WIDTH / 2.0, HEIGHT / 2.0)).consumed);
}

#[test]
fn the_inspector_takes_presses_on_its_drawer_and_leaves_the_rest_of_the_window() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    let (x, y) = center_of(&mut dev, "4 components");
    assert!(dev.on_event(&press(x, y)).consumed, "over the drawer");
    dev.on_event(&release(x, y));
    assert!(
        !dev.on_event(&press(WIDTH * 0.75, HEIGHT / 2.0)).consumed,
        "beside it the app is pressed"
    );
}

#[test]
fn the_keyboard_reaches_the_overlay_only_while_a_panel_holds_focus() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    let down = named(telar::NamedKey::ArrowDown);
    assert!(
        !dev.on_event(&down).consumed,
        "nothing of the overlay's is focused"
    );

    let (x, y) = center_of(&mut dev, "Column");
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    drawn(&mut dev);
    assert!(dev.on_event(&down).consumed, "the tree walks its rows");

    dev.on_event(&press(WIDTH * 0.75, HEIGHT / 2.0));
    drawn(&mut dev);
    assert!(
        !dev.on_event(&down).consumed,
        "a press on the app hands the keyboard back"
    );
}

/// Focus moved by the browser's own Tab to the overlay's button named `name`: a document draws it as an element of its own, which it tells apart from the app's by the surface around it.
fn tabbed_to(dev: &mut DevTools, name: &str) -> Event {
    let frame = dev.on_frame(&[], WIDTH, HEIGHT, false);
    let button = telar::inspect::snapshot(&frame)
        .into_iter()
        .find(|node| node.name == name && node.role == telar::Role::Button)
        .unwrap_or_else(|| panic!("a {name} button"));
    Event::InSurface {
        surface: button.origin.surface.expect("the overlay is a surface"),
        event: Box::new(Event::BoxFocused {
            box_id: button.origin.element.expect("the button is a box"),
        }),
    }
}

#[test]
fn a_document_tabbing_to_the_overlay_hands_it_the_keyboard_until_it_tabs_to_the_app() {
    let mut dev = devtools();
    let enter = named(telar::NamedKey::Enter);
    let tabbed = tabbed_to(&mut dev, "Devtools panel");
    dev.on_event(&tabbed);
    assert!(dev.on_event(&enter).consumed);
    assert!(shows(&mut dev, "Inspector"), "the badge opened its panel");

    let on_the_app = Event::BoxFocused {
        box_id: telar::ElementId(1),
    };
    assert!(!dev.on_event(&on_the_app).consumed);
    assert!(!dev.on_event(&enter).consumed, "the keyboard is the app's");
}

#[test]
fn a_change_to_the_overlay_asks_for_a_frame_of_its_own() {
    let mut dev = devtools();
    drawn(&mut dev);
    assert!(!dev.is_dirty(), "a composed overlay has nothing new");
    dev.on_event(&chord('d'));
    assert!(dev.is_dirty(), "an opened panel has to be drawn");
    drawn(&mut dev);
    assert!(!dev.is_dirty());
}

#[test]
fn the_fps_counter_keeps_frames_coming_while_the_app_is_idle() {
    assert!(devtools().needs_frame());
}

#[test]
fn the_overlay_is_drawn_over_the_app() {
    let mut dev = devtools();
    let app = [DrawCommand::PopClip];
    let frame = dev.on_frame(&app, WIDTH, HEIGHT, true);
    assert!(matches!(frame[0], DrawCommand::PopClip), "the app first");
    assert!(frame.len() > app.len(), "then the overlay");
}

#[test]
fn the_overlay_is_marked_as_a_surface_of_its_own() {
    let mut dev = devtools();
    let app = [DrawCommand::PopClip];
    let frame = dev.on_frame(&app, WIDTH, HEIGHT, true);
    assert!(
        matches!(frame[1], DrawCommand::PushSurface { .. }),
        "its boxes are numbered in its own world, so read as the app's they would name the app's boxes"
    );
    assert!(matches!(frame.last(), Some(DrawCommand::PopSurface)));
}

thread_local! {
    static NOW: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn frozen_now() -> Instant {
    NOW.with(|now| match now.get() {
        Some(at) => at,
        None => {
            let at = Instant::now();
            now.set(Some(at));
            at
        }
    })
}

fn devtools() -> DevTools {
    telar::testing::install_test_face();
    DevTools {
        clock: Clock::reading(frozen_now),
        ..DevTools::default()
    }
}

#[test]
fn the_stats_and_the_inspector_drawer_share_the_window_without_covering_each_other() {
    const NARROW: f32 = 680.0;
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('d'));
    dev.on_event(&chord('i'));

    let mut found = Vec::new();
    let frame = dev.on_frame(&[], NARROW, HEIGHT, false);
    telar::backend::for_each_with_matrix(&frame, |command, matrix| {
        if let DrawCommand::Text { text, rect, .. } = command {
            found.push((
                text.to_string(),
                telar::backend::transform_clip_rect(matrix, *rect),
            ));
        }
    });
    let left_of = |name: &str| {
        found
            .iter()
            .find(|(text, _)| text == name)
            .map(|(_, rect)| rect.x)
            .unwrap_or_else(|| panic!("{name:?} is not drawn"))
    };
    // "Inspector" is left out: the stats panel has a row with that label too.
    let drawer_edge = found
        .iter()
        .filter(|(text, _)| ["4 components", "Close", "Column"].contains(&text.as_str()))
        .map(|(_, rect)| rect.x + rect.width)
        .fold(0.0, f32::max);
    assert!(drawer_edge > 0.0, "the drawer is drawn");
    for name in ["DEV", "Telar devtools"] {
        assert!(
            left_of(name) >= drawer_edge,
            "{name:?} starts at {} inside the drawer, which ends at {drawer_edge}",
            left_of(name)
        );
    }
    assert_eq!(
        found.iter().filter(|(text, _)| text == "DEV").count(),
        1,
        "one badge, not one per place"
    );
}

#[test]
fn the_accessibility_tab_asks_for_the_windows_audit_and_shows_it() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    drawn(&mut dev);
    assert!(!dev.wants_access(), "the components tab reads no audit");

    let (x, y) = center_of(&mut dev, "Accessibility");
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    assert!(
        shows(&mut dev, "Nothing to show"),
        "until the runner reports, there is nothing to show"
    );
    assert!(
        dev.wants_access(),
        "the accessibility tab asks for the audit"
    );

    dev.on_access(&[telar::AccessNode {
        role_description: None,
        id: Some(telar::AccessId::own(telar::FocusId(4))),
        origin: telar::AccessOrigin {
            surface: None,
            element: None,
            part: telar::AccessPart::Words,
            nth: 0,
        },
        parent: None,
        role: telar::Role::Button,
        name: String::new(),
        rect: Rect::new(520.0, 120.0, 120.0, 32.0),
        focused: false,
        enabled: true,
        toggled: None,
        value: None,
        description: None,
        invalid: false,
        required: false,
        readonly: false,
        busy: false,
        lang: None,
        direction: None,
        orientation: None,
        expanded: None,
        checked: None,
        position: None,
        active_descendant: None,
        controls: None,
        has_popup: None,
        keyboard_shortcut: None,
        sort: None,
        multiselectable: false,
        current: None,
        modal: false,
        selection: None,
        line_starts: Vec::new(),
        supports: Default::default(),
        utterance: None,
        silent: false,
    }]);
    dev.on_violations(&[telar::AccessViolation::new(
        telar::AccessRule::UnnamedControl,
        "a button has no name, so a reader announces only its role",
        Some(Rect::new(520.0, 120.0, 120.0, 32.0)),
    )]);
    let text = texts(&mut dev);
    for expected in [
        "1 error · 0 warnings",
        "a button has no name, so a reader announces only its role",
        "No name",
    ] {
        assert!(
            text.iter().any(|t| t == expected),
            "{expected:?} is shown: {text:?}"
        );
    }

    dev.on_event(&chord('i'));
    drawn(&mut dev);
    assert!(!dev.wants_access(), "a closed drawer reads nothing");
}

#[test]
fn a_secondary_press_on_a_component_offers_to_open_or_shut_the_tree() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    let (x, y) = center_of(&mut dev, "Column");
    let button = telar::PointerButton::Secondary;
    let source = telar::PointerSource::Mouse;
    let (x, y) = (x as f64, y as f64);
    dev.on_event(&telar::Event::PointerPressed {
        x,
        y,
        button,
        source: source.clone(),
        count: None,
    });
    dev.on_event(&telar::Event::PointerReleased {
        x,
        y,
        button,
        source,
        delivery: Delivery::Direct,
    });
    let text = texts(&mut dev);
    for row in ["Expand", "Collapse", "Expand all", "Collapse all"] {
        assert!(text.iter().any(|t| t == row), "{row} is offered: {text:?}");
    }
    let (x, y) = center_of(&mut dev, "Collapse all");
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    telar::testing::settle_motion();
    let text = texts(&mut dev);
    assert!(
        !text.iter().any(|t| t == "Column"),
        "the tree is shut down to its root: {text:?}"
    );
}

#[test]
fn a_press_on_the_drawer_away_from_its_controls_hands_the_keyboard_back() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    let down = named(telar::NamedKey::ArrowDown);
    let (x, y) = center_of(&mut dev, "Column");
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    drawn(&mut dev);
    assert!(dev.on_event(&down).consumed, "the tree holds the keyboard");

    let (x, y) = center_of(&mut dev, "4 components");
    let pressed = dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    drawn(&mut dev);
    assert!(pressed.consumed, "the press is the drawer's");
    assert!(
        !dev.on_event(&down).consumed,
        "a press on nothing focusable in the drawer lets its keyboard go"
    );
}

/// A failed build is shown one error at a time, with where it is, until a build lands.
#[test]
fn the_panel_shows_each_error_of_a_failed_build_until_a_build_lands() {
    let mut dev = devtools();
    assert!(!shows(&mut dev, "Build failed"));
    dev.set_build_outcome(two_errors());
    assert!(shows(&mut dev, "Build failed"));
    assert!(shows(&mut dev, "cannot find value `count` in this scope"));
    assert!(control(&mut dev, "src/app.rsx:12:9").is_some() || shows(&mut dev, "src/app.rsx:12:9"));
    assert!(draws(&mut dev, "1 of 2"));
    assert!(!shows(&mut dev, "mismatched types"));

    press_control(&mut dev, "Next error");
    assert!(shows(&mut dev, "mismatched types"));
    assert!(draws(&mut dev, "2 of 2"));

    dev.set_build_outcome(BuildOutcome::Loaded);
    assert!(!shows(&mut dev, "Build failed"), "a landed build clears it");
}

/// A failure with nothing to point at is shown as the text it left.
#[test]
fn a_failure_with_nothing_to_point_at_is_shown_as_its_text() {
    let mut dev = devtools();
    dev.set_build_outcome(BuildOutcome::Failed(
        telar::backend::BuildReport::from_text(ERROR),
    ));
    assert!(shows(&mut dev, "Build failed"));
    assert!(
        shows(&mut dev, "src/app.rs:12:9"),
        "the compiler's report is shown"
    );
}

/// Folded away, a failure leaves its count in the corner, which opens it again; the same failure arriving again stays folded, and a different one opens.
#[test]
fn a_folded_failure_waits_in_the_corner_until_asked_for_or_replaced() {
    let mut dev = devtools();
    dev.set_build_outcome(two_errors());
    press_control(&mut dev, "Fold away");
    assert!(
        !shows(&mut dev, "cannot find value `count`"),
        "the panel is folded"
    );
    assert!(
        control(&mut dev, "2 errors").is_some(),
        "its count is in the corner"
    );

    dev.set_build_outcome(two_errors());
    assert!(
        !shows(&mut dev, "cannot find value `count`"),
        "the same failure stays folded"
    );

    press_control(&mut dev, "2 errors");
    assert!(
        shows(&mut dev, "cannot find value `count`"),
        "asked for, it opens"
    );

    press_control(&mut dev, "Fold away");
    dev.set_build_outcome(BuildOutcome::Failed(
        telar::backend::BuildReport::from_text(ERROR),
    ));
    assert!(
        shows(&mut dev, "Build failed"),
        "a different failure opens it"
    );
}

/// An app that stopped runs nothing behind the panel, so there is nothing to fold it away for; a build that fails after it is what is shown, since compiling is what gets the app running again.
#[test]
fn the_panel_says_the_app_panicked_and_where_until_a_build_lands() {
    let mut dev = devtools();
    dev.set_app_stop(Some(GuestStop::Panicked(GuestPanic {
        message: "RUNTIME is already borrowed".to_owned(),
        location: Some("src/counter.rs:14:9".to_owned()),
    })));
    assert!(shows(&mut dev, "App panicked"));
    assert!(shows(&mut dev, "src/counter.rs:14:9"), "where it panicked");
    assert!(
        shows(&mut dev, "RUNTIME is already borrowed"),
        "what it said"
    );
    assert!(control(&mut dev, "Fold away").is_none());

    dev.set_build_outcome(two_errors());
    assert!(shows(&mut dev, "Build failed"));
    assert!(!shows(&mut dev, "App panicked"));

    dev.set_build_outcome(BuildOutcome::Loaded);
    dev.set_app_stop(None);
    assert!(!shows(&mut dev, "App panicked"), "a landed build clears it");
    assert!(!shows(&mut dev, "Build failed"));
}

/// A build the app would not load compiled, so it is not said the way a failed build is.
#[test]
fn the_panel_says_why_a_build_that_compiled_was_not_loaded_until_one_lands() {
    let mut dev = devtools();
    dev.set_build_outcome(BuildOutcome::Refused(
        "/t/libapp.so: it was built against another telar than this host: restart the session"
            .to_owned(),
    ));
    assert!(shows(&mut dev, "Reload refused"));
    assert!(shows(&mut dev, "restart the session"), "why it was refused");
    assert!(!shows(&mut dev, "Build failed"));

    dev.set_build_outcome(BuildOutcome::Loaded);
    assert!(
        !shows(&mut dev, "Reload refused"),
        "a landed build clears it"
    );
}

/// Each hint says what the app runs now, so a refusal and a failure shown together would contradict each other.
#[test]
fn the_panel_shows_only_what_the_latest_build_came_to() {
    let mut dev = devtools();
    dev.set_build_outcome(BuildOutcome::Refused(
        "/t/libapp.so: restart the session".to_owned(),
    ));
    dev.set_build_outcome(two_errors());
    assert!(shows(&mut dev, "Build failed"));
    assert!(!shows(&mut dev, "Reload refused"), "the refusal is over");

    dev.set_build_outcome(BuildOutcome::Refused(
        "/t/libapp.so: restart the session".to_owned(),
    ));
    assert!(shows(&mut dev, "Reload refused"));
    assert!(!shows(&mut dev, "Build failed"), "the failure is over");
}

/// A build that answers in a way this host cannot read is not fixed by saving again, so it is not said the way a panic is: it asks for a restart.
#[test]
fn the_panel_asks_for_a_restart_when_the_app_cannot_be_read() {
    let mut dev = devtools();
    dev.set_app_stop(Some(GuestStop::Unreadable(
        "unknown Role tag 48".to_owned(),
    )));
    assert!(shows(&mut dev, "Out of step with this host"));
    assert!(
        shows(&mut dev, "unknown Role tag 48"),
        "what could not be read"
    );
    assert!(!shows(&mut dev, "App panicked"));

    dev.set_app_stop(None);
    assert!(!shows(&mut dev, "Out of step with this host"));
}

#[test]
fn a_failures_panel_takes_the_presses_on_it_and_leaves_the_rest_of_the_window_to_the_app() {
    let mut dev = devtools();
    dev.set_build_outcome(two_errors());
    let (x, y) = center_of(&mut dev, "Build failed");
    assert!(dev.on_event(&press(x, y)).consumed, "on the panel");
    dev.on_event(&release(x, y));
    assert!(
        !dev.on_event(&press(WIDTH / 20.0, HEIGHT / 2.0)).consumed,
        "beside it the app is pressed"
    );
}

/// The layer the panel of a failure stands in spans the window whether or not there is a panel, and lies over the drawer: empty, it leaves the drawer its presses.
#[test]
fn the_drawer_takes_its_presses_under_the_layer_of_a_failure_that_is_not_shown() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    press_control(&mut dev, "Close");
    assert!(!shows(&mut dev, "4 components"), "the drawer closed");
}

/// The layer of a failure that is shown takes only the presses on its panel: the badge under it, beside the panel, still opens the stats.
#[test]
fn the_badge_takes_its_presses_under_the_layer_of_a_failure_that_is_shown() {
    let mut dev = devtools();
    dev.set_build_outcome(two_errors());
    assert!(shows(&mut dev, "Build failed"));
    press_control(&mut dev, "Devtools panel");
    assert!(shows(&mut dev, "Telar devtools"), "the stats opened");
}

#[test]
fn the_panel_and_the_inspector_drawer_share_the_window_without_covering_each_other() {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.set_build_outcome(two_errors());
    let (alone, _) = center_of(&mut dev, "Build failed");

    dev.on_event(&chord('i'));
    let found = drawn(&mut dev);
    let panel = found
        .iter()
        .find(|(text, _)| text == "Build failed")
        .map(|(_, rect)| *rect)
        .expect("the panel stays while the inspector is open");
    let drawer_edge = found
        .iter()
        .filter(|(text, _)| ["Inspector", "4 components", "Column"].contains(&text.as_str()))
        .map(|(_, rect)| rect.x + rect.width)
        .fold(0.0, f32::max);
    assert!(drawer_edge > 0.0, "the drawer is drawn");
    assert!(
        panel.x >= drawer_edge,
        "the panel stands right of the drawer's content: {} < {drawer_edge}",
        panel.x
    );
    assert_eq!(
        found
            .iter()
            .filter(|(text, _)| text == "Build failed")
            .count(),
        1,
        "one panel, not one per place"
    );

    dev.on_event(&chord('i'));
    let (back, _) = center_of(&mut dev, "Build failed");
    assert_eq!(
        back, alone,
        "closing the inspector gives the panel its place back"
    );
}

/// A phone's window has no room for the app beside the drawer.
#[test]
fn in_a_narrow_window_the_drawer_takes_the_width_until_it_is_closed() {
    const PHONE: f32 = 360.0;
    let mut dev = devtools();
    let frame = |dev: &mut DevTools| dev.on_frame(&[], PHONE, HEIGHT, false).into_owned();
    let named = |frame: &[DrawCommand], name: &str| {
        let nodes = telar::inspect::snapshot(frame);
        nodes.into_iter().find(|node| node.name == name)
    };
    dev.on_event(&chord('i'));
    let shown = frame(&mut dev);
    let drawer = named(&shown, "Inspector").expect("the drawer");
    assert_eq!((drawer.rect.x, drawer.rect.width), (0.0, PHONE));
    assert!(named(&shown, "Devtools panel").is_none(), "nothing over it");

    let close = named(&shown, "Close").expect("a way to close it").rect;
    let (x, y) = (close.x + close.width / 2.0, close.y + close.height / 2.0);
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    let shown = frame(&mut dev);
    assert!(named(&shown, "Inspector").is_none());
    assert!(named(&shown, "Devtools panel").is_some());
}

/// What is composed of words and numbers is only in order where the whole surface reads their way, and a corner of the window is the same corner in any language.
#[test]
fn it_reads_the_way_its_language_does_and_keeps_the_badge_in_its_corner() {
    let mut dev = devtools();
    let badge = |dev: &mut DevTools, name| control(dev, name).expect("the badge is drawn");
    let english = badge(&mut dev, "Devtools panel");
    dev.on_event(&chord('i'));
    let (x, _) = center_of(&mut dev, "Components");
    assert!(x < WIDTH / 2.0, "the drawer starts at the left");
    dev.on_event(&chord('i'));

    telar::set_locale(telar::locale_tag!("ar"));
    let arabic = badge(&mut dev, "لوحة أدوات التطوير");
    assert_eq!(arabic.x + arabic.width, english.x + english.width);
    dev.on_event(&chord('i'));
    let (x, _) = center_of(&mut dev, "المكونات");
    assert!(x > WIDTH / 2.0, "and at the right in a language that does");
}

/// The corner says a rebuild is under way, then for a moment that it loaded, and then nothing.
#[test]
fn the_corner_says_a_rebuild_is_under_way_and_then_that_it_loaded() {
    let mut dev = devtools();
    assert!(!shows(&mut dev, "Building"));
    dev.set_building();
    assert!(shows(&mut dev, "Building"));

    dev.set_build_outcome(BuildOutcome::Loaded);
    assert!(!shows(&mut dev, "Building"));
    assert!(draws(&mut dev, "Reloaded"));

    telar::testing::advance_time(std::time::Duration::from_secs(3));
    assert!(!draws(&mut dev, "Reloaded"), "and then it is quiet");
}

const SYNC: PanelKey = PanelKey { kind: 7, nth: 0 };
const PING: u32 = 3;

/// The frame a runner makes over an app that registered a panel called "Sync", with how many times it was read.
fn frame_with_a_panel(dev: &mut DevTools) -> usize {
    let read = read_a_panel(dev);
    dev.on_frame(&[], WIDTH, HEIGHT, false);
    read
}

fn read_a_panel(dev: &mut DevTools) -> usize {
    let mut read = 0;
    let mut asked = None;
    while let Some(ask) = dev.panel_ask()
        && asked.as_ref() != Some(&ask)
    {
        read += 1;
        dev.on_panels(PanelAnswer {
            panels: vec![PanelInfo {
                key: SYNC,
                title: "Sync".into(),
            }],
            shown: ask.shown.map(|key| PanelReport {
                key,
                blocks: vec![
                    PanelBlock::Facts(vec![PanelFact {
                        label: "Round trip".into(),
                        value: "steady".into(),
                    }]),
                    PanelBlock::Controls(vec![PanelControl::Button {
                        action: PING,
                        label: "Ping".into(),
                        tone: PanelTone::Neutral,
                        disabled: false,
                    }]),
                ],
                detail: None,
                history: PanelHistory::default(),
            }),
            ..PanelAnswer::default()
        });
        asked = Some(ask);
    }
    read
}

/// Devtools with the drawer open on the tab named, over that app.
fn on_the_tab(name: &str) -> DevTools {
    let mut dev = devtools();
    dev.on_tree(&walk());
    dev.on_event(&chord('i'));
    let (x, y) = center_of(&mut dev, name);
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    dev
}

#[test]
fn the_state_tab_shows_the_panels_the_app_registered_in_one_frame() {
    let mut dev = on_the_tab("State");
    frame_with_a_panel(&mut dev);
    for expected in ["Sync", "Round trip", "steady", "Ping"] {
        assert!(draws(&mut dev, expected), "{expected:?} is shown");
    }
}

#[test]
fn only_an_open_state_tab_reads_the_panels() {
    let mut dev = devtools();
    assert_eq!(frame_with_a_panel(&mut dev), 0, "before anything is shown");
    for tab in ["Components", "Accessibility"] {
        let mut dev = on_the_tab(tab);
        assert_eq!(frame_with_a_panel(&mut dev), 0, "on {tab}");
    }
    let mut dev = on_the_tab("State");
    assert!(frame_with_a_panel(&mut dev) > 0);
    dev.on_event(&chord('i'));
    telar::testing::advance_time(std::time::Duration::from_secs(5));
    assert_eq!(frame_with_a_panel(&mut dev), 0, "with the drawer shut");
}

#[test]
fn the_panels_shown_are_read_ten_times_a_second_at_most() {
    let mut dev = on_the_tab("State");
    frame_with_a_panel(&mut dev);
    let read: usize = (0..60)
        .map(|_| {
            telar::testing::advance_time(std::time::Duration::from_micros(16_667));
            frame_with_a_panel(&mut dev)
        })
        .sum();
    assert!((8..=10).contains(&read), "read {read} times in a second");
}

/// An app with nothing to draw sleeps until something is due.
#[test]
fn an_idle_app_is_woken_to_read_the_panels_shown_and_no_others() {
    let mut dev = on_the_tab("State");
    frame_with_a_panel(&mut dev);
    assert!(telar::backend::next_timer_due().is_some());
    telar::testing::advance_time(std::time::Duration::from_millis(100));
    assert!(dev.is_dirty(), "the frame it was woken for is due");

    dev.on_event(&chord('i'));
    drawn(&mut dev);
    telar::testing::advance_time(std::time::Duration::from_secs(1));
    assert_eq!(telar::backend::next_timer_due(), None);
}

#[test]
fn a_press_in_a_panel_is_handed_to_the_app_once_and_read_back_at_once() {
    let mut dev = on_the_tab("State");
    frame_with_a_panel(&mut dev);
    assert_eq!(dev.panel_ask(), None, "it was read a moment ago");
    assert_eq!(
        press_control(&mut dev, "Ping").action,
        Some(DevAction::RunPanelControl(PING))
    );
    assert_eq!(dev.panel_ask().and_then(|ask| ask.shown), Some(SYNC));
    assert_ne!(
        dev.on_event(&moved(1.0, 1.0)).action,
        Some(DevAction::RunPanelControl(PING))
    );
}

#[test]
fn a_new_build_keeps_the_panel_chosen_and_presses_nothing_of_the_last() {
    let mut dev = on_the_tab("State");
    frame_with_a_panel(&mut dev);
    dev.forget_frames();
    assert_ne!(
        press_control(&mut dev, "Ping").action,
        Some(DevAction::RunPanelControl(PING))
    );
    assert_eq!(dev.panel_ask().and_then(|ask| ask.shown), Some(SYNC));
    frame_with_a_panel(&mut dev);
    assert_eq!(
        press_control(&mut dev, "Ping").action,
        Some(DevAction::RunPanelControl(PING)),
        "once read again it can be pressed"
    );
}

/// A frame takes time to make, and a panel may take long to describe itself.
#[test]
fn a_reading_that_falls_due_while_the_frame_is_made_is_no_failure_to_read() {
    let mut dev = on_the_tab("State");
    for already_read in [false, true] {
        if already_read {
            assert_eq!(read_a_panel(&mut dev), 0, "it was read a moment ago");
        } else {
            assert!(read_a_panel(&mut dev) > 0);
        }
        telar::testing::advance_time(std::time::Duration::from_millis(300));
        assert!(draws(&mut dev, "Round trip"));
        frame_with_a_panel(&mut dev);
    }
}

#[test]
fn an_app_that_stopped_answering_says_so_until_the_next_build() {
    let mut dev = on_the_tab("State");
    frame_with_a_panel(&mut dev);
    telar::testing::advance_time(std::time::Duration::from_millis(100));
    assert!(dev.panel_ask().is_some());
    assert!(shows(&mut dev, "Panels cannot be read now"));

    dev.forget_frames();
    frame_with_a_panel(&mut dev);
    assert!(draws(&mut dev, "Round trip"), "the panel is back");
}
