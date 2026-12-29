use std::cell::RefCell;

use geometry_core::Rect;
use platform_core::{AccessNode, Role};

use super::*;

struct Screen(RefCell<Vec<AccessNode>>);

impl EventHandler<TuiWindow> for Screen {
    fn on_resume(&mut self, _window: &TuiWindow) -> bool {
        true
    }
    fn on_event(&mut self, _event: Event, _at: std::time::Instant, _window: &TuiWindow) {}
    fn on_redraw(&mut self, _window: &TuiWindow) {}
    fn accessibility(&self) -> Vec<AccessNode> {
        self.0.borrow().clone()
    }
}

fn label(name: &str) -> AccessNode {
    AccessNode {
        role_description: None,
        id: None,
        origin: platform_core::AccessOrigin {
            surface: None,
            element: None,
            part: platform_core::AccessPart::Words,
            nth: 0,
        },
        parent: None,
        role: Role::Label,
        name: name.to_string(),
        rect: Rect::default(),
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
    }
}

/// The reading follows the screen: what an application named is what the file says, and a change on screen is a change in the file.
#[test]
fn the_reading_is_rewritten_when_the_screen_changes() {
    let path = std::env::temp_dir().join(format!("telar-reading-{}.txt", std::process::id()));
    let screen = Screen(RefCell::new(vec![label("Hola")]));
    let mut reading = Reading::new(Some(path.clone()));

    reading.follow(&screen);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Hola");

    screen.0.borrow_mut().push(label("mundo"));
    reading.follow(&screen);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Hola\nmundo");
    let _ = std::fs::remove_file(&path);
}

/// The reading keeps the screen's nesting: what a node holds is written under it, indented, so a list's items read as the list's.
#[test]
fn the_reading_indents_what_a_node_holds() {
    let path =
        std::env::temp_dir().join(format!("telar-nested-reading-{}.txt", std::process::id()));
    let list = AccessNode {
        role: Role::List,
        ..label("")
    };
    let item = |name| AccessNode {
        parent: Some(1),
        ..label(name)
    };
    let screen = Screen(RefCell::new(vec![
        label("Fruit"),
        list,
        item("Apple"),
        item("Pear"),
    ]));
    let mut reading = Reading::new(Some(path.clone()));

    reading.follow(&screen);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "Fruit\nlist\n  Apple\n  Pear"
    );
    let _ = std::fs::remove_file(&path);
}

/// Off unless asked for: a frame costs no snapshot when nobody reads it.
#[test]
fn no_path_reads_nothing() {
    struct Untouchable;
    impl EventHandler<TuiWindow> for Untouchable {
        fn on_resume(&mut self, _window: &TuiWindow) -> bool {
            true
        }
        fn on_event(&mut self, _event: Event, _at: std::time::Instant, _window: &TuiWindow) {}
        fn on_redraw(&mut self, _window: &TuiWindow) {}
        fn accessibility(&self) -> Vec<AccessNode> {
            panic!("the snapshot is only built for a reading someone asked for")
        }
    }
    Reading::new(None).follow(&Untouchable);
}

#[test]
fn the_default_cell_is_the_shared_default() {
    assert_eq!(TuiPlatformConfig::default().cell, CellSize::default());
}

/// A terminal resolves nothing finer than a cell, so the tree laid out on it is told the cell it was configured with, a wheel that steps whole rows and the Ctrl a terminal hands over.
#[test]
fn a_terminal_lays_out_on_its_cells() {
    let cell = CellSize::new(10.0, 20.0).expect("a positive, finite cell");
    let platform = TuiPlatform::new(TuiPlatformConfig {
        cell,
        ..TuiPlatformConfig::default()
    });
    let conventions = platform.surface_conventions();
    assert_eq!(conventions.grid, LayoutGrid::from(cell));
    assert!(!conventions.smooth_wheel);
    assert_eq!(conventions.keyboard, KeyboardConvention::Pc);
}

#[test]
fn ctrl_c_is_kept_from_an_application_it_asks_to_close() {
    let ctrl_c = platform_core::Chord::parse("Ctrl+C")
        .expect("a chord")
        .consumed_keys(KeyboardConvention::Pc);
    for quit_on_ctrl_c in [true, false] {
        let platform = TuiPlatform::new(TuiPlatformConfig {
            quit_on_ctrl_c,
            ..TuiPlatformConfig::default()
        });
        let reserved = platform.surface_conventions().reserved_keys;
        assert_eq!(reserved.contains(ctrl_c), quit_on_ctrl_c);
    }
}

#[test]
fn a_terminal_keeps_what_it_sends_as_another_key_unless_it_tells_every_key() {
    let chord = |text: &str| {
        platform_core::Chord::parse(text)
            .expect("a chord")
            .consumed_keys(KeyboardConvention::Pc)
    };
    let (plain, extended) = (reserved_keys(false), reserved_keys(true));
    for same_as_another in ["Ctrl+I", "Ctrl+M", "Ctrl+[", "Ctrl+Shift+K"] {
        assert!(plain.contains(chord(same_as_another)), "{same_as_another}");
        assert!(
            !extended.intersects(chord(same_as_another)),
            "{same_as_another}"
        );
    }
    for never_sent in ["Cmd+K", "Cmd+Shift+Left"] {
        assert!(plain.contains(chord(never_sent)) && extended.contains(chord(never_sent)));
    }
    for sent in ["Ctrl+K", "Tab", "Enter", "Escape", "Alt+I", "F5"] {
        assert!(!plain.intersects(chord(sent)), "{sent}");
    }
}
