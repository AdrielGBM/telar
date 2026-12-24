use super::*;
use geometry_core::Rect;

// Nothing here hands out an OS handle, which is the point: a window that has none is still a window.
struct TestWindow;
impl Window for TestWindow {
    fn width(&self) -> u32 {
        800
    }
    fn height(&self) -> u32 {
        600
    }
    fn request_redraw(&self) {}
    fn now(&self) -> web_time::Instant {
        web_time::Instant::now()
    }

    fn wall_now(&self) -> web_time::SystemTime {
        web_time::SystemTime::now()
    }
}

struct TestHandler;
impl EventHandler<TestWindow> for TestHandler {
    fn on_resume(&mut self, _window: &TestWindow) -> bool {
        true
    }
    fn on_event(&mut self, _event: Event, _at: web_time::Instant, _window: &TestWindow) {}
    fn on_redraw(&mut self, _window: &TestWindow) {}
    fn accessibility(&self) -> Vec<crate::AccessNode> {
        vec![crate::AccessNode {
            role_description: None,
            id: Some(crate::AccessId::own(crate::FocusId(1))),
            origin: crate::AccessOrigin {
                surface: None,
                element: None,
                part: crate::AccessPart::Words,
                nth: 0,
            },
            parent: None,
            role: crate::Role::Button,
            name: "test button".to_string(),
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
        }]
    }
}

#[test]
fn boxed_handler_forwards_accessibility() {
    let handler = TestHandler;
    let boxed: Box<dyn EventHandler<TestWindow>> = Box::new(handler);
    let tree = boxed.accessibility();
    assert_eq!(
        tree.len(),
        1,
        "boxed handler should forward accessibility() and return non-empty tree"
    );
}

#[test]
fn a_window_without_a_title_takes_the_fallback_and_a_titled_one_keeps_its_own() {
    assert_eq!(
        WindowConfig::default().titled_or("my-app").title.as_deref(),
        Some("my-app")
    );
    let titled = WindowConfig {
        title: Some("Portfolio".to_string()),
        ..Default::default()
    };
    assert_eq!(
        titled.titled_or("my-app").title.as_deref(),
        Some("Portfolio")
    );
}
