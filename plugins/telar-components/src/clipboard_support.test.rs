thread_local! {
    static COPIED: std::cell::RefCell<Option<telar::ClipboardContent>> = const { std::cell::RefCell::new(None) };
}

/// A clipboard each test thread reads its own copy from, since tests share the process, and never the machine's.
struct ThreadClipboard;

impl telar::Clipboard for ThreadClipboard {
    fn text(&self) -> Option<String> {
        COPIED.with_borrow(|copied| Some(copied.as_ref()?.text.clone()))
    }

    fn reads_on_demand(&self) -> bool {
        true
    }

    fn put(&self, content: &telar::ClipboardContent) {
        COPIED.set(Some(content.clone()));
    }
}

/// Installs the clipboard [`take_copied`] reads, the one every test of this crate shares since the first installed wins.
pub(crate) fn install_thread_clipboard() {
    telar::set_clipboard(std::sync::Arc::new(ThreadClipboard));
}

/// What this thread's test last put on the clipboard, taken off it.
pub(crate) fn take_copied() -> Option<telar::ClipboardContent> {
    COPIED.take()
}
