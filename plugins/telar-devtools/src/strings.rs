//! The text the overlay draws, and the one way it asks for it.

use telar::i18n::{
    Catalog, Entry, Message, Part, PluralCategory, english, locale_tag, translate_with_override,
};

const NAMESPACE: &str = "telar_devtools";

pub(crate) const ACCESSIBILITY: &str = "accessibility";
pub(crate) const APP_PANICKED: &str = "app_panicked";
pub(crate) const APP_PANICKED_HINT: &str = "app_panicked_hint";
pub(crate) const APP_UNREADABLE: &str = "app_unreadable";
pub(crate) const APP_UNREADABLE_HINT: &str = "app_unreadable_hint";
pub(crate) const AUDIT_CLEAN: &str = "audit_clean";
pub(crate) const AUDIT_UNAVAILABLE: &str = "audit_unavailable";
pub(crate) const BORDER: &str = "border";
pub(crate) const BUILD_ERRORS: &str = "build_errors";
pub(crate) const BUILD_FAILED: &str = "build_failed";
pub(crate) const BUILD_FAILED_HINT: &str = "build_failed_hint";
pub(crate) const BUILDING: &str = "building";
pub(crate) const CLOSE: &str = "close";
pub(crate) const COLLAPSE: &str = "collapse";
pub(crate) const COLLAPSE_ALL: &str = "collapse_all";
pub(crate) const COMPONENTS: &str = "components";
pub(crate) const COPIED: &str = "copied";
pub(crate) const COPY_REPORT: &str = "copy_report";
pub(crate) const CORNER_BOTTOM_LEFT: &str = "corner_bottom_left";
pub(crate) const CORNER_BOTTOM_RIGHT: &str = "corner_bottom_right";
pub(crate) const CORNER_TOP_LEFT: &str = "corner_top_left";
pub(crate) const CORNER_TOP_RIGHT: &str = "corner_top_right";
pub(crate) const DEPTH: &str = "depth";
pub(crate) const DETAILS: &str = "details";
pub(crate) const DEV: &str = "dev";
pub(crate) const DEVTOOLS: &str = "devtools";
pub(crate) const ERROR_POSITION: &str = "error_position";
pub(crate) const ERROR_SOURCE: &str = "error_source";
pub(crate) const ERRORS: &str = "errors";
pub(crate) const EXPAND: &str = "expand";
pub(crate) const EXPAND_ALL: &str = "expand_all";
pub(crate) const FOCUSED: &str = "focused";
pub(crate) const FOLD: &str = "fold";
pub(crate) const FPS: &str = "fps";
pub(crate) const FRAME_TIME: &str = "frame_time";
pub(crate) const GAP: &str = "gap";
pub(crate) const HELP: &str = "help";
pub(crate) const INSPECTOR: &str = "inspector";
pub(crate) const MARGIN: &str = "margin";
pub(crate) const MEASURE: &str = "measure";
pub(crate) const MOVES_WITH_ALT: &str = "moves_with_alt";
pub(crate) const NEXT_ERROR: &str = "next_error";
pub(crate) const NODES: &str = "nodes";
pub(crate) const NOTE: &str = "note";
pub(crate) const NOTHING_SELECTED: &str = "nothing_selected";
pub(crate) const OUTLINE: &str = "outline";
pub(crate) const PADDING: &str = "padding";
pub(crate) const POSITION: &str = "position";
pub(crate) const PREVIOUS_ERROR: &str = "previous_error";
pub(crate) const PROBLEMS: &str = "problems";
pub(crate) const RAW_OUTPUT: &str = "raw_output";
pub(crate) const READER: &str = "reader";
pub(crate) const RELOAD_REFUSED: &str = "reload_refused";
pub(crate) const RELOAD_REFUSED_HINT: &str = "reload_refused_hint";
pub(crate) const RELOADED: &str = "reloaded";
pub(crate) const RENDERER: &str = "renderer";
pub(crate) const RENDERER_STARTING: &str = "renderer_starting";
pub(crate) const RESIZE_DETAILS: &str = "resize_details";
pub(crate) const RESIZE_INSPECTOR: &str = "resize_inspector";
pub(crate) const SHOW_INSPECTOR: &str = "show_inspector";
pub(crate) const SHOW_PANEL: &str = "show_panel";
pub(crate) const SIZE: &str = "size";
pub(crate) const SWITCH_RENDERER: &str = "switch_renderer";
pub(crate) const TOGGLE_PANEL: &str = "toggle_panel";
pub(crate) const UNNAMED: &str = "unnamed";
pub(crate) const WARNINGS: &str = "warnings";

