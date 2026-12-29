use super::*;
use crate::FormattedElement;

#[derive(Default)]
struct Held(std::sync::Mutex<ClipboardContent>);

impl Clipboard for Held {
    fn text(&self) -> Option<String> {
        Some(self.0.lock().unwrap().text.clone())
    }

    fn reads_on_demand(&self) -> bool {
        true
    }
    fn put(&self, content: &ClipboardContent) {
        *self.0.lock().unwrap() = content.clone();
    }
}

/// With no backend, a paste reads `None` and a copy is a no-op — a headless run must not panic on either, because the widget path that reaches them is the same one a test drives. Then the installed backend round-trips.
///
/// One test rather than two, because `CLIPBOARD` is a process-wide slot the first backend keeps, and the harness runs tests concurrently: split in two, the empty case reads `None`, the other test installs a backend, and the empty case's next line reads `Some`. Ordering them is the fix, and one test is how you order them.
#[test]
fn a_paste_answers_with_a_backend_and_without_one() {
    assert_eq!(clipboard_text(), None, "nothing installed yet");
    copy_to_clipboard("dropped on the floor");

    let held = Arc::new(Held::default());
    set_clipboard(held.clone());
    let formatted = FormattedText::written(|out| {
        out.within(FormattedElement::Strong, |out| out.say("copied"));
    });
    copy_to_clipboard(ClipboardContent::from("copied").with_formatted(formatted.clone()));
    assert_eq!(clipboard_text().as_deref(), Some("copied"));
    assert_eq!(held.0.lock().unwrap().formatted, Some(formatted));

    copy_to_clipboard("words alone");
    assert_eq!(
        *held.0.lock().unwrap(),
        ClipboardContent::from("words alone"),
        "the formatted version of what was there goes with it"
    );
}
