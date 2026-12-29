//! The system clipboard, over the wire.
//!
//! A terminal application has no connection to the display server, so it cannot read or write the clipboard directly. OSC 52 asks the *terminal emulator* to do it — which is the only mechanism that works over SSH as well as locally, and is why it is worth having despite what it cannot do. It carries plain text alone, so that is all a copy leaves in a terminal.

use std::io::Write;
use std::sync::Mutex;

use services_core::{Clipboard, ClipboardContent};

/// Copies through the terminal, and reads back what this application last copied.
///
/// Reading the real clipboard would mean an OSC 52 query, whose answer arrives as *input* — interleaved with the user's keystrokes, on a terminal that may never reply at all, and which most emulators disable by default because it lets any program read the user's clipboard. So a paste of something copied elsewhere reaches the app the way it does in every other terminal program: the terminal's own paste, which arrives as bracketed-paste input.
pub struct OscClipboard {
    last_copied: Mutex<String>,
    out: Mutex<Box<dyn Write + Send>>,
}

impl OscClipboard {
    /// A clipboard that has not copied anything yet, asking the terminal on the other end of `out`.
    pub fn new(out: impl Write + Send + 'static) -> Self {
        Self {
            last_copied: Mutex::new(String::new()),
            out: Mutex::new(Box::new(out)),
        }
    }
}

impl Clipboard for OscClipboard {
    fn text(&self) -> Option<String> {
        let text = self.last_copied.lock().ok()?;
        (!text.is_empty()).then(|| text.clone())
    }

    fn reads_on_demand(&self) -> bool {
        false
    }

    fn put(&self, content: &ClipboardContent) {
        let text = &content.text;
        if let Ok(mut last) = self.last_copied.lock() {
            last.clear();
            last.push_str(text);
        }
        if let Ok(mut out) = self.out.lock() {
            let _ = write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()));
            let _ = out.flush();
        }
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(ALPHABET[(n >> 18 & 63) as usize] as char);
        out.push(ALPHABET[(n >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6 & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
#[path = "clipboard.test.rs"]
mod tests;