static CATALOG: Catalog = Catalog {
    locales: &[locale_tag!("en")],
    default_locale: locale_tag!("en"),
    // Sorted by key: a lookup binary-searches them.
    entries: &[
        english!(ACCESSIBILITY, "Accessibility"),
        english!(APP_PANICKED, "App panicked"),
        english!(
            APP_PANICKED_HINT,
            "Nothing more of this build runs; the next build that compiles takes over."
        ),
        english!(APP_UNREADABLE, "Out of step with this host"),
        english!(
            APP_UNREADABLE_HINT,
            "This build answers in a way this host cannot read, so nothing of it runs; restart cargo telar to build both from the same sources."
        ),
        english!(AUDIT_CLEAN, "No problems found."),
        english!(
            AUDIT_UNAVAILABLE,
            "Nothing to show: the app has not told a screen reader anything."
        ),
        english!(BORDER, "Border"),
        Entry {
            key: BUILD_ERRORS,
            messages: &[(
                locale_tag!("en"),
                Message::Plural(&[
                    (PluralCategory::One, Message::Plain("1 error")),
                    (
                        PluralCategory::Other,
                        Message::Format(&[Part::Arg("count"), Part::Lit(" errors")]),
                    ),
                ]),
            )],
        },
        english!(BUILD_FAILED, "Build failed"),
        english!(
            BUILD_FAILED_HINT,
            "The app keeps running the last build that compiled."
        ),
        english!(BUILDING, "Building…"),
        english!(CLOSE, "Close"),
        english!(COLLAPSE, "Collapse"),
        english!(COLLAPSE_ALL, "Collapse all"),
        english!(COMPONENTS, "Components"),
        english!(COPIED, "Copied"),
        english!(COPY_REPORT, "Copy the report"),
        english!(CORNER_BOTTOM_LEFT, "Bottom left corner"),
        english!(CORNER_BOTTOM_RIGHT, "Bottom right corner"),
        english!(CORNER_TOP_LEFT, "Top left corner"),
        english!(CORNER_TOP_RIGHT, "Top right corner"),
        english!(DEPTH, "Depth"),
        english!(DETAILS, "Details"),
        english!(DEV, "DEV"),
        english!(DEVTOOLS, "Telar devtools"),
        english!(ERROR_POSITION, { at }, " of ", { count }),
        english!(ERROR_SOURCE, "Code at the error"),
        english!(ERRORS, { arg }, " errors"),
        english!(EXPAND, "Expand"),
        english!(EXPAND_ALL, "Expand all"),
        english!(FOCUSED, "has focus"),
        english!(FOLD, "Fold away"),
        english!(FPS, { arg }, " fps"),
        english!(FRAME_TIME, { arg }, " ms per frame"),
        english!(GAP, "Gap"),
        english!(HELP, "Help"),
        english!(INSPECTOR, "Inspector"),
        english!(MARGIN, "Margin"),
        english!(MEASURE, "Measure"),
        english!(MOVES_WITH_ALT, { arg }, ". Alt with an arrow moves it."),
        english!(NEXT_ERROR, "Next error"),
        english!(NODES, { arg }, " components"),
        english!(NOTE, "Note"),
        english!(NOTHING_SELECTED, "Select a component to see its box."),
        english!(OUTLINE, "Outline"),
        english!(PADDING, "Padding"),
        english!(POSITION, "Position"),
        english!(PREVIOUS_ERROR, "Previous error"),
        english!(PROBLEMS, "Problems"),
        english!(RAW_OUTPUT, "Raw output"),
        english!(READER, "Screen reader"),
        english!(RELOAD_REFUSED, "Reload refused"),
        english!(
            RELOAD_REFUSED_HINT,
            "The build compiled, but the app keeps running the last build it loaded."
        ),
        english!(RELOADED, "Reloaded"),
        english!(RENDERER, "Renderer"),
        english!(RENDERER_STARTING, "Starting"),
        english!(RESIZE_DETAILS, "Resize the details"),
        english!(RESIZE_INSPECTOR, "Resize the inspector"),
        english!(SHOW_INSPECTOR, "Inspector"),
        english!(SHOW_PANEL, "This panel"),
        english!(SIZE, "Size"),
        english!(SWITCH_RENDERER, "Switch renderer"),
        english!(TOGGLE_PANEL, "Devtools panel"),
        english!(UNNAMED, "No name"),
        english!(WARNINGS, { arg }, " warnings"),
    ],
};

/// Resolves `key` for the active locale, preferring the application's `telar_devtools.<key>` message over the English one shipped here. Call it inside a reactive closure so a locale switch re-renders.
pub(crate) fn text(key: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[])
}

/// [`text`] for a message with named values in it.
pub(crate) fn text_args(key: &str, args: &[(&str, &str)]) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, args)
}

/// [`text`] for a message with one value in it, as `{arg}`: a count or a duration.
pub(crate) fn text_with(key: &str, arg: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[("arg", arg)])
}

#[cfg(test)]
#[path = "strings.test.rs"]
mod tests;
