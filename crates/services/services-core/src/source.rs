//! Opening a place in a source file where the person working on the app edits it: the line and columns a build error points at, or where a preview is written.

use std::sync::Arc;

use platform_core::build_report::SourceSpot;

/// Opens a place in a source file in the editor the person works in.
///
/// Installed only while the app runs under the tool that builds it, which knows which editor that is and runs on the machine that has the files, even when the app runs on another device.
pub trait SourceOpener: Send + Sync + 'static {
    /// Asks for `spot` to be opened. `true` means asked, not opened: the tool opens it on its own time.
    fn open(&self, spot: &SourceSpot) -> bool;
}

reactive_local::released_slot! {
    static OPENER: Arc<dyn SourceOpener>;
}

/// Installs what opens a place in a source file, replacing any before it.
pub fn set_source_opener(opener: Arc<dyn SourceOpener>) {
    OPENER.replace(opener);
}

/// The installed opener, or `None` where the app runs on its own, with no tool to ask.
pub fn source_opener() -> Option<Arc<dyn SourceOpener>> {
    OPENER.get()
}

/// Asks for `spot` to be opened in the editor, reporting whether anything was asked to.
pub fn open_source(spot: &SourceSpot) -> bool {
    let asked = source_opener().is_some_and(|opener| opener.open(spot));
    if !asked {
        tracing::warn!(file = %spot.file, line = spot.line, "nothing opens a source file here");
    }
    asked
}
