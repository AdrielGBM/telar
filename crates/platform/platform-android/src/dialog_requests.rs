//! What the Android file dialogs decide without Java, kept apart from the JNI so it can be tested off-device: which request an answer belongs to, and which file types a request names.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::io;
use std::path::Path;

use services_core::FileDialog;

/// Requests waiting on the document picker, each under the request code the activity hands back with its answer.
pub(crate) struct Waiting<T> {
    // Kept to 16 bits, the widest request code every kind of Android activity accepts.
    next: u16,
    requests: BTreeMap<i32, T>,
}

impl<T> Waiting<T> {
    /// No request waiting.
    pub(crate) const fn new() -> Self {
        Self {
            next: 0,
            requests: BTreeMap::new(),
        }
    }

    /// Keeps `request` until its answer, under a code no other waiting request holds, and returns that code.
    pub(crate) fn insert(&mut self, request: T) -> i32 {
        loop {
            let code = i32::from(self.next);
            self.next = self.next.wrapping_add(1);
            if let Entry::Vacant(slot) = self.requests.entry(code) {
                slot.insert(request);
                return code;
            }
        }
    }

    /// The request waiting under `code`, which then waits no longer; `None` when nothing waits there.
    pub(crate) fn take(&mut self, code: i32) -> Option<T> {
        self.requests.remove(&code)
    }
}

/// The extensions `request`'s filters accept, without a leading dot and each once; empty, for every file, when no filter narrows them or one accepts anything.
pub(crate) fn filter_extensions(request: &FileDialog) -> Vec<&str> {
    let mut extensions = Vec::new();
    for extension in request.filters.iter().flat_map(|filter| &filter.extensions) {
        let extension = extension.trim_start_matches('.');
        if extension.is_empty() || extension == "*" {
            return Vec::new();
        }
        if !extensions.contains(&extension) {
            extensions.push(extension);
        }
    }
    extensions
}

/// The extension that types the document a save `request` creates: its pre-filled name's, else the first its filters accept.
pub(crate) fn save_extension(request: &FileDialog) -> Option<&str> {
    let named = request
        .file_name
        .as_deref()
        .and_then(|name| Path::new(name).extension())
        .and_then(|extension| extension.to_str());
    named.or_else(|| filter_extensions(request).into_iter().next())
}

/// The kind of I/O error a Java exception of the class named `name` stands for.
pub(crate) fn error_kind(name: &str) -> io::ErrorKind {
    match name {
        "java.io.FileNotFoundException" => io::ErrorKind::NotFound,
        "java.lang.SecurityException" => io::ErrorKind::PermissionDenied,
        "java.lang.OutOfMemoryError" => io::ErrorKind::OutOfMemory,
        _ => io::ErrorKind::Other,
    }
}

#[cfg(test)]
#[path = "dialog_requests.test.rs"]
mod tests;
