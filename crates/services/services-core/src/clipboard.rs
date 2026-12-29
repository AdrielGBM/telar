//! The system clipboard, as the vocabulary crate sees it.

use std::sync::Arc;

use wire_core::wire_struct;

use crate::FormattedText;

/// What a copy puts on the clipboard: words, and the same words with what they are for a target that takes them. Where a platform's clipboard holds plain text only, that is all of it there is.
///
/// Anything that reads as a string is one with no formatted version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardContent {
    /// The plain text, which every clipboard takes.
    pub text: String,
    /// The same words with what they are.
    pub formatted: Option<FormattedText>,
}

wire_struct!(ClipboardContent { text, formatted });

impl ClipboardContent {
    /// This with `formatted` as its formatted version.
    pub fn with_formatted(mut self, formatted: FormattedText) -> Self {
        self.formatted = Some(formatted);
        self
    }
}

impl<Text: Into<String>> From<Text> for ClipboardContent {
    fn from(text: Text) -> Self {
        Self {
            text: text.into(),
            formatted: None,
        }
    }
}

/// Reading and writing the system selection.
///
/// `Send + Sync` for the same reason [`FileDialogs`](crate::dialogs::FileDialogs) is: a backend may have to serve the bytes from a thread of its own. Wayland in particular hands the compositor a *source* rather than a copy, and then serves whoever pastes — possibly minutes later — so a backend that owns a selection owns a thread with it.
///
/// Both methods can fail quietly: a headless session has no clipboard, and a compositor can refuse. A caller that pastes gets `None` and leaves the text alone, which is what every editor does when the selection is empty anyway.
pub trait Clipboard: Send + Sync + 'static {
    /// The text currently on the clipboard, or `None` when it holds nothing this can read.
    fn text(&self) -> Option<String>;
    /// Whether [`text`](Self::text) reads what the system's clipboard holds as it is asked, whoever put it there. `false` where only the platform's own paste says so, in a browser or a terminal, and `text` knows what this application copied: a Paste of the application's would put in something else than was copied last, so it is not offered.
    fn reads_on_demand(&self) -> bool;
    /// Puts `content` on the clipboard, replacing whatever was there: both its versions at once, so what is pasted into takes the one it reads, or its plain text alone where the platform takes no other.
    fn put(&self, content: &ClipboardContent);
}

reactive_local::released_slot! {
    static CLIPBOARD: Arc<dyn Clipboard>;
}

/// Installs the backend the app's clipboard goes through. The desktop runner calls this at startup; a shell that speaks the protocol itself installs its own, and a test can install a stub. The first call wins.
pub fn set_clipboard(backend: Arc<dyn Clipboard>) {
    CLIPBOARD.set_first(backend);
}

/// The installed backend, or `None` where there is no clipboard — headless, and Android today.
pub fn clipboard() -> Option<Arc<dyn Clipboard>> {
    CLIPBOARD.get()
}

/// The clipboard's text, or `None` with no backend installed. The spelling a widget reaches for.
pub fn clipboard_text() -> Option<String> {
    clipboard().and_then(|c| c.text())
}

/// Whether a Paste of the application's can read the clipboard as it is asked for. See [`Clipboard::reads_on_demand`]. `false` with no backend installed.
pub fn clipboard_reads_on_demand() -> bool {
    clipboard().is_some_and(|c| c.reads_on_demand())
}

/// Puts `content`, words alone or a [`ClipboardContent`], on the clipboard if there is one. A no-op otherwise, which is the honest answer for a headless run: nothing to copy to.
pub fn copy_to_clipboard(content: impl Into<ClipboardContent>) {
    if let Some(c) = clipboard() {
        c.put(&content.into());
    }
}

#[cfg(test)]
#[path = "clipboard.test.rs"]
mod tests;
