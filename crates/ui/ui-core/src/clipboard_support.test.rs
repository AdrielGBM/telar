use services_core::ClipboardContent;

thread_local! {
    static COPIED: std::cell::RefCell<Option<ClipboardContent>> = const { std::cell::RefCell::new(None) };
}

/// A clipboard each test thread reads its own copy from, so tests running side by side never see each other's.
struct ThreadClipboard;

impl services_core::Clipboard for ThreadClipboard {
    fn text(&self) -> Option<String> {
        COPIED.with(|copied| Some(copied.borrow().as_ref()?.text.clone()))
    }
    fn reads_on_demand(&self) -> bool {
        true
    }
    fn put(&self, content: &ClipboardContent) {
        COPIED.with(|copied| *copied.borrow_mut() = Some(content.clone()));
    }
}

/// Installs the per-thread clipboard, the one every test of this crate shares since the first backend installed wins.
pub(crate) fn install_thread_clipboard() {
    services_core::set_clipboard(std::sync::Arc::new(ThreadClipboard));
}

/// What this thread's tests last put on the clipboard, taken off it.
pub(crate) fn take_content() -> Option<ClipboardContent> {
    COPIED.with(|copied| copied.borrow_mut().take())
}

/// The plain text of [`take_content`].
pub(crate) fn take_copied() -> Option<String> {
    take_content().map(|content| content.text)
}
