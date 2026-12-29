//! The desktop clipboard, behind the shared service trait.

use std::sync::Mutex;

use services_core::{Clipboard, ClipboardContent};

/// The desktop clipboard, over `arboard`.
///
/// The handle is kept rather than opened per call: on X11 and Wayland a clipboard *owner* has to stay alive to serve the bytes to whoever pastes, so a handle dropped after `set_text` takes the selection with it. Behind a `Mutex` because the trait is `Send + Sync` and `arboard`'s handle is not.
pub struct DesktopClipboard(Mutex<Option<arboard::Clipboard>>);

impl DesktopClipboard {
    /// Opens the platform clipboard, or reports why not. Failing here is normal — a headless session has none.
    pub fn new() -> Result<Self, arboard::Error> {
        Ok(Self(Mutex::new(Some(arboard::Clipboard::new()?))))
    }

    /// Installs this as the app's clipboard, logging and carrying on where the platform has none: a missing clipboard is a paste that does nothing, not a startup that fails.
    pub fn install() {
        match Self::new() {
            Ok(clipboard) => services_core::set_clipboard(std::sync::Arc::new(clipboard)),
            Err(e) => tracing::warn!("no system clipboard: {e}"),
        }
    }

    fn with<R>(&self, f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Option<R> {
        self.0.lock().ok()?.as_mut().map(f)
    }
}

impl Clipboard for DesktopClipboard {
    fn text(&self) -> Option<String> {
        self.with(|c| c.get_text().ok())?
    }

    fn reads_on_demand(&self) -> bool {
        true
    }

    fn put(&self, content: &ClipboardContent) {
        let set = |c: &mut arboard::Clipboard| match &content.formatted {
            Some(formatted) => c.set_html(
                told_its_encoding(formatted.html()),
                Some(content.text.clone()),
            ),
            None => c.set_text(&content.text),
        };
        if let Some(Err(e)) = self.with(set) {
            tracing::warn!("could not set the clipboard: {e}");
        }
    }
}

/// `html` as the platform's clipboard takes it. X11 and Wayland carry its bytes with no word of their encoding, which an app may then read as Latin-1; Windows and macOS say it is UTF-8 by themselves.
fn told_its_encoding(html: &str) -> String {
    match cfg!(not(any(windows, target_os = "macos"))) {
        true => format!("<meta charset=\"utf-8\">{html}"),
        false => html.to_owned(),
    }
}
